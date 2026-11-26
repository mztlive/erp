//! SalesReturnCase 无审批登记、业务创建与审计的原子流程。
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::ids::SalesOrderId;
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{AcceptanceFulfillmentAllocation, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_permissions::{returns, sales_order};
use erp_read_models::fulfillment_center::repository::load_sales_return_quantity_by_fact;
use erp_returns::dto::{CreateSalesReturnCaseRequest, SalesReturnCaseView};
use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnLine};
use erp_returns::service::ReturnsService;
use erp_returns::service::sales_return::{
    build_sales_return_case_and_lines, persist_sales_return_case_with_lines,
};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::service::approval::binding::{
    BindPublishedDefinitionCommand, BindingDecision, binding_decision,
};
use erp_workflow::service::approval::business_adapter::{BindingRevalidationContext, adapter_spec_of};
use erp_workflow::service::approval::policy::{DocumentApprovalPolicy, policy_of};
use erp_workflow::service::document_registry::{new_registered_document, persist_registered_document};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::sales_return_execution::sync_sales_order_acceptance_after_return_change;
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 建立销售异常/退货处理单与全部明细行（跨集合事务写入）。
    ///
    /// 同一事务校验来源销售明细与来源履约事实数量上限、注册 `BusinessDocument`（`NO_APPROVAL`）、写入处理单与全部明细，
    /// 并同步刷新销售单验收进度与客户验收待办（当原批次可验收额度被异常单全部释放时自动收敛任务）。
    pub async fn create_sales_return_case(
        &self,
        req: CreateSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let (case, lines) = build_sales_return_case_and_lines(req, actor.id())?;
        persist_created_sales_return_case(&self.db, &self.rbac, case, lines, actor.clone()).await
    }
}

// 销售退货创建必须跳过绑定：政策只能是 `NO_APPROVAL`。返回 `SkipNoApproval`。政策缺失或误登记为必须审批时返回部署不变量错误。
fn sales_return_case_create_binding_decision() -> Result<BindingDecision> {
    let policy = policy_of(DocumentType::SalesReturnCase)?;
    match &policy {
        DocumentApprovalPolicy::NoApproval(no_approval) => {
            if no_approval.document_type != DocumentType::SalesReturnCase {
                return Err(Error::Internal("销售退货政策类型不匹配".to_string()));
            }
            Ok(binding_decision(policy.requirement()))
        },
        DocumentApprovalPolicy::ProcessRequired(_) => {
            Err(Error::Internal("销售退货必须是 NO_APPROVAL，不得绑定流程".to_string()))
        },
    }
}

// 确认销售退货创建路径不得查询发布定义。绑定决定不是跳过时返回错误。
fn ensure_sales_return_case_skips_approval_binding() -> Result<BindingDecision> {
    let decision = sales_return_case_create_binding_decision()?;
    if decision != BindingDecision::SkipNoApproval {
        return Err(Error::Internal("销售退货创建必须跳过审批绑定".to_string()));
    }
    Ok(decision)
}

// 销售退货不得注册空审批适配器。适配器登记存在时返回部署不变量错误。
fn ensure_sales_return_case_has_no_adapter() -> Result<()> {
    if adapter_spec_of(DocumentType::SalesReturnCase).is_ok() {
        return Err(Error::Internal("销售退货不得注册审批适配器".to_string()));
    }
    Ok(())
}

// 原销售单作为绑定上下文组织，不得用空串补位。
//
// `case` 为待登记销售退货处理单。返回非空销售单标识。销售单为空时返回校验错误。
fn sales_return_case_binding_organization_id(case: &SalesReturnCase) -> Result<String> {
    let org = case.sales_order_id.to_string();
    if org.trim().is_empty() {
        return Err(Error::ValidationError("销售退货未关联原销售单，请先核对原单".to_string()));
    }
    Ok(org)
}

// 构造销售退货创建绑定命令。客户端不得提交定义 ID。
//
// `case` 为待登记销售退货处理单。原销售单为空时返回校验错误。
fn sales_return_case_bind_command(
    case: &SalesReturnCase,
    creator_id: &str,
) -> Result<BindPublishedDefinitionCommand> {
    Ok(BindPublishedDefinitionCommand {
        document_type: DocumentType::SalesReturnCase,
        business_object_id: case.base.id.clone(),
        business_object_version: case.base.version,
        context: BindingRevalidationContext::new(
            sales_return_case_binding_organization_id(case)?,
            creator_id.to_string(),
        ),
    })
}

// 将绑定端口返回值落实为销售退货注册行：空绑定保持未绑定。
//
// `document` 为销售退货注册行；`binding` 为统一绑定端口返回值。固定返回 `None`。端口返回绑定或注册行已预置绑定时返回错误。
fn apply_sales_return_case_create_binding(
    document: &mut BusinessDocument,
    binding: Option<ApprovalDefinitionBinding>,
) -> Result<Option<ApprovalDefinitionBinding>> {
    if binding.is_some() {
        return Err(Error::Internal("销售退货为 NO_APPROVAL，不得写入审批绑定".to_string()));
    }
    if document.approval_binding.is_some() {
        return Err(Error::Internal("销售退货注册行不得预置审批绑定".to_string()));
    }
    if document.document_type != DocumentType::SalesReturnCase {
        return Err(Error::Internal("销售退货创建只能注册 SalesReturnCase 单据".to_string()));
    }
    Ok(None)
}

// 在调用方事务内登记销售退货单据并证明空绑定。
//
// 必须先确认政策跳过，再调用统一绑定端口；不得查询发布定义后假装成功。政策非无审批、端口返回绑定或写入失败时返回错误。
async fn persist_unbound_sales_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let _ = ensure_sales_return_case_skips_approval_binding()?;
    ensure_sales_return_case_has_no_adapter()?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    apply_sales_return_case_create_binding(&mut document, binding)?;
    persist_registered_document(db, &document, executor).await.map_err(crate::Error::from)
}

// 为已构造销售退货登记 `BusinessDocument` 并调用统一绑定端口。绑定端口或注册写入失败时返回错误。
pub(super) async fn register_created_sales_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case: &SalesReturnCase,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let bind_command = sales_return_case_bind_command(case, actor.id())?;
    let document =
        new_registered_document(&case.base.id, DocumentType::SalesReturnCase, case.return_no.clone())
            .map_err(crate::Error::from)?;
    persist_unbound_sales_return_document(db, rbac, document, &bind_command, actor, executor).await
}

// 在创建事务内校验销售单与来源履约事实、写入处理单和全部明细并同步验收待办。
async fn persist_created_sales_return_case(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case: SalesReturnCase,
    lines: Vec<SalesReturnLine>,
    actor: AuditActor,
) -> Result<SalesReturnCaseView> {
    let audit =
        actor.clone().resource_log("sales_return_case.create", "sales_return_case", case.base.id.clone())?;

    let db = db.clone();
    let rbac = rbac.clone();
    let client = db.client().clone();
    client
        .with_transaction(move |executor| {
            Box::pin(async move {
                rbac.identity
                    .require(
                        &actor,
                        &returns::SALES_RETURN_SALES_RETURN_CASE_CREATE,
                        AccessTarget::Operation,
                        executor,
                    )
                    .await?;

                rbac.identity
                    .require(
                        &actor,
                        &sales_order::DETAIL,
                        AccessTarget::record(case.sales_order_id.as_ref())?,
                        executor,
                    )
                    .await?;
                let order = validate_sales_return_case_sources(&db, &case, &lines, &actor, executor).await?;

                let mut creation = MongoCreation {
                    db: &db,
                    rbac: &rbac,
                    case: &case,
                    lines: &lines,
                    actor: &actor,
                    audit: &audit,
                };
                persist_creation(&mut creation, executor).await?;
                super::sales_return_direct::assign(&db, &case, &lines, executor).await?;
                super::return_tasks::assign_sales_return_tasks(&db, &order, &case, &lines, executor).await?;

                sync_sales_order_acceptance_after_return_change(
                    &db,
                    &rbac,
                    &case.sales_order_id,
                    actor.id(),
                    false,
                    executor,
                )
                .await?;

                rbac.identity
                    .require(
                        &actor,
                        &returns::SALES_RETURN_SALES_RETURN_CASE_CREATE,
                        AccessTarget::Operation,
                        executor,
                    )
                    .await?;
                let mut view = ReturnsService::new(db.clone())
                    .load_sales_return_case_view(&case.base.id, executor)
                    .await?;
                erp_read_models::returns_center::enrich_sales_return_case_views(
                    &db,
                    std::slice::from_mut(&mut view),
                    executor,
                )
                .await?;
                Ok(view)
            })
        })
        .await
}

// 校验退货/异常处理单关联的销售单、销售明细及可选来源履约事实数量上限。
async fn validate_sales_return_case_sources(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<erp_sales::entity::sales_order::SalesOrder> {
    let mut order = db
        .sales_orders()
        .find_by_id(case.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("原销售单不存在".to_string()))?;
    // 与验收过账、冲正和同批次售后建单竞争同一销售单写入。
    order.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut order, executor).await?;
    let revision_id =
        order.stable.current_revision_id.clone().ok_or_else(|| {
            Error::ValidationError("原销售单没有生效版本，无法登记履约异常或退货".to_string())
        })?;
    let revision_lines =
        db.sales_order_revision_lines().list_lines_by_revision(&revision_id.into(), executor).await?;
    let valid_sales_lines: HashSet<&str> =
        revision_lines.iter().map(|line| line.sales_order_line_id.as_ref()).collect();

    for line in lines {
        if !valid_sales_lines.contains(line.sales_order_line_id.as_ref()) {
            return Err(Error::ValidationError("异常或退货明细不属于当前销售单生效版本".to_string()));
        }
    }

    let after_acceptance = case.case_type == CaseType::Return;
    if after_acceptance
        && (case.resolution_mode != ResolutionMode::ReturnRefund
            || case.return_route == ReturnRoute::NoPhysicalReturn)
    {
        return Err(Error::ValidationError("已验收商品退货须选择退货 / 减量和实物退回路线".into()));
    }
    if case.case_type == CaseType::Shortage && case.return_route != ReturnRoute::NoPhysicalReturn {
        return Err(Error::ValidationError(
            "短少未实际发出实物，不能选择退公司仓或直退供应商，请选择「不发生实物退回」".into(),
        ));
    }
    let already_requested =
        load_sales_return_quantity_by_fact(db, &case.sales_order_id, after_acceptance, executor).await?;
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let mut batch_requested_by_fact: HashMap<String, Quantity> = HashMap::new();

    for line in lines {
        let fact_id = line
            .source_fulfillment_line_id
            .as_deref()
            .ok_or_else(|| Error::ValidationError("请选择实际发生拒收、短少或退货的原交付批次".into()))?;
        let fact_type = parse_fact_type(line.source_fulfillment_fact_type.as_deref())?;
        if case.return_route == ReturnRoute::CompanyWarehouse
            && matches!(
                fact_type,
                FulfillmentFactType::ElectronicDelivery | FulfillmentFactType::ServiceFulfillment
            )
        {
            return Err(Error::ValidationError(
                "电子交付或线下服务没有实物商品，不能选择「退公司仓」".into(),
            ));
        }
        match (case.case_type, fact_type) {
            (CaseType::Return | CaseType::Reject, FulfillmentFactType::Delivery)
            | (CaseType::ServiceFailed, FulfillmentFactType::ServiceFulfillment)
            | (CaseType::Shortage, _) => {},
            _ => return Err(Error::ValidationError("处理类型与原交付批次不匹配".into())),
        }
        let net_successful = load_source_fact_quantity(
            db,
            fact_type,
            fact_id,
            line.source_delivery_id.as_deref(),
            &case.sales_order_id,
            &line.sales_order_line_id,
            executor,
        )
        .await?;

        let allocations = db
            .fulfillment()
            .allocations_by_fulfillment_fact(fact_type, &[fact_id.to_string()], executor)
            .await?;
        let net_accepted = AcceptanceFulfillmentAllocation::net_quantity_for_fact(&allocations, fact_id)?;
        let already_released = already_requested.get(fact_id).copied().unwrap_or(zero);
        let in_request = batch_requested_by_fact.get(fact_id).copied().unwrap_or(zero);
        let proposed_total =
            already_released.to_decimal() + in_request.to_decimal() + line.requested_quantity.to_decimal();

        validate_case_quantity(
            case.case_type,
            net_successful,
            net_accepted,
            Quantity::try_from(proposed_total)?,
        )?;
        batch_requested_by_fact.insert(
            fact_id.to_string(),
            Quantity::try_from(in_request.to_decimal() + line.requested_quantity.to_decimal())?,
        );
    }
    Ok(order)
}

fn validate_case_quantity(
    kind: CaseType,
    shipped: Quantity,
    accepted: Quantity,
    requested_total: Quantity,
) -> Result<()> {
    let accepted = accepted.to_decimal();
    let (cap, error) = if kind == CaseType::Return {
        (accepted, "退货数量超过该批次已验收且尚未退货的数量")
    } else {
        (
            shipped.to_decimal() - accepted,
            "申请数量超过该批次尚未验收且尚未登记异常的数量。已验收后实际退回请登记退货",
        )
    };
    if requested_total.to_decimal() > cap {
        return Err(Error::ValidationError(error.into()));
    }
    Ok(())
}

pub(super) fn parse_fact_type(raw: Option<&str>) -> Result<FulfillmentFactType> {
    match raw.map(str::trim).unwrap_or("DELIVERY") {
        "DELIVERY" | "delivery" => Ok(FulfillmentFactType::Delivery),
        "ELECTRONIC_DELIVERY" | "electronic_delivery" => Ok(FulfillmentFactType::ElectronicDelivery),
        "SERVICE_FULFILLMENT" | "service_fulfillment" => Ok(FulfillmentFactType::ServiceFulfillment),
        other => Err(Error::ValidationError(format!("不支持的来源履约事实类型：{other}"))),
    }
}

async fn load_source_fact_quantity(
    db: &Database,
    fact_type: FulfillmentFactType,
    fact_id: &str,
    source_delivery_id: Option<&str>,
    sales_order_id: &SalesOrderId,
    sales_order_line_id: &erp_core::ids::SalesOrderLineId,
    executor: &mut dyn Executor,
) -> Result<Quantity> {
    match fact_type {
        FulfillmentFactType::Delivery => {
            let line = db
                .delivery_lines()
                .find_by_id(fact_id, executor)
                .await?
                .ok_or_else(|| Error::ValidationError("来源发货事实不存在".to_string()))?;
            let delivery = db
                .deliveries()
                .find_by_id(line.delivery_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::ValidationError("来源发货单不存在".to_string()))?;
            if source_delivery_id != Some(delivery.base.id.as_str()) {
                return Err(Error::ValidationError("来源发货单与发货批次不匹配".into()));
            }
            delivery
                .acceptance_quantity(&line, sales_order_id, sales_order_line_id)
                .map_err(|error| Error::ValidationError(error.to_string()))
        },
        FulfillmentFactType::ElectronicDelivery => {
            if source_delivery_id.is_some() {
                return Err(Error::ValidationError("电子交付不能关联实物发货单".into()));
            }
            let record = db
                .electronic_deliveries()
                .find_by_id(fact_id, executor)
                .await?
                .ok_or_else(|| Error::ValidationError("来源电子交付事实不存在".to_string()))?;
            record
                .acceptance_quantity(sales_order_line_id)
                .map_err(|error| Error::ValidationError(error.to_string()))
        },
        FulfillmentFactType::ServiceFulfillment => {
            if source_delivery_id.is_some() {
                return Err(Error::ValidationError("服务履约不能关联实物发货单".into()));
            }
            let record = db
                .service_fulfillments()
                .find_by_id(fact_id, executor)
                .await?
                .ok_or_else(|| Error::ValidationError("来源服务履约事实不存在".to_string()))?;
            record
                .acceptance_quantity(sales_order_line_id)
                .map_err(|error| Error::ValidationError(error.to_string()))
        },
    }
}

/// 无审批创建的既有写入边界；每一步复用调用方 Executor，首错停止。
#[async_trait::async_trait]
trait CreationSteps: Send {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()>;
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()>;
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()>;
}

async fn persist_creation(steps: &mut impl CreationSteps, executor: &mut dyn Executor) -> Result<()> {
    steps.register_document(executor).await?;
    steps.persist_return(executor).await?;
    steps.audit(executor).await
}

struct MongoCreation<'a> {
    db: &'a Database,
    rbac: &'a ReverseFlowPorts,
    case: &'a SalesReturnCase,
    lines: &'a [SalesReturnLine],
    actor: &'a AuditActor,
    audit: &'a erp_audit::AuditLog,
}

#[async_trait::async_trait]
impl CreationSteps for MongoCreation<'_> {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
        register_created_sales_return_document(self.db, self.rbac, self.case, self.actor, executor).await
    }
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_sales_return_case_with_lines(self.db, self.case, self.lines, executor).await?;
        Ok(())
    }
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_log(self.db, self.audit, executor).await?;
        Ok(())
    }
}

#[cfg(test)]
mod sales_return_case_no_approval_tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesReturnCaseId};
    use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseData};
    use erp_workflow::service::approval::binding::binding_from_published;
    use erp_workflow::service::document_registry::new_registered_document;

    use super::{
        BindingDecision, DocumentApprovalPolicy, DocumentType, SalesReturnCase,
        apply_sales_return_case_create_binding, ensure_sales_return_case_has_no_adapter,
        ensure_sales_return_case_skips_approval_binding, policy_of, sales_return_case_bind_command,
        sales_return_case_create_binding_decision,
    };

    fn draft_case() -> SalesReturnCase {
        SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "破损".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                return_route: ReturnRoute::CompanyWarehouse,
                evidence_attachment_ids: Vec::new(),
            },
            "admin-1",
        )
        .expect("草稿必须可构造")
    }

    // 政策仅含 document_type、approval_requirement、process_kind，不得注册空 Adapter。
    #[test]
    fn sales_return_case_policy_is_no_approval_identity_only() {
        let policy = policy_of(DocumentType::SalesReturnCase).expect("销售退货政策必须存在");
        let DocumentApprovalPolicy::NoApproval(no_approval) = &policy else {
            panic!("销售退货必须是 NO_APPROVAL");
        };
        assert_eq!(no_approval.document_type, DocumentType::SalesReturnCase);
        assert_eq!(no_approval.process_kind, ProcessKind::SalesReturnCase);
        assert_eq!(
            sales_return_case_create_binding_decision().expect("绑定决定"),
            BindingDecision::SkipNoApproval
        );
        assert_eq!(
            ensure_sales_return_case_skips_approval_binding().expect("必须跳过"),
            BindingDecision::SkipNoApproval
        );
        ensure_sales_return_case_has_no_adapter().expect("不得注册空适配器");
    }

    // 验证创建销售退货仍注册 `BusinessDocument`；统一端口只能返回空绑定，注册行保持未绑定。
    #[test]
    fn create_registers_document_and_returns_empty_binding() {
        let case = draft_case();
        let command = sales_return_case_bind_command(&case, "admin-1").expect("绑定命令");
        assert_eq!(command.document_type, DocumentType::SalesReturnCase);
        assert_eq!(command.business_object_id, case.base.id);
        assert_eq!(command.context.organization_id, "so-1");

        let mut document =
            new_registered_document(&case.base.id, DocumentType::SalesReturnCase, case.return_no.clone())
                .expect("可注册");
        assert!(document.approval_binding.is_none());
        let empty = apply_sales_return_case_create_binding(&mut document, None).expect("空绑定");
        assert!(empty.is_none());
        assert!(document.approval_binding.is_none());

        let forged =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 1, Instant::from_unix_secs(10))
                .expect("测试绑定");
        assert!(apply_sales_return_case_create_binding(&mut document, Some(forged)).is_err());
    }
}

#[cfg(test)]
mod creation_sequence_tests {
    use persistence_core::{Executor, ReadExecutor as TestExecutor};

    use super::{CreationSteps, persist_creation};
    use crate::{Error, Result};
    #[derive(Default)]
    struct RecordingCreation {
        events: Vec<&'static str>,
        executor_ids: Vec<usize>,
        fail: Option<&'static str>,
    }
    impl RecordingCreation {
        fn record(&mut self, step: &'static str, executor: &mut dyn Executor) -> Result<()> {
            self.events.push(step);
            self.executor_ids.push(executor as *mut dyn Executor as *mut () as usize);
            if self.fail == Some(step) {
                return Err(Error::ConflictError(step.to_string()));
            }
            Ok(())
        }
    }
    #[async_trait::async_trait]
    impl CreationSteps for RecordingCreation {
        async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("document", executor)
        }
        async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("return_head_and_first_line", executor)
        }
        async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("audit", executor)
        }
    }
    #[tokio::test]
    async fn no_approval_creation_keeps_one_executor_and_write_order() {
        let mut executor = TestExecutor::default();
        let id = &mut executor as *mut TestExecutor as usize;
        let mut steps = RecordingCreation::default();
        persist_creation(&mut steps, &mut executor).await.unwrap();
        assert_eq!(steps.events, ["document", "return_head_and_first_line", "audit"]);
        assert_eq!(steps.executor_ids, [id, id, id]);
    }
    #[tokio::test]
    async fn no_approval_creation_preserves_first_error_and_stops_later_writes() {
        let all = ["document", "return_head_and_first_line", "audit"];
        for (at, fail) in all.iter().enumerate() {
            let mut executor = TestExecutor::default();
            let mut steps = RecordingCreation { fail: Some(*fail), ..Default::default() };
            let error = persist_creation(&mut steps, &mut executor).await.unwrap_err();
            assert!(matches!(error, Error::ConflictError(message) if message == *fail));
            assert_eq!(steps.events, all[..=at]);
        }
    }
}

#[cfg(test)]
mod quantity_tests {
    use std::str::FromStr;

    use erp_core::money::Quantity;
    use erp_returns::entity::returns::CaseType;

    use super::{Error, validate_case_quantity};

    fn quantity(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }

    #[test]
    fn accepted_batch_rejects_refusal_but_allows_post_acceptance_return() {
        let one = quantity("1");
        assert!(matches!(
            validate_case_quantity(CaseType::Reject, one, one, one),
            Err(Error::ValidationError(_))
        ));
        assert!(validate_case_quantity(CaseType::Return, one, one, one).is_ok());
        assert!(matches!(
            validate_case_quantity(CaseType::Return, one, quantity("0"), one),
            Err(Error::ValidationError(_))
        ));
    }

    #[test]
    fn refuses_only_the_remaining_unaccepted_quantity() {
        let shipped = quantity("4");
        let accepted = quantity("2");
        assert!(validate_case_quantity(CaseType::Reject, shipped, accepted, quantity("2")).is_ok());
        assert!(matches!(
            validate_case_quantity(CaseType::Reject, shipped, accepted, quantity("3")),
            Err(Error::ValidationError(_))
        ));
    }
}

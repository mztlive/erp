//! PurchaseReturnOrder 无审批登记、业务创建、仓库退货出库与审计的原子流程。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::PurchaseReturnOrderId;
use erp_identity::AccessTarget;
use erp_inventory::service::returns::{PurchaseReturnOutLine, post_purchase_return_out_line};
use erp_permissions::{internal, returns};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_read_models::returns_center::ReturnsReadService;
use erp_read_models::returns_center::dto::{PurchaseReturnLineView, PurchaseReturnOrderView};
use erp_returns::dto::{CreatePurchaseReturnOrderRequest, OutboundPurchaseReturnOrderRequest};
use erp_returns::entity::returns::{PurchaseReturnLine, PurchaseReturnOrder};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::purchase_return::{
    build_purchase_return_order_and_lines, persist_purchase_return_order_with_lines,
};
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
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 建立采购退货单与全部明细行（跨集合事务写入）。
    ///
    /// 同一事务校验来源采购单与生效版本明细归属、注册 `BusinessDocument`（`NO_APPROVAL`）并写入退货单与全部明细。
    /// 公司仓退供应商模式自动进入 `PendingExecution` 等待仓库执行出库。
    pub async fn create_purchase_return_order(
        &self,
        req: CreatePurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let (_, order, lines) = build_purchase_return_order_and_lines(req, actor.id())?;
        let process = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    persist_created_purchase_return_order(
                        &process.db,
                        &process.rbac,
                        order,
                        lines,
                        actor,
                        executor,
                    )
                    .await
                })
            })
            .await
    }

    /// 仓储执行公司仓采购退货出库：逐行校验并扣减仓库可用库存、写 `PurchaseReturnOut` 流水，并将单据推进至 `Returned`。
    pub async fn outbound_purchase_return_order(
        &self,
        id: &str,
        req: OutboundPurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_OUTBOUND,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
                    order
                        .ensure_outbound_executable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
                    let lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
                        .await?;
                    if lines.is_empty() {
                        return Err(Error::ValidationError("采购退货单缺少明细行，无法执行出库".to_string()));
                    }

                    let now = Instant::now();
                    for line in &lines {
                        let warehouse_id = line.warehouse_id.clone().ok_or_else(|| {
                            Error::ValidationError("公司仓采购退货明细缺少出库仓库".to_string())
                        })?;
                        let po_rev_line = db
                            .purchase_order_revision_lines()
                            .find_by_id(line.purchase_order_revision_line_id.as_ref(), executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("原采购明细版本不存在".to_string()))?;
                        let sku_id = po_rev_line.sku_id.ok_or_else(|| {
                            Error::ValidationError(
                                "原采购明细不是商品行（缺少 SKU），无法执行仓库退货出库".to_string(),
                            )
                        })?;
                        post_purchase_return_out_line(
                            &db,
                            executor,
                            &PurchaseReturnOutLine {
                                purchase_return_order_id: order.base.id.clone(),
                                purchase_return_line_id: line.base.id.clone(),
                                warehouse_id,
                                sku_id,
                                quantity: line.return_quantity,
                            },
                            now,
                            actor.id(),
                        )
                        .await?;
                    }

                    order.mark_returned(actor.id())?;
                    db.purchase_return_orders().update(&mut order, executor).await?;

                    let audit = actor.clone().resource_log(
                        "purchase_return_order.outbound",
                        "purchase_return_order",
                        order.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;

                    Ok(PurchaseReturnOrderView {
                        id: order.base.id,
                        purchase_return_no: order.purchase_return_no,
                        purchase_order_id: order.purchase_order_id.to_string(),
                        sales_return_case_id: order.sales_return_case_id.map(|id| id.to_string()),
                        return_mode: order.return_mode,
                        status: order.stable.status(),
                        version: order.base.version,
                        created_at: order.base.created_at,
                        lines: lines
                            .into_iter()
                            .map(|line| PurchaseReturnLineView {
                                id: line.base.id,
                                purchase_order_revision_line_id: line
                                    .purchase_order_revision_line_id
                                    .to_string(),
                                return_quantity: line.return_quantity,
                                warehouse_id: line.warehouse_id.map(|w| w.to_string()),
                            })
                            .collect(),
                    })
                })
            })
            .await
    }
}

// 采购退货创建必须跳过绑定：政策只能是 `NO_APPROVAL`。返回 `SkipNoApproval`。政策缺失或误登记为必须审批时返回部署不变量错误。
fn purchase_return_create_binding_decision() -> Result<BindingDecision> {
    let policy = policy_of(DocumentType::PurchaseReturnOrder)?;
    match &policy {
        DocumentApprovalPolicy::NoApproval(no_approval) => {
            if no_approval.document_type != DocumentType::PurchaseReturnOrder {
                return Err(Error::Internal("采购退货政策类型不匹配".to_string()));
            }
            Ok(binding_decision(policy.requirement()))
        },
        DocumentApprovalPolicy::ProcessRequired(_) => {
            Err(Error::Internal("采购退货必须是 NO_APPROVAL，不得绑定流程".to_string()))
        },
    }
}

// 确认采购退货创建路径不得查询发布定义。绑定决定不是跳过时返回错误。
fn ensure_purchase_return_skips_approval_binding() -> Result<BindingDecision> {
    let decision = purchase_return_create_binding_decision()?;
    if decision != BindingDecision::SkipNoApproval {
        return Err(Error::Internal("采购退货创建必须跳过审批绑定".to_string()));
    }
    Ok(decision)
}

// 采购退货不得注册空审批适配器。适配器登记存在时返回部署不变量错误。
fn ensure_purchase_return_has_no_adapter() -> Result<()> {
    if adapter_spec_of(DocumentType::PurchaseReturnOrder).is_ok() {
        return Err(Error::Internal("采购退货不得注册审批适配器".to_string()));
    }
    Ok(())
}

// 原采购单作为绑定上下文组织，不得用空串补位。
//
// `order` 为待登记采购退货单。返回非空采购单标识。采购单为空时返回校验错误。
fn purchase_return_binding_organization_id(order: &PurchaseReturnOrder) -> Result<String> {
    let org = order.purchase_order_id.to_string();
    if org.trim().is_empty() {
        return Err(Error::ValidationError("采购退货未关联原采购单，请先核对原单".to_string()));
    }
    Ok(org)
}

// 构造采购退货创建绑定命令。客户端不得提交定义 ID。
//
// `order` 为待登记采购退货单。原采购单为空时返回校验错误。
fn purchase_return_bind_command(
    order: &PurchaseReturnOrder,
    creator_id: &str,
) -> Result<BindPublishedDefinitionCommand> {
    Ok(BindPublishedDefinitionCommand {
        document_type: DocumentType::PurchaseReturnOrder,
        business_object_id: order.base.id.clone(),
        business_object_version: order.base.version,
        context: BindingRevalidationContext::new(
            purchase_return_binding_organization_id(order)?,
            creator_id.to_string(),
        ),
    })
}

// 将绑定端口返回值落实为采购退货注册行：空绑定保持未绑定。
//
// `document` 为采购退货注册行；`binding` 为统一绑定端口返回值。固定返回 `None`。端口返回绑定或注册行已预置绑定时返回错误。
fn apply_purchase_return_create_binding(
    document: &mut BusinessDocument,
    binding: Option<ApprovalDefinitionBinding>,
) -> Result<Option<ApprovalDefinitionBinding>> {
    if binding.is_some() {
        return Err(Error::Internal("采购退货为 NO_APPROVAL，不得写入审批绑定".to_string()));
    }
    if document.approval_binding.is_some() {
        return Err(Error::Internal("采购退货注册行不得预置审批绑定".to_string()));
    }
    if document.document_type != DocumentType::PurchaseReturnOrder {
        return Err(Error::Internal("采购退货创建只能注册 PurchaseReturnOrder 单据".to_string()));
    }
    Ok(None)
}

// 在调用方事务内登记采购退货单据并证明空绑定。
//
// 必须先确认政策跳过，再调用统一绑定端口；不得查询发布定义后假装成功。政策非无审批、端口返回绑定或写入失败时返回错误。
async fn persist_unbound_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let _ = ensure_purchase_return_skips_approval_binding()?;
    ensure_purchase_return_has_no_adapter()?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    apply_purchase_return_create_binding(&mut document, binding)?;
    persist_registered_document(db, &document, executor).await.map_err(crate::Error::from)
}

// 为已构造采购退货登记 `BusinessDocument` 并调用统一绑定端口。绑定端口或注册写入失败时返回错误。
pub(super) async fn register_created_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: &PurchaseReturnOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let bind_command = purchase_return_bind_command(order, actor.id())?;
    let document = new_registered_document(
        &order.base.id,
        DocumentType::PurchaseReturnOrder,
        order.purchase_return_no.clone(),
    )
    .map_err(crate::Error::from)?;
    persist_unbound_purchase_return_document(db, rbac, document, &bind_command, actor, executor).await
}

// 在创建事务内校验采购来源、写入退货单和全部明细并登记无绑定单据。
async fn persist_created_purchase_return_order(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: PurchaseReturnOrder,
    lines: Vec<PurchaseReturnLine>,
    actor: AuditActor,
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnOrderView> {
    rbac.identity
        .require(
            &actor,
            &internal::PURCHASE_RETURN_SOURCE,
            AccessTarget::record(order.purchase_order_id.as_ref())?,
            executor,
        )
        .await?;

    let po = db
        .purchase_orders()
        .find_by_id(order.purchase_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("原采购单不存在".to_string()))?;
    let rev_id = po
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(|| Error::ValidationError("原采购单尚未生效，不能创建采购退货单".to_string()))?;
    let rev_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&[rev_id.into()], executor).await?;
    let valid_po_lines: HashSet<&str> = rev_lines.iter().map(|l| l.base.id.as_str()).collect();
    for line in &lines {
        if !valid_po_lines.contains(line.purchase_order_revision_line_id.as_ref()) {
            return Err(Error::ValidationError("采购退货明细不属于原采购单当前生效版本".to_string()));
        }
    }

    let audit = actor.clone().resource_log(
        "purchase_return_order.create",
        "purchase_return_order",
        order.base.id.clone(),
    )?;
    let mut creation = MongoCreation { db, rbac, order: &order, lines: &lines, actor: &actor, audit: &audit };
    persist_creation(&mut creation, executor).await?;

    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
        .purchase_return_created_result(&order.base.id, order.purchase_order_id.as_ref(), &actor, executor)
        .await?)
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
    order: &'a PurchaseReturnOrder,
    lines: &'a [PurchaseReturnLine],
    actor: &'a AuditActor,
    audit: &'a erp_audit::AuditLog,
}

#[async_trait::async_trait]
impl CreationSteps for MongoCreation<'_> {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
        register_created_purchase_return_document(self.db, self.rbac, self.order, self.actor, executor).await
    }
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_purchase_return_order_with_lines(self.db, self.order, self.lines, executor).await?;
        Ok(())
    }
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_log(self.db, self.audit, executor).await?;
        Ok(())
    }
}

#[cfg(test)]
mod purchase_return_no_approval_tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
    use erp_returns::entity::returns::{PurchaseReturnOrderData, ReturnMode};
    use erp_workflow::service::approval::binding::binding_from_published;
    use erp_workflow::service::document_registry::new_registered_document;

    use super::{
        BindingDecision, DocumentApprovalPolicy, DocumentType, PurchaseReturnOrder,
        apply_purchase_return_create_binding, ensure_purchase_return_has_no_adapter,
        ensure_purchase_return_skips_approval_binding, policy_of, purchase_return_bind_command,
        purchase_return_create_binding_decision,
    };

    fn draft_order() -> PurchaseReturnOrder {
        PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: None,
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "admin-1",
        )
        .expect("草稿必须可构造")
    }

    // 验证采购退货只登记 `document_type`、`approval_requirement`、`process_kind`，不为无审批单据注册空适配器。
    #[test]
    fn purchase_return_policy_is_no_approval_identity_only() {
        let policy = policy_of(DocumentType::PurchaseReturnOrder).expect("采购退货政策必须存在");
        let DocumentApprovalPolicy::NoApproval(no_approval) = &policy else {
            panic!("采购退货必须是 NO_APPROVAL");
        };
        assert_eq!(no_approval.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(no_approval.process_kind, ProcessKind::PurchaseReturnOrder);
        assert_eq!(
            purchase_return_create_binding_decision().expect("绑定决定"),
            BindingDecision::SkipNoApproval
        );
        assert_eq!(
            ensure_purchase_return_skips_approval_binding().expect("必须跳过"),
            BindingDecision::SkipNoApproval
        );
        ensure_purchase_return_has_no_adapter().expect("不得注册空适配器");
    }

    // 验证创建采购退货仍注册 `BusinessDocument`；统一端口只能返回空绑定，注册行保持未绑定。
    #[test]
    fn create_registers_document_and_returns_empty_binding() {
        let order = draft_order();
        let command = purchase_return_bind_command(&order, "admin-1").expect("绑定命令");
        assert_eq!(command.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(command.business_object_id, order.base.id);
        assert_eq!(command.context.organization_id, "po-1");

        let mut document = new_registered_document(
            &order.base.id,
            DocumentType::PurchaseReturnOrder,
            order.purchase_return_no.clone(),
        )
        .expect("可注册");
        assert!(document.approval_binding.is_none());
        let empty = apply_purchase_return_create_binding(&mut document, None).expect("空绑定");
        assert!(empty.is_none());
        assert!(document.approval_binding.is_none());

        let forged =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 1, Instant::from_unix_secs(10))
                .expect("测试绑定");
        assert!(apply_purchase_return_create_binding(&mut document, Some(forged)).is_err());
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
mod creation_authorization_tests {
    use persistence_core::testing::SnapshotExecutor;

    use super::super::testing::{actor, denied, process};
    use super::*;

    // 统一来源授权失败必须先于注册、写入、审计及命令回包读取。
    #[tokio::test]
    async fn creation_authorizes_the_purchase_source_before_any_business_io() {
        let process = process().await;
        let actor = actor();
        let request: CreatePurchaseReturnOrderRequest = serde_json::from_value(serde_json::json!({
            "purchase_return_no": "PR-test",
            "purchase_order_id": "purchase-source",
            "return_mode": "company_warehouse_to_supplier",
            "lines": [{"purchase_order_revision_line_id": "line", "return_quantity": "1", "warehouse_id": "wh-1"}]
        }))
        .unwrap();
        let (_, order, lines) = build_purchase_return_order_and_lines(request, actor.id()).unwrap();

        denied(
            persist_created_purchase_return_order(
                &process.db,
                &process.rbac,
                order,
                lines,
                actor,
                &mut SnapshotExecutor::default(),
            )
            .await,
        );
    }
}

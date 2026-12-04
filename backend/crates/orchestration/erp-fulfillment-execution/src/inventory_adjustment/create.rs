use std::sync::Arc;

use application_core::AuditActor;
use erp_audit::execution::persist_log;
use erp_audit::{AuditActorLogs, AuditLog};
use erp_core::common::time::Instant;
use erp_core::ids::{StockAdjustmentId, StockAdjustmentLineId};
use erp_identity::AuthorizationService;
use erp_inventory::{
    AdjustmentReasonType, CreateStockAdjustmentRequest, DocumentApprovalHistoryPageView, InventoryAction,
    InventoryExt, StockAdjustment, StockAdjustmentData, StockAdjustmentDetailView, StockAdjustmentLine,
    StockAdjustmentLineData, StockAdjustmentLineInput, SubmitStockAdjustmentApprovalTokenView,
};
use erp_read_inventory::inventory_center::document_approval_view_with_history;
use erp_warehouse::WarehouseExt;
use erp_warehouse::authorization::WarehouseAuthorization;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::service::approval::binding::{BindPublishedDefinitionCommand, attach_published_binding};
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::document_registry::{new_registered_document, persist_registered_document};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::InventoryAdjustmentProcess;
use crate::workflow::FulfillmentWorkflow;
use crate::{Error, Result};

impl InventoryAdjustmentProcess {
    /// 创建库存调整单（草稿，跨集合：表头 + 明细 + 绑定 + 审计）。
    ///
    /// 同一事务内注册 `BusinessDocument` 并调用统一绑定端口。无已发布定义时整体失败关闭，不得留下以后补流程的单据。
    ///
    /// `req` 为创建请求（表头 + 明细）。返回新建调整单的完整详情视图。`ValidationError`：请求体校验失败。
    ///
    /// `ConflictError`：调整单号重复或流程未配置。`RepositoryError`：数据库写入失败。
    #[tracing::instrument(
        name = "inventory.stock_adjustment_create",
        skip_all,
        fields(layer = "service", domain = "inventory", operation = "stock_adjustment_create")
    )]
    pub async fn create_stock_adjustment(
        &self,
        req: CreateStockAdjustmentRequest,
        actor: &AuditActor,
    ) -> Result<StockAdjustmentDetailView> {
        req.validate()?;
        let balance_id = req.balance_id.clone();
        let expected_balance_version = req.expected_balance_version;

        let id = StockAdjustmentId::new(next_id());
        let adjustment = StockAdjustment::new(
            id.clone(),
            StockAdjustmentData {
                adjustment_no: req.adjustment_no,
                warehouse_id: req.warehouse_id,
                reason_type: req.reason_type,
                prepared_by: actor.id().to_string(),
                note: req.note,
                occurred_at: req.occurred_at.map(Instant::from_unix_secs),
            },
            actor.id(),
        )?;
        let lines = build_adjustment_lines(&id, adjustment.reason_type, &req.lines)?;

        let audit =
            actor.clone().resource_log("stock_adjustment.create", "stock_adjustment", id.to_string())?;
        let document =
            new_registered_document(&id, DocumentType::StockAdjustment, adjustment.adjustment_no.clone())
                .map_err(crate::Error::from)?;
        let bind_command = BindPublishedDefinitionCommand {
            document_type: DocumentType::StockAdjustment,
            business_object_id: id.to_string(),
            business_object_version: adjustment.base.version,
            context: BindingRevalidationContext::new(
                adjustment.warehouse_id.to_string(),
                actor.id().to_string(),
            ),
        };

        persist_created_adjustment(
            &self.db,
            CreatedAdjustmentPersist {
                authorization: self.identity.clone(),
                workflow: self.workflow.clone(),
                adjustment: adjustment.clone(),
                lines,
                document,
                bind_command,
                audit,
                actor: actor.clone(),
                balance_id,
                expected_balance_version,
            },
        )
        .await
    }
}

/// 库存调整单创建事务的单据、绑定与审计载荷。
///
/// # 用途
/// 将调整单、明细、单据注册、绑定命令与审计打包后一次写入。
///
/// # 参数
/// 无
///
/// # 返回
/// 无
///
/// # 错误
/// 无
///
/// # 关键业务约束
/// 绑定失败必须回滚业务实体，不得留下以后补流程的单据。
struct CreatedAdjustmentPersist {
    authorization: Arc<AuthorizationService>,
    workflow: Arc<dyn FulfillmentWorkflow>,
    /// 已构造的调整单。
    adjustment: StockAdjustment,
    /// 调整明细。
    lines: Vec<StockAdjustmentLine>,
    /// 待登记单据。
    document: BusinessDocument,
    /// 发布定义绑定命令。
    bind_command: BindPublishedDefinitionCommand,
    /// 已构造审计。
    audit: AuditLog,
    /// 审计操作人。
    actor: AuditActor,
    /// 用户发起时所依据的库存余额行。
    balance_id: String,
    /// 用户发起时看到的库存余额版本。
    expected_balance_version: u64,
}

// 在创建事务内写入调整单、绑定发布定义并登记单据。
//
// 绑定失败必须回滚业务实体，不得留下以后补流程的单据。
//
// 在同一事务内写入调整单、绑定与审计。
//
// `persist` 为调整单、单据绑定与审计。写入成功时返回新建调整单的完整详情。无发布定义、人员重验失败或写入失败时返回错误。
//
// 绑定失败必须整体回滚。
async fn persist_created_adjustment(
    db: &Database,
    persist: CreatedAdjustmentPersist,
) -> Result<StockAdjustmentDetailView> {
    let db = db.clone();
    let client = db.client().clone();
    client
        .with_transaction(move |executor| {
            Box::pin(async move { apply_created_adjustment(&db, persist, executor).await })
        })
        .await
}

// 在原创建事务内重验来源余额；授权失败先于仓库和余额读取返回。
async fn validate_creation_source(
    db: &Database,
    persist: &CreatedAdjustmentPersist,
    executor: &mut dyn Executor,
) -> Result<()> {
    WarehouseAuthorization::new(
        db.clone(),
        persist.authorization.clone(),
        InventoryAction::Create.warehouse_permission(),
    )
    .require(&persist.actor, persist.adjustment.warehouse_id.as_ref(), executor)
    .await?;
    db.warehouse().warehouse(persist.adjustment.warehouse_id.as_ref(), executor).await?.ok_or_else(|| {
        Error::NotFound(crate::errors::messages::inventory_adjustment::WAREHOUSE_NOT_FOUND.to_string())
    })?;

    let balance = db.inventory().stock_balance(&persist.balance_id, executor).await?.ok_or_else(|| {
        Error::NotFound(crate::errors::messages::inventory_adjustment::INVENTORY_NOT_FOUND.to_string())
    })?;
    if balance.warehouse_id != persist.adjustment.warehouse_id {
        return Err(Error::NotFound(
            crate::errors::messages::inventory_adjustment::INVENTORY_NOT_FOUND.to_string(),
        ));
    }
    if !balance.matches_version(persist.expected_balance_version) {
        return Err(Error::ConflictError(
            crate::errors::messages::inventory_adjustment::INVENTORY_CHANGED.to_string(),
        ));
    }
    if !balance.matches_adjustment_dimensions(&persist.adjustment, &persist.lines) {
        return Err(Error::ValidationError(
            crate::errors::messages::inventory_adjustment::INVENTORY_MISMATCH.to_string(),
        ));
    }
    Ok(())
}

// 单据、绑定和审计沿同一执行器顺序写入，响应使用本事务内的已知事实。
async fn apply_created_adjustment(
    db: &Database,
    persist: CreatedAdjustmentPersist,
    executor: &mut dyn Executor,
) -> Result<StockAdjustmentDetailView> {
    validate_creation_source(db, &persist, executor).await?;
    let CreatedAdjustmentPersist {
        adjustment,
        lines,
        mut document,
        bind_command,
        audit,
        actor,
        workflow,
        ..
    } = persist;

    // 提交资格沿已持久化的来源对象检查仓库范围，须先在同一事务内写入新单据。
    db.inventory().create_stock_adjustment_with_lines(&adjustment, &lines, executor).await?;
    let can_submit =
        match workflow.as_ref().authorize_stock_adjustment_submit(&adjustment, &actor, executor).await {
            Ok(()) => true,
            Err(Error::Forbidden(_)) => false,
            Err(error) => return Err(error),
        };

    let binding =
        persist_bound_document(db, workflow.as_ref(), &mut document, &bind_command, &actor, executor).await?;
    persist_log(db, &audit, executor).await?;
    created_adjustment_detail(adjustment, lines, binding, can_submit)
}

// 使用创建事务已持有的事实构造成功响应，避免提交后再次授权或查询失败。
fn created_adjustment_detail(
    adjustment: StockAdjustment,
    lines: Vec<StockAdjustmentLine>,
    binding: ApprovalDefinitionBinding,
    can_submit: bool,
) -> Result<StockAdjustmentDetailView> {
    let submit_command = if can_submit {
        let expected_subject_version =
            adjustment.approval_subject_version.checked_add(1).ok_or_else(|| {
                Error::ConflictError(
                    crate::errors::messages::inventory_adjustment::INVENTORY_APPROVAL_REVISION_CONFLICT
                        .to_string(),
                )
            })?;
        Some(SubmitStockAdjustmentApprovalTokenView {
            expected_version: adjustment.base.version.to_string(),
            expected_subject_version: expected_subject_version.to_string(),
        })
    } else {
        None
    };

    let approval = document_approval_view_with_history(
        Some(&binding),
        None,
        Vec::new(),
        DocumentApprovalHistoryPageView { next_cursor: None, has_more: false },
        adjustment.status,
        submit_command,
        None,
    );
    Ok(StockAdjustmentDetailView {
        adjustment: adjustment.into(),
        lines: lines.into_iter().map(Into::into).collect(),
        posted_movements: Vec::new(),
        approval,
    })
}

// 查询发布定义、写入绑定并持久化注册行。无发布定义或绑定失败时返回错误，调用方必须回滚。
async fn persist_bound_document(
    db: &Database,
    workflow: &dyn FulfillmentWorkflow,
    document: &mut BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<ApprovalDefinitionBinding> {
    let binding = workflow.bind_document(bind_command, actor, executor).await?;
    let binding = binding.ok_or_else(|| {
        Error::Internal(crate::errors::messages::inventory_adjustment::INVENTORY_BINDING_REQUIRED.to_string())
    })?;
    attach_published_binding(document, binding.clone())?;
    persist_registered_document(db, document, executor).await.map_err(crate::Error::from)?;
    Ok(binding)
}

// 构建调整明细实体集合（明细主键逐条生成）。
//
// `adjustment_id` 为调整单主键；`reason_type` 为调整原因，用于校验明细方向；`inputs` 为明细输入。返回明细实体集合。
//
// 明细数量非正时返回错误（实体构造）。
fn build_adjustment_lines(
    adjustment_id: &StockAdjustmentId,
    reason_type: AdjustmentReasonType,
    inputs: &[StockAdjustmentLineInput],
) -> Result<Vec<StockAdjustmentLine>> {
    let mut lines = Vec::with_capacity(inputs.len());
    for input in inputs {
        lines.push(
            StockAdjustmentLine::new_for_reason(
                StockAdjustmentLineId::new(next_id()),
                reason_type,
                StockAdjustmentLineData {
                    stock_adjustment_id: adjustment_id.clone(),
                    sku_id: input.sku_id.clone(),
                    quantity: input.quantity,
                    direction: input.direction,
                },
            )
            .map_err(Error::Logic)?,
        );
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use bpm::ids::ApprovalProcessDefinitionId;
    use entity_core::BaseModel;
    use erp_core::common::time::Instant;
    use erp_core::ids::{SkuId, StockAdjustmentId, WarehouseId};
    use erp_core::money::Quantity;
    use erp_inventory::{AdjustmentReasonType, MovementDirection, StockAdjustment, StockAdjustmentState};
    use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;

    use super::{StockAdjustmentLineInput, build_adjustment_lines, created_adjustment_detail};
    use crate::Error;

    // 使用固定元数据构造尚未提交的调整单与完整审批绑定。
    fn created_draft() -> (StockAdjustment, ApprovalDefinitionBinding) {
        let adjustment = StockAdjustment {
            base: BaseModel::fake(),
            created_by: "user-1".to_string(),
            adjustment_no: "ADJ-1".to_string(),
            warehouse_id: WarehouseId::new("wh-1"),
            reason_type: AdjustmentReasonType::StockGain,
            status: StockAdjustmentState::Draft,
            prepared_by: "user-1".to_string(),
            reviewed_by: None,
            finance_reviewed_by: None,
            note: None,
            occurred_at: None,
            approval_subject_version: 0,
        };
        let binding = ApprovalDefinitionBinding::new(
            ApprovalProcessDefinitionId::new("def-1"),
            2,
            Instant::from_unix_secs(1),
        )
        .unwrap();
        (adjustment, binding)
    }

    // 已获提交资格的新草稿立即返回权威版本令牌与提交动作。
    #[test]
    fn created_draft_with_submit_authorization_returns_command() {
        let (mut adjustment, binding) = created_draft();
        adjustment.base.version = 7;
        let view = created_adjustment_detail(adjustment, Vec::new(), binding, true).unwrap();
        let token = view.approval.submit_command.unwrap();
        assert_eq!(token.expected_version, "7");
        assert_eq!(token.expected_subject_version, "1");
        assert_eq!(view.approval.allowed_actions, ["SUBMIT"]);
        assert_eq!(view.approval.definition.unwrap().id, "def-1");
        assert!(view.approval.instance.is_none());
    }

    // 仅有创建资格时保留成功草稿与绑定，不能返回提交令牌。
    #[test]
    fn created_draft_without_submit_authorization_has_no_command() {
        let (adjustment, binding) = created_draft();
        let view = created_adjustment_detail(adjustment, Vec::new(), binding, false).unwrap();
        assert_eq!(view.adjustment.adjustment_no, "ADJ-1");
        assert_eq!(view.approval.definition.unwrap().id, "def-1");
        assert!(view.approval.submit_command.is_none());
        assert!(view.approval.allowed_actions.is_empty());
    }

    // 主题版本达到上限时返回具体冲突，不能生成回绕的提交令牌。
    #[test]
    fn created_draft_rejects_submit_subject_version_overflow() {
        let (mut adjustment, binding) = created_draft();
        adjustment.approval_subject_version = u32::MAX;
        let error = created_adjustment_detail(adjustment, Vec::new(), binding, true).unwrap_err();
        assert!(matches!(error, Error::ConflictError(message) if message == "库存调整审批主题版本已达上限"));
    }

    #[test]
    fn adjustment_lines_are_built_with_entity_validation() {
        let lines = build_adjustment_lines(
            &StockAdjustmentId::new("adj-1"),
            AdjustmentReasonType::StockGain,
            &[StockAdjustmentLineInput {
                sku_id: SkuId::new("sku-1"),
                quantity: Quantity::from_str("2").unwrap(),
                direction: MovementDirection::Increase,
            }],
        )
        .unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].quantity, Quantity::from_str("2").unwrap());

        let invalid_quantity = build_adjustment_lines(
            &StockAdjustmentId::new("adj-2"),
            AdjustmentReasonType::StockGain,
            &[StockAdjustmentLineInput {
                sku_id: SkuId::new("sku-1"),
                quantity: Quantity::from_str("0").unwrap(),
                direction: MovementDirection::Increase,
            }],
        );
        assert!(invalid_quantity.is_err(), "调整数量必须为正数");

        let invalid_direction = build_adjustment_lines(
            &StockAdjustmentId::new("adj-3"),
            AdjustmentReasonType::StockLoss,
            &[StockAdjustmentLineInput {
                sku_id: SkuId::new("sku-1"),
                quantity: Quantity::from_str("1").unwrap(),
                direction: MovementDirection::Increase,
            }],
        );
        assert!(invalid_direction.is_err(), "盘亏明细必须为减少方向");
    }
}

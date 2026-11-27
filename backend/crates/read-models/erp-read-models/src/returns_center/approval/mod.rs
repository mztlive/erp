//! 逆向资金单据的只读审批摘要。
mod runtime;
use erp_returns::entity::returns::{
    CustomerRefundStatus, PaymentReversalStatus, PurchaseReturnStatus, ReceiptReversalStatus,
    SalesReturnCaseStatus, SupplierRefundStatus,
};
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::service::document_registry::find_approval_binding;
use persistence_core::Executor;
pub(super) use runtime::load_runtime;

use super::dto::{
    DocumentApprovalDefinitionView, DocumentApprovalHistoryPageView, DocumentApprovalInstanceView,
    DocumentApprovalView,
};
/// 详情最近审批历史条数上限。完整历史走分页端点。
pub const RECENT_HISTORY_LIMIT: usize = 8;

// 生成退货退款审批视图时，逆向资金单据只读审批：requirement 固定，动作只由草稿/审批中决定。
fn process_required_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    is_draft: bool,
    is_in_approval: bool,
) -> DocumentApprovalView {
    DocumentApprovalView {
        requirement: "PROCESS_REQUIRED".to_string(),
        definition: binding.map(DocumentApprovalDefinitionView::from),
        instance,
        recent_history: Vec::new(),
        history_page: DocumentApprovalHistoryPageView::default(),
        allowed_actions: process_required_allowed_actions(is_draft, is_in_approval),
    }
}

fn process_required_allowed_actions(is_draft: bool, is_in_approval: bool) -> Vec<String> {
    if is_draft {
        vec!["SUBMIT".to_string()]
    } else if is_in_approval {
        vec!["CANCEL".to_string()]
    } else {
        Vec::new()
    }
}

/// 为退货退款审批组装审批视图时，只使用冻结的定义绑定与实际读到的可选实例。
///
/// 创建后未提交只返回绑定定义；客户端不得据此选择定义或审批人。
///
/// # 参数
/// * `binding` - 创建时冻结的定义绑定
/// * `instance` - 已启动时的实例摘要
/// * `status` - 当前业务状态
///
/// # 返回
/// 返回有界只读审批结构。
pub fn document_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: CustomerRefundStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, CustomerRefundStatus::Draft | CustomerRefundStatus::Rejected),
        matches!(status, CustomerRefundStatus::InApproval),
    )
}

/// 由绑定与可选实例事实生成供应商退款只读审批结构。
///
/// 创建后未提交只返回绑定定义；客户端不得据此选择定义或审批人。
///
/// # 参数
/// * `binding` - 创建时冻结的定义绑定
/// * `instance` - 已启动时的实例摘要
/// * `status` - 当前业务状态
///
/// # 返回
/// 返回有界只读审批结构。
pub fn supplier_refund_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: SupplierRefundStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, SupplierRefundStatus::Draft | SupplierRefundStatus::Rejected),
        matches!(status, SupplierRefundStatus::InApproval),
    )
}

/// 由绑定与可选实例事实生成回款冲正只读审批结构。
///
/// 创建后未提交只返回绑定定义；客户端不得据此选择定义或审批人。
///
/// # 参数
/// * `binding` - 创建时冻结的定义绑定
/// * `instance` - 已启动时的实例摘要
/// * `status` - 当前业务状态
///
/// # 返回
/// 返回有界只读审批结构。
pub fn receipt_reversal_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: ReceiptReversalStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, ReceiptReversalStatus::Draft | ReceiptReversalStatus::Rejected),
        matches!(status, ReceiptReversalStatus::InApproval),
    )
}

/// 由绑定与可选实例事实生成付款冲正只读审批结构。
///
/// 创建后未提交只返回绑定定义；客户端不得据此选择定义或审批人。
///
/// # 参数
/// * `binding` - 创建时冻结的定义绑定
/// * `instance` - 已启动时的实例摘要
/// * `status` - 当前业务状态
///
/// # 返回
/// 返回有界只读审批结构。
pub fn payment_reversal_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: PaymentReversalStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, PaymentReversalStatus::Draft | PaymentReversalStatus::Rejected),
        matches!(status, PaymentReversalStatus::InApproval),
    )
}

/// 由绑定与可选实例事实生成销售退货/异常处理单只读审批结构。
pub fn sales_return_case_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: SalesReturnCaseStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::Rejected),
        matches!(status, SalesReturnCaseStatus::InApproval),
    )
}

/// 由绑定与可选实例事实生成采购退货单只读审批结构。
pub fn purchase_return_order_approval_view(
    binding: Option<&ApprovalDefinitionBinding>,
    instance: Option<DocumentApprovalInstanceView>,
    status: PurchaseReturnStatus,
) -> DocumentApprovalView {
    process_required_view(
        binding,
        instance,
        matches!(status, PurchaseReturnStatus::Draft | PurchaseReturnStatus::Rejected),
        matches!(status, PurchaseReturnStatus::InApproval),
    )
}

// 处理退货退款审批时，缺注册行时把 NotFound 吞成未绑定，其它错误原样上抛。
//
// 调用参数：
// * `document_id` - 业务单据主键
//
// 返回冻结绑定；单据未注册或未绑定时为 `None`。
//
// 失败边界：
// 仓储失败等非 NotFound 错误原样返回。
pub(super) async fn optional_approval_binding(
    db: &mongodb::Database,
    document_id: &str,
    executor: &mut dyn Executor,
) -> crate::Result<Option<ApprovalDefinitionBinding>> {
    binding_or_none(find_approval_binding(db, document_id, executor).await.map_err(crate::Error::from))
}

fn binding_or_none(
    result: crate::Result<Option<ApprovalDefinitionBinding>>,
) -> crate::Result<Option<ApprovalDefinitionBinding>> {
    match result {
        Ok(binding) => Ok(binding),
        Err(crate::Error::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_workflow::service::approval::binding::binding_from_published;

    use super::*;

    #[test]
    fn process_required_actions_follow_draft_and_in_approval() {
        let draft = process_required_view(None, None, true, false);
        assert_eq!(draft.requirement, "PROCESS_REQUIRED");
        assert!(draft.definition.is_none());
        assert_eq!(draft.allowed_actions, vec!["SUBMIT".to_string()]);

        let running = process_required_view(None, None, false, true);
        assert_eq!(running.allowed_actions, vec!["CANCEL".to_string()]);

        let other = process_required_view(None, None, false, false);
        assert!(other.allowed_actions.is_empty());
        assert!(other.recent_history.len() <= RECENT_HISTORY_LIMIT);
    }

    #[test]
    fn process_required_wrappers_keep_status_actions_and_history_cap() {
        let binding =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 2, Instant::from_unix_secs(1))
                .unwrap();
        let views = [
            document_approval_view(Some(&binding), None, CustomerRefundStatus::Rejected),
            supplier_refund_approval_view(Some(&binding), None, SupplierRefundStatus::Rejected),
            receipt_reversal_approval_view(Some(&binding), None, ReceiptReversalStatus::Rejected),
            payment_reversal_approval_view(Some(&binding), None, PaymentReversalStatus::Rejected),
            document_approval_view(Some(&binding), None, CustomerRefundStatus::Draft),
            supplier_refund_approval_view(Some(&binding), None, SupplierRefundStatus::Draft),
            receipt_reversal_approval_view(Some(&binding), None, ReceiptReversalStatus::Draft),
            payment_reversal_approval_view(Some(&binding), None, PaymentReversalStatus::Draft),
        ];
        for view in views {
            assert_eq!(view.requirement, "PROCESS_REQUIRED");
            assert_eq!(view.definition.as_ref().unwrap().id, "def-1");
            assert!(view.instance.is_none());
            assert!(view.recent_history.len() <= RECENT_HISTORY_LIMIT);
            assert_eq!(view.allowed_actions, vec!["SUBMIT".to_string()]);
            assert!(!view.allowed_actions.iter().any(|item| item.contains("DEFINITION")));
        }

        assert_eq!(
            document_approval_view(Some(&binding), None, CustomerRefundStatus::InApproval).allowed_actions,
            vec!["CANCEL".to_string()]
        );
        assert_eq!(
            supplier_refund_approval_view(Some(&binding), None, SupplierRefundStatus::InApproval)
                .allowed_actions,
            vec!["CANCEL".to_string()]
        );
        assert_eq!(
            receipt_reversal_approval_view(Some(&binding), None, ReceiptReversalStatus::InApproval)
                .allowed_actions,
            vec!["CANCEL".to_string()]
        );
        assert_eq!(
            payment_reversal_approval_view(Some(&binding), None, PaymentReversalStatus::InApproval)
                .allowed_actions,
            vec!["CANCEL".to_string()]
        );
    }

    #[test]
    fn missing_registry_not_found_becomes_unbound() {
        assert!(matches!(binding_or_none(Ok(None)), Ok(None)));
        assert!(matches!(binding_or_none(Err(crate::Error::NotFound("业务单据未注册".into()))), Ok(None)));
        assert!(matches!(
            binding_or_none(Err(crate::Error::ValidationError("x".into()))),
            Err(crate::Error::ValidationError(_))
        ));
    }
}

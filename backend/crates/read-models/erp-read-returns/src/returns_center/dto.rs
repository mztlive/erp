//! 域 D21 `returns` 的 DTO（Handler 直接复用，禁止在 handler 内重复定义同构类型）。
//!
//! 字段名与 HTTP 契约一致（api-contract.md）：分页参数扁平传递；时间一律秒级
//! 时间戳；金额一律十进制字符串；数量一律十进制字符串。
//! 契约来源：W05 销售单、W09 收货发货、W11 客户往来、W12 供应商往来。

use application_core::{normalized_text, page_or_default, page_size_or_default};
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAccountId, PurchaseOrderId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::{Amount, Quantity, UnitPrice};
use erp_returns::entity::returns::{
    CustomerRefundStatus, PaymentReversalStatus, PurchaseReturnStatus, ReceiptReversalStatus, ReturnMode,
    SupplierRefundStatus,
};
use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::Result;

/// 采购退货单列表允许的排序字段白名单。
pub(crate) const PURCHASE_RETURN_ORDER_SORT_FIELDS: &[&str] = &["created_at"];
/// 客户退款列表允许的排序字段白名单。
pub(crate) const CUSTOMER_REFUND_SORT_FIELDS: &[&str] = &["occurred_at", "amount", "created_at"];
/// 排序方向。
pub use application_core::SortDir;

/// 归一化后的分页查询 DTO。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageParams {
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数（已 clamp 到 1–100）。
    pub page_size: u32,
    /// 排序字段（已过白名单校验）。
    pub sort_by: &'static str,
    /// 排序方向。
    pub sort_dir: SortDir,
}

/// 契约目标形状的分页响应（api-contract §3）。
pub use application_core::PageView;
/// 校验排序参数（白名单 + 方向），返回归一化排序字段与方向。
///
/// # 参数
/// * `sort_by` - 可选排序字段；空白视为未提供
/// * `sort_dir` - 可选排序方向；空白视为未提供
/// * `allowed_fields` - 白名单
///
/// # 返回
/// 返回 `(排序字段, 方向)`；未提供时默认 `("created_at", Desc)`。
///
/// # 错误
/// 字段不在白名单或方向不是 `asc`/`desc` 时返回 `ValidationError`。
pub(crate) use application_core::normalize_sort;

// ---------------------------------------------------------------------------
// 销售退货/拒收处理单（sales_return_case）

/// 带 BPM 审批摘要的销售售后处理单响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SalesReturnCaseApprovalView {
    /// 处理单主体及明细字段。
    #[serde(flatten)]
    pub inner: erp_returns::dto::SalesReturnCaseView,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
    /// 当前操作者在详情快照中的售后处置资格。
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub disposition: Option<SalesReturnDispositionView>,
}

/// 按采购单号排序的整批创建结果，自有库存分单排在最后。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BatchCreateSalesReturnCasesView {
    pub application_batch_id: Option<String>,
    pub cases: Vec<SalesReturnCaseApprovalView>,
}

/// 仅在售后详情中返回，由写入命令复核资格与金额。
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct SalesReturnDispositionView {
    pub can_confirm_credit: bool,
    pub can_keep_in_warehouse: bool,
    pub can_waive_supplier_recovery: bool,
    /// 按实收计算且受审批金额限制的红字金额。缺失时需要人工核定。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_credit_amount: Option<Amount>,
}

// ---------------------------------------------------------------------------
// 采购退货单（purchase_return_order）

/// 采购退货明细响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PurchaseReturnLineView {
    /// 实体主键。
    pub id: String,
    /// 原采购明细。
    pub purchase_order_revision_line_id: String,
    /// 退货数量。
    pub return_quantity: Quantity,
    /// 仓库。
    pub warehouse_id: Option<String>,
    /// 提交冻结的参考采购含税单价（可选）。
    #[serde(default)]
    pub reference_unit_cost_gross: Option<UnitPrice>,
    /// 本行拟红字应付冲减含税金额（可选）。
    #[serde(default)]
    pub line_debit_amount: Option<Amount>,
}

/// 采购退货单响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PurchaseReturnOrderView {
    /// 实体主键。
    pub id: String,
    /// 采购退货单号。
    pub purchase_return_no: String,
    /// 原采购单。
    pub purchase_order_id: String,
    /// 原采购单号（读取视图补齐，可选）。
    #[serde(default)]
    pub purchase_order_no: Option<String>,
    /// 供应商名称（读取视图补齐，可选）。
    #[serde(default)]
    pub supplier_name: Option<String>,
    /// 客户侧依据。
    pub sales_return_case_id: Option<String>,
    /// 关联销售退货/异常处理单号（读取视图补齐，可选）。
    #[serde(default)]
    pub sales_return_no: Option<String>,
    /// 退货模式。
    pub return_mode: ReturnMode,
    /// 作废原因。
    #[serde(default)]
    pub void_reason: Option<String>,
    /// 出库备注。
    #[serde(default)]
    pub outbound_note: Option<String>,
    /// 结案备注。
    #[serde(default)]
    pub completion_note: Option<String>,
    /// 退货单状态。
    pub status: PurchaseReturnStatus,
    /// 审批提交版本。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字应付冲减含税总额（可选）。
    #[serde(default)]
    pub debit_amount: Option<Amount>,
    /// 实际入账的红字冲减金额。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debit_posted_amount: Option<Amount>,
    /// 红字冲减入账时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debit_posted_at: Option<Instant>,
    /// 金额调整说明（可选）。
    #[serde(default)]
    pub amount_adjustment_reason: Option<String>,
    /// 供应商退货确认凭据（可选）。
    #[serde(default)]
    pub supplier_confirmation: Option<String>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 退货明细行。
    pub lines: Vec<PurchaseReturnLineView>,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
}

/// 采购退货单列表查询参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize, Validate)]
pub struct PurchaseReturnOrderListParams {
    /// 跨页必须使用前一页的当前授权和业务版本。
    #[validate(length(min = 1, max = 256, message = "无法继续查看采购退货单列表，请从第一页刷新后再翻页"))]
    pub scope_version: Option<String>,
    /// 采购退货单号模糊筛选。
    pub purchase_return_no: Option<String>,
    /// 原采购单筛选。
    pub purchase_order_id: Option<PurchaseOrderId>,
    /// 退货单状态筛选。
    pub status: Option<PurchaseReturnStatus>,
    /// 页码（1 起）。
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    /// 单页条数（1–100）。
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
    /// 排序字段（白名单：`created_at`）。
    pub sort_by: Option<String>,
    /// 排序方向（`asc`/`desc`）。
    pub sort_dir: Option<String>,
}

/// 归一化后的采购退货单列表查询参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurchaseReturnOrderListQuery {
    /// 采购退货单号模糊筛选。
    pub purchase_return_no: Option<String>,
    /// 原采购单筛选。
    pub purchase_order_id: Option<PurchaseOrderId>,
    /// 退货单状态筛选。
    pub status: Option<PurchaseReturnStatus>,
    /// 分页与排序参数。
    pub paging: PageParams,
}

impl PurchaseReturnOrderListParams {
    // 处理退货中心时，归一化采购退货单列表查询参数。
    //
    // 返回不依赖仓储类型的规范化查询参数。
    //
    // 排序字段不在白名单或排序方向非法时返回 `ValidationError`。
    pub(crate) fn normalized(&self) -> Result<PurchaseReturnOrderListQuery> {
        let (sort_by, sort_dir) =
            normalize_sort(&self.sort_by, &self.sort_dir, PURCHASE_RETURN_ORDER_SORT_FIELDS)?;
        Ok(PurchaseReturnOrderListQuery {
            purchase_return_no: normalized_text(self.purchase_return_no.as_deref()),
            purchase_order_id: self.purchase_order_id.clone(),
            status: self.status,
            paging: PageParams {
                page: page_or_default(self.page),
                page_size: page_size_or_default(self.page_size),
                sort_by,
                sort_dir,
            },
        })
    }
}

// ---------------------------------------------------------------------------
// 客户退款（customer_refund）

/// 客户退款响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CustomerRefundView {
    /// 实体主键。
    pub id: String,
    /// 退款单号。
    pub refund_no: String,
    /// 退款状态。
    pub status: CustomerRefundStatus,
    /// 销售退货/拒收处理单。
    pub sales_return_case_id: Option<String>,
    /// 关联销售退货/拒收处理单所属销售单（独立退款为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sales_order_id: Option<String>,
    /// 客户。
    pub customer_id: String,
    /// 原回款。
    pub original_receipt_id: Option<String>,
    /// 原应收分录。
    pub original_receivable_entry_id: Option<String>,
    /// 原因代码。
    pub reason_code: Option<String>,
    /// 原因说明。
    pub reason_text: String,
    /// 退款金额。
    pub amount: Amount,
    /// 财务经办人。
    pub handled_by: String,
    /// 财务复核人。
    pub reviewed_by: String,
    /// 实际退款时间（秒级时间戳）。
    pub occurred_at: Instant,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
}

use erp_workflow::service::approval::document_runtime::DocumentApprovalView as ApprovalView;
pub use erp_workflow::service::approval::document_runtime::{
    DocumentApprovalDefinitionView, DocumentApprovalHistoryPageView, DocumentApprovalNodeView,
};

/// 逆向单据审批结构，实例与历史保留本域精简字段合同。
pub type DocumentApprovalView = ApprovalView<DocumentApprovalInstanceView, DocumentApprovalHistoryItemView>;

/// 运行实例只读摘要。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DocumentApprovalInstanceView {
    /// 实例主键。
    pub id: String,
    /// 实例状态。
    pub status: String,
    /// 当前轮次。
    pub current_round_no: u32,
    /// 当前节点键。
    pub current_node: Option<String>,
    /// 当前节点显示名，来自执行快照。
    pub current_node_name: Option<String>,
    /// 当前审批人显示名，来自执行快照。
    pub current_assignee_name: Option<String>,
    /// 当前审批人。
    pub current_assignee: Option<String>,
    /// 最近驳回原因。
    pub latest_rejection: Option<String>,
}

impl DocumentApprovalInstanceView {
    /// 用实例身份和状态初始化审批摘要；实际轮次、节点和人员由调用方按运行事实补齐。
    ///
    /// # 参数
    /// * `id` - 实例主键
    /// * `status` - 实例状态
    ///
    /// # 返回
    /// 返回首轮、可选字段全空的摘要。
    pub fn new(id: String, status: String) -> Self {
        Self {
            id,
            status,
            current_round_no: 1,
            current_node: None,
            current_node_name: None,
            current_assignee_name: None,
            current_assignee: None,
            latest_rejection: None,
        }
    }

    /// 组装审批实例摘要时填入当前轮次。
    ///
    /// # 参数
    /// * `round_no` - 当前轮次
    pub fn with_current_round_no(mut self, round_no: u32) -> Self {
        self.current_round_no = round_no;
        self
    }

    /// 组装审批实例摘要时填入当前节点键。
    ///
    /// # 参数
    /// * `node` - 当前节点键
    pub fn with_current_node(mut self, node: Option<String>) -> Self {
        self.current_node = node;
        self
    }

    /// 组装审批实例摘要时填入当前节点显示名。
    ///
    /// # 参数
    /// * `node_name` - 当前节点显示名
    pub fn with_current_node_name(mut self, node_name: Option<String>) -> Self {
        self.current_node_name = node_name;
        self
    }

    /// 组装审批实例摘要时填入当前审批人显示名。
    ///
    /// # 参数
    /// * `name` - 当前审批人显示名
    pub fn with_current_assignee_name(mut self, name: Option<String>) -> Self {
        self.current_assignee_name = name;
        self
    }

    /// 组装审批实例摘要时填入当前审批人。
    ///
    /// # 参数
    /// * `assignee` - 当前审批人
    pub fn with_current_assignee(mut self, assignee: Option<String>) -> Self {
        self.current_assignee = assignee;
        self
    }

    /// 组装审批实例摘要时填入最近驳回原因。
    ///
    /// # 参数
    /// * `reason` - 最近驳回原因
    pub fn with_latest_rejection(mut self, reason: Option<String>) -> Self {
        self.latest_rejection = reason;
        self
    }
}

/// 有界历史项。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DocumentApprovalHistoryItemView {
    /// 执行主键。
    pub execution_id: String,
    /// 轮次。
    pub round_no: u32,
    /// 节点键。
    pub node_key: String,
    /// 结束结果。
    pub result: String,
}

impl DocumentApprovalHistoryItemView {
    /// 初始化详情首屏的审批执行历史项，只填入调用方已提供的执行事实。
    ///
    /// # 参数
    /// * `execution_id` - 执行主键
    /// * `node_key` - 节点键
    /// * `result` - 结束结果
    ///
    /// # 返回
    /// 返回首轮的历史项。
    pub fn new(execution_id: String, node_key: String, result: String) -> Self {
        Self { execution_id, round_no: 1, node_key, result }
    }

    /// 组装审批执行历史项时填入轮次。
    ///
    /// # 参数
    /// * `round_no` - 轮次
    pub fn with_round_no(mut self, round_no: u32) -> Self {
        self.round_no = round_no;
        self
    }
}

/// 客户退款列表查询参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize, Validate)]
pub struct CustomerRefundListParams {
    /// 退款单号模糊筛选。
    pub refund_no: Option<String>,
    /// 客户筛选。
    pub customer_id: Option<CustomerAccountId>,
    /// 关联销售退货/异常处理单筛选。
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 关联销售单筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 退款状态筛选。
    pub status: Option<CustomerRefundStatus>,
    /// 页码（1 起）。
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    /// 单页条数（1–100）。
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
    /// 排序字段（白名单：`occurred_at`/`amount`/`created_at`）。
    pub sort_by: Option<String>,
    /// 排序方向（`asc`/`desc`）。
    pub sort_dir: Option<String>,
}

/// 归一化后的客户退款列表查询参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CustomerRefundListQuery {
    /// 退款单号模糊筛选。
    pub refund_no: Option<String>,
    /// 客户筛选。
    pub customer_id: Option<CustomerAccountId>,
    /// 关联销售退货/异常处理单筛选。
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 关联销售单筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 退款状态筛选。
    pub status: Option<CustomerRefundStatus>,
    /// 分页与排序参数。
    pub paging: PageParams,
}

impl CustomerRefundListParams {
    // 处理退货中心时，归一化客户退款列表查询参数。
    //
    // 返回不依赖仓储类型的规范化查询参数。
    //
    // 排序字段不在白名单或排序方向非法时返回 `ValidationError`。
    pub(crate) fn normalized(&self) -> Result<CustomerRefundListQuery> {
        let (sort_by, sort_dir) = normalize_sort(&self.sort_by, &self.sort_dir, CUSTOMER_REFUND_SORT_FIELDS)?;
        Ok(CustomerRefundListQuery {
            refund_no: normalized_text(self.refund_no.as_deref()),
            customer_id: self.customer_id.clone(),
            sales_return_case_id: self.sales_return_case_id.clone(),
            sales_order_id: self.sales_order_id.clone(),
            status: self.status,
            paging: PageParams {
                page: page_or_default(self.page),
                page_size: page_size_or_default(self.page_size),
                sort_by,
                sort_dir,
            },
        })
    }
}

// ---------------------------------------------------------------------------
// 供应商退款（supplier_refund）

/// 供应商退款响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SupplierRefundView {
    /// 实体主键。
    pub id: String,
    /// 退款单号。
    pub refund_no: String,
    pub settlement_method: erp_returns::entity::returns::SupplierSettlementMethod,
    pub source_purchase_order_id: Option<String>,
    #[serde(default)]
    pub settlement_confirmation: Option<String>,
    /// 退款状态。
    pub status: SupplierRefundStatus,
    /// 采购退货/错付款依据。
    pub purchase_return_order_id: Option<String>,
    /// 供应商。
    pub supplier_id: String,
    /// 原付款。
    pub original_payment_id: Option<String>,
    /// 原应付分录。
    pub original_payable_entry_id: Option<String>,
    /// 原因代码。
    pub reason_code: Option<String>,
    /// 原因说明。
    pub reason_text: String,
    /// 退款金额。
    pub amount: Amount,
    /// 财务经办人。
    pub handled_by: String,
    /// 财务复核人。
    pub reviewed_by: String,
    /// 实际退款时间（秒级时间戳）。
    pub occurred_at: Instant,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
}

// ---------------------------------------------------------------------------
// 回款冲正（receipt_reversal）与付款冲正（payment_reversal）

/// 回款冲正响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReceiptReversalView {
    /// 实体主键。
    pub id: String,
    /// 冲正单号。
    pub reversal_no: String,
    /// 冲正状态。
    pub status: ReceiptReversalStatus,
    /// 被冲正的原客户回款。
    pub original_customer_receipt_id: String,
    /// 原因代码。
    pub reason_code: Option<String>,
    /// 原因说明。
    pub reason_text: String,
    /// 冲正金额。
    pub amount: Amount,
    /// 财务经办人。
    pub handled_by: String,
    /// 财务复核人。
    pub reviewed_by: String,
    /// 冲正实际发生时间（秒级时间戳）。
    pub occurred_at: Instant,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
}

/// 付款冲正响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PaymentReversalView {
    /// 实体主键。
    pub id: String,
    /// 冲正单号。
    pub reversal_no: String,
    /// 冲正状态。
    pub status: PaymentReversalStatus,
    /// 被冲正的原供应商付款。
    pub original_supplier_payment_id: String,
    /// 原因代码。
    pub reason_code: Option<String>,
    /// 原因说明。
    pub reason_text: String,
    /// 冲正金额。
    pub amount: Amount,
    /// 财务经办人。
    pub handled_by: String,
    /// 财务复核人。
    pub reviewed_by: String,
    /// 冲正实际发生时间（秒级时间戳）。
    pub occurred_at: Instant,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 统一只读审批结构。客户端不得据此选择定义或审批人。
    pub approval: DocumentApprovalView,
}

#[cfg(test)]
mod tests {
    use erp_returns::entity::returns::{CustomerRefundStatus, PurchaseReturnStatus};

    use super::{CustomerRefundListParams, PurchaseReturnOrderListParams, SortDir, normalize_sort};

    #[test]
    fn sort_whitelist_rejects_unknown_fields_and_directions() {
        assert!(normalize_sort(&Some("name".to_string()), &None, &["created_at"]).is_err());
        assert!(normalize_sort(&None, &Some("up".to_string()), &["created_at"]).is_err());

        let (field, direction) = normalize_sort(&None, &None, &["created_at"]).unwrap();
        assert_eq!(field, "created_at");
        assert_eq!(direction, SortDir::Desc);
    }

    #[test]
    fn return_and_refund_list_params_normalize() {
        let purchase = PurchaseReturnOrderListParams {
            purchase_return_no: Some("PR-1".to_string()),
            status: Some(PurchaseReturnStatus::Draft),
            ..Default::default()
        };
        assert_eq!(purchase.normalized().unwrap().status, Some(PurchaseReturnStatus::Draft));

        let refund = CustomerRefundListParams {
            status: Some(CustomerRefundStatus::Posted),
            page_size: Some(25),
            ..Default::default()
        };
        assert_eq!(refund.normalized().unwrap().paging.page_size, 25);
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn history_page_default_is_closed_cursor() {
        let page = DocumentApprovalHistoryPageView::default();
        assert!(page.next_cursor.is_none());
        assert!(!page.has_more);
    }

    #[test]
    fn definition_view_builder_keeps_identity_and_version() {
        let view =
            DocumentApprovalDefinitionView::new("def-1".to_string(), "退货审批".to_string()).with_version(2);
        assert_eq!(view.id, "def-1");
        assert_eq!(view.name, "退货审批");
        assert_eq!(view.version, 2);
        assert!(view.nodes.is_empty());
    }

    #[test]
    fn instance_and_history_builders_preserve_mandatory_fields() {
        let instance = DocumentApprovalInstanceView::new("inst-1".to_string(), "RUNNING".to_string());
        assert_eq!(instance.id, "inst-1");
        assert_eq!(instance.status, "RUNNING");

        let item = DocumentApprovalHistoryItemView::new(
            "exec-1".to_string(),
            "node-1".to_string(),
            "APPROVED".to_string(),
        )
        .with_round_no(2);
        assert_eq!(item.execution_id, "exec-1");
        assert_eq!(item.round_no, 2);
    }

    #[test]
    fn returns_keep_reduced_instance_and_history_fields() {
        use serde_json::{json, to_value};

        let instance = DocumentApprovalInstanceView::new("inst-1".into(), "RUNNING".into())
            .with_current_round_no(2)
            .with_current_node(Some("node-1".into()))
            .with_current_node_name(Some("财务审核".into()))
            .with_current_assignee(Some("user-1".into()))
            .with_current_assignee_name(Some("王慧敏".into()))
            .with_latest_rejection(Some("补充资料".into()));
        let item = DocumentApprovalHistoryItemView::new("exec-0".into(), "node-0".into(), "REJECTED".into())
            .with_round_no(1);
        let returns = DocumentApprovalView {
            requirement: "PROCESS_REQUIRED".into(),
            definition: Some(
                DocumentApprovalDefinitionView::new("def-1".into(), "单据审批".into())
                    .with_version(3)
                    .with_nodes(vec![DocumentApprovalNodeView {
                        key: "node-1".into(),
                        name: "财务审核".into(),
                        assignee_source: Some("finance".into()),
                        assignee_name: Some("王慧敏".into()),
                    }]),
            ),
            instance: Some(instance),
            recent_history: vec![item],
            history_page: DocumentApprovalHistoryPageView {
                next_cursor: Some("cursor-2".into()),
                has_more: true,
            },
            allowed_actions: vec!["cancel".into()],
        };
        assert_eq!(
            to_value(returns).unwrap(),
            json!({
                "requirement": "PROCESS_REQUIRED",
                "definition": {
                    "id": "def-1", "name": "单据审批", "version": 3,
                    "nodes": [{
                        "key": "node-1", "name": "财务审核",
                        "assignee_source": "finance", "assignee_name": "王慧敏"
                    }]
                },
                "instance": {
                    "id": "inst-1", "status": "RUNNING", "current_round_no": 2,
                    "current_node": "node-1", "current_node_name": "财务审核",
                    "current_assignee_name": "王慧敏", "current_assignee": "user-1",
                    "latest_rejection": "补充资料"
                },
                "recent_history": [{
                    "execution_id": "exec-0", "round_no": 1, "node_key": "node-0", "result": "REJECTED"
                }],
                "history_page": { "next_cursor": "cursor-2", "has_more": true },
                "allowed_actions": ["cancel"]
            })
        );
    }

    #[test]
    fn unbound_returns_approval_keeps_empty_fields() {
        use serde_json::{json, to_value};

        let view = DocumentApprovalView {
            requirement: "NO_APPROVAL".into(),
            definition: None,
            instance: None,
            recent_history: Vec::new(),
            history_page: DocumentApprovalHistoryPageView::default(),
            allowed_actions: Vec::new(),
        };
        assert_eq!(
            to_value(view).unwrap(),
            json!({
                "requirement": "NO_APPROVAL", "definition": null, "instance": null,
                "recent_history": [], "history_page": { "next_cursor": null, "has_more": false },
                "allowed_actions": []
            })
        );
    }
}

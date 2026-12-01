//! 退货、退款与冲正的创建及审批命令请求；字段与原 HTTP 合同一致。
use application_core::non_blank;
use erp_core::common::time::Instant;
use erp_core::ids::{
    CustomerAcceptanceId, CustomerAccountId, CustomerReceiptId, FileAssetId, PayableEntryId, PurchaseOrderId,
    PurchaseOrderRevisionLineId, PurchaseReturnOrderId, ReceivableEntryId, SalesOrderId, SalesOrderLineId,
    SalesReturnCaseId, SalesReturnLineId, SupplierAccountId, SupplierPaymentId, WarehouseId,
};
use erp_core::money::{Amount, Quantity};
use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::entity::returns::{CaseType, QualityResult, ResolutionMode, ReturnMode, ReturnRoute};
// ---------------------------------------------------------------------------

/// 销售退货/履约异常处理单创建请求（处理单 + 全部明细行原子可见）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateSalesReturnCaseRequest {
    /// 退货/异常处理号（可选；留空时由服务端自动生成）。
    #[serde(default)]
    pub return_no: Option<String>,
    /// 原销售单。
    pub sales_order_id: SalesOrderId,
    /// 验收依据（可选）。
    #[serde(default)]
    pub acceptance_id: Option<CustomerAcceptanceId>,
    /// 异常/处理类型（短少、拒收、退货、服务不通过）。
    pub case_type: CaseType,
    /// 处置方式（补发/重做 或 退货/减量）。
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    /// 原因说明。
    #[validate(custom(function = "non_blank", message = "原因不能为空"))]
    pub reason: String,
    /// 发现时间（秒级时间戳）。
    pub discovered_at: Instant,
    /// 退货路线（退公司仓、直退供应商、不发生实物退回）。
    pub return_route: ReturnRoute,
    /// 异常凭证附件（物流截图、破损照、沟通记录等，可选，最多 10 份）。
    #[serde(default)]
    pub evidence_attachment_ids: Vec<FileAssetId>,
    /// 异常/退货明细行（1–200 行）。
    #[validate(length(min = 1, max = 200, message = "明细行数必须在1-200之间"))]
    pub lines: Vec<CreateSalesReturnLineRequest>,
    /// 是否创建后立即提交审批（默认 false：保存草稿）。
    #[serde(default)]
    pub submit_for_approval: bool,
    /// 拟红字冲减/退款含税总额（退货/减量模式可选微调，省略则按原单价合计带出）。
    #[serde(default)]
    pub credit_amount: Option<Amount>,
    /// 金额调整说明（微调金额与参考合计不一致时必填）。
    #[serde(default)]
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub amount_adjustment_reason: Option<String>,
    /// 可选幂等提交标识（1–128 字符，省略时保持原无幂等键行为）。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 同一张销售单按原采购来源创建并可同时送审的请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct BatchCreateSalesReturnCasesRequest {
    pub sales_order_id: SalesOrderId,
    pub acceptance_id: Option<CustomerAcceptanceId>,
    pub case_type: CaseType,
    #[serde(default)]
    pub resolution_mode: ResolutionMode,
    #[validate(custom(function = "non_blank", message = "原因不能为空"))]
    pub reason: String,
    pub discovered_at: Instant,
    pub return_route: ReturnRoute,
    #[serde(default)]
    pub evidence_attachment_ids: Vec<FileAssetId>,
    #[serde(default)]
    pub submit_for_approval: bool,
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: String,
    /// 每个采购来源只能声明一次，服务端逐行复核来源。
    #[validate(length(min = 1, max = 50, message = "拆单组数必须在 1-50 之间"), nested)]
    pub groups: Vec<CreateSalesReturnGroupRequest>,
}

/// 一张拟生成售后单的明细和独立红字金额。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CreateSalesReturnGroupRequest {
    pub source_purchase_order_id: Option<PurchaseOrderId>,
    pub return_no: Option<String>,
    #[validate(length(min = 1, max = 200, message = "明细行数必须在 1-200 之间"))]
    pub lines: Vec<CreateSalesReturnLineRequest>,
    pub credit_amount: Option<Amount>,
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub amount_adjustment_reason: Option<String>,
}

/// 销售退货/异常明细创建请求行。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateSalesReturnLineRequest {
    /// 原销售明细。
    pub sales_order_line_id: SalesOrderLineId,
    /// 来源履约事实类型（`DELIVERY` / `ELECTRONIC_DELIVERY` / `SERVICE_FULFILLMENT`；可选）。
    #[serde(default)]
    pub source_fulfillment_fact_type: Option<String>,
    /// 来源履约事实行主键（可选）。
    #[serde(default)]
    pub source_fulfillment_line_id: Option<String>,
    /// 来源发货单主键（可选）。
    #[serde(default)]
    pub source_delivery_id: Option<String>,
    /// 申请退回或补发数量。
    pub requested_quantity: Quantity,
    /// 本行拟红字冲减/退款含税金额（可选）。
    #[serde(default)]
    pub line_credit_amount: Option<Amount>,
}

/// 提交销售退货处理单审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitSalesReturnCaseRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回销售退货处理单审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelSalesReturnCaseApprovalRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 采购按本人待办核实售后单所列商品已全部由供应商接收。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmSalesDirectReturnRequest {
    pub expected_task_version: String,
    pub receipt_reference: String,
    pub idempotency_key: String,
    /// 可选：微调后的供应商红字冲减含税总额（默认按原采购含税成本计算）。
    #[serde(default)]
    pub debit_amount: Option<Amount>,
    /// 可选：金额调整说明（微调时必填）。
    #[serde(default)]
    pub amount_adjustment_reason: Option<String>,
}

/// 执行履约异常补发/重做的单行输入。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReshipSalesReturnLineInput {
    /// 异常明细行主键。
    pub sales_return_line_id: SalesReturnLineId,
    /// 本次补发/重做数量（正数，累计不超过申请数量）。
    pub quantity: Quantity,
}

/// 对履约异常处理单执行一次补发/重做的命令请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ReshipSalesReturnCaseRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 仓发补发时的出库仓库（代发/电子/服务补发留空）。
    #[serde(default)]
    pub warehouse_id: Option<WarehouseId>,
    /// 物理补发物流公司（可选）。
    #[serde(default)]
    pub carrier: Option<String>,
    /// 物理补发物流单号（物理补发时建议填写）。
    #[serde(default)]
    pub tracking_no: Option<String>,
    /// 补发/重做说明（可选）。
    #[serde(default)]
    pub note: Option<String>,
    /// 电子交付或服务重做凭证（可选）。
    #[serde(default)]
    pub evidence_attachment_id: Option<FileAssetId>,
    /// 本次补发/重做明细（1–200 行）。
    #[validate(length(min = 1, max = 200, message = "补发明细必须在1-200之间"))]
    pub lines: Vec<ReshipSalesReturnLineInput>,
    /// 幂等提交标识。
    #[validate(custom(function = "non_blank", message = "提交标识不能为空"))]
    pub idempotency_key: String,
}

/// 仓储退货入仓验收的单行输入。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseInspectSalesReturnLineInput {
    /// 异常/退货明细行主键。
    pub sales_return_line_id: SalesReturnLineId,
    /// 实际收到退回数量（0..=申请数量）。
    pub received_quantity: Quantity,
    /// 质检结果（合格 / 不合格）。
    pub quality_result: QualityResult,
    /// 可重新入库数量（仅合格时 > 0 且 <= 实退数量）。
    pub restockable_quantity: Quantity,
}

/// 仓储对「退公司仓」销售退货单执行验收并入库的命令请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct WarehouseInspectSalesReturnRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 退入公司仓库。
    pub warehouse_id: WarehouseId,
    /// 逐行验收结果（1–200 行）。
    #[validate(length(min = 1, max = 200, message = "验收明细必须在1-200之间"))]
    pub lines: Vec<WarehouseInspectSalesReturnLineInput>,
    /// 仓储验收说明（可选）。
    #[serde(default)]
    pub note: Option<String>,
    /// 是否仍有后续退回包裹待签收（为 true 且尚未全量收齐时保持待仓储验收，不关闭验收待办）。
    #[serde(default)]
    pub expect_more_parcels: bool,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 采购确认已验收的实物留在公司仓自售。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct KeepSalesReturnInWarehouseRequest {
    /// 留仓处置备注。
    #[serde(default)]
    #[validate(length(max = 512, message = "留仓备注不能超过512个字符"))]
    pub note: Option<String>,
}

/// 采购确认无实物退回销售售后单免除向供应商追偿。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct WaiveSupplierRecoveryRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 免追偿说明（可选）。
    #[serde(default)]
    #[validate(length(max = 512, message = "免追偿说明不能超过512个字符"))]
    pub note: Option<String>,
    /// 幂等提交标识。
    #[validate(custom(function = "non_blank", message = "提交标识不能为空"))]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: String,
}

/// 执行态采购异常退回销售售后单的命令请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct ProcurementReturnSalesReturnCaseRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 采购退回原因（必填）。
    #[validate(custom(function = "non_blank", message = "采购退回原因不能为空"))]
    #[validate(length(min = 1, max = 512, message = "采购退回原因不能超过512个字符"))]
    pub reason: String,
    /// 幂等提交标识。
    #[validate(custom(function = "non_blank", message = "提交标识不能为空"))]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: String,
}

/// 仓库少收后确认本次应冲减的客户应收。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct ConfirmSalesReturnCreditRequest {
    /// 重试同一命令时沿用原操作号。
    #[validate(custom(function = "non_blank", message = "提交标识不能为空"))]
    pub idempotency_key: String,
    /// 省略时按实收数量和审批时冻结的参考单价计算，最高取已审批金额。
    #[serde(default)]
    pub credit_amount: Option<Amount>,
    /// 手工金额偏离默认核定额时必填。
    #[serde(default)]
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub adjustment_reason: Option<String>,
}

/// 销售确认退货/异常处理完成的请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CompleteSalesReturnCaseRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 结案备注（可选）。
    #[serde(default)]
    pub note: Option<String>,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 作废尚未执行的退货/异常处理单请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct VoidSalesReturnCaseRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "处理单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 作废原因。
    #[validate(custom(function = "non_blank", message = "作废原因不能为空"))]
    pub reason: String,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 仓储执行公司仓采购退货出库的请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct OutboundPurchaseReturnOrderRequest {
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "采购退货单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 出库备注（可选）。
    #[serde(default)]
    pub note: Option<String>,
    /// 供应商退货确认凭据（可选；若审批后付款导致本次出库形成超付且原单未填写，可于出库时补充）。
    #[serde(default)]
    #[validate(length(max = 500, message = "供应商确认凭据不能超过500个字符"))]
    pub supplier_confirmation: Option<String>,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 确认公司仓采购退货单完成的请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CompletePurchaseReturnOrderRequest {
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "采购退货单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 结案备注（可选）。
    #[serde(default)]
    pub note: Option<String>,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 作废尚未出库的采购退货单请求。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct VoidPurchaseReturnOrderRequest {
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "采购退货单版本无效，请刷新后重试"))]
    pub expected_version: u64,
    /// 作废原因。
    #[validate(custom(function = "non_blank", message = "作废原因不能为空"))]
    pub reason: String,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

// ---------------------------------------------------------------------------

/// 采购退货单创建请求（W09 退货入口：退货单 + 明细行原子可见）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreatePurchaseReturnOrderRequest {
    /// 采购退货单号（可选；留空时由服务端自动生成）。
    #[serde(default)]
    pub purchase_return_no: Option<String>,
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 客户侧依据（销售退货/拒收处理单主键，可空）。
    #[serde(default)]
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 客户侧依据（销售退货/拒收处理单号，可空；与 `sales_return_case_id` 二选一或同时传入且需一致）。
    #[serde(default)]
    pub sales_return_no: Option<String>,
    /// 退货模式。
    pub return_mode: ReturnMode,
    /// 退货明细行（1–200 行）。
    #[validate(length(min = 1, max = 200, message = "明细行数必须在1-200之间"))]
    pub lines: Vec<CreatePurchaseReturnLineRequest>,
    /// 是否创建后立即提交审批（默认 false：保存草稿）。
    #[serde(default)]
    pub submit_for_approval: bool,
    /// 拟红字应付冲减含税总额（可选，省略按原采购单价合计带出）。
    #[serde(default)]
    pub debit_amount: Option<Amount>,
    /// 金额调整说明（微调金额与参考合计不一致时必填）。
    #[serde(default)]
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub amount_adjustment_reason: Option<String>,
    /// 供应商退货确认凭据（可选）。
    #[serde(default)]
    #[validate(length(max = 500, message = "供应商确认凭据不能超过500个字符"))]
    pub supplier_confirmation: Option<String>,
    /// 可选幂等提交标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 采购退货明细创建请求行。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreatePurchaseReturnLineRequest {
    /// 原采购明细。
    pub purchase_order_revision_line_id: PurchaseOrderRevisionLineId,
    /// 退货数量。
    pub return_quantity: Quantity,
    /// 公司仓退货时必填的仓库。
    pub warehouse_id: Option<WarehouseId>,
    /// 本行拟红字应付冲减含税金额（可选）。
    #[serde(default)]
    pub line_debit_amount: Option<Amount>,
}

/// 提交采购退货单审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitPurchaseReturnOrderRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回采购退货单审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelPurchaseReturnOrderApprovalRequest {
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

// ---------------------------------------------------------------------------

/// 按原资金事实一次创建并提交退款/冲正审批的命令。
///
/// 服务端从原事实解析客户、供应商与默认金额，并在一个事务内完成单据创建、
/// 审批绑定、状态迁移、不可变快照、运行事实、入口任务和审计。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CommitReturnFactRequest {
    /// 原回款或原付款主键。
    #[validate(custom(function = "non_blank", message = "原资金事实不能为空"))]
    pub source_fact_id: String,
    /// 本次金额；为空时使用原资金事实全额。
    pub amount: Option<Amount>,
    /// 原因说明。
    #[validate(custom(function = "non_blank", message = "原因说明不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 客户退款一次提交命令。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CommitCustomerRefundRequest {
    /// 原回款主键。
    #[validate(custom(function = "non_blank", message = "原资金事实不能为空"))]
    pub source_fact_id: String,
    /// 本次金额。退货红字场景省略时取应收超收额与原回款在目标子账可退余额中的较小值，其他场景沿用原回款全额。
    pub amount: Option<Amount>,
    /// 原因说明。
    #[validate(custom(function = "non_blank", message = "原因说明不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
    /// 关联的销售退货/履约异常处理单（可选）。
    #[serde(default)]
    pub sales_return_case_id: Option<SalesReturnCaseId>,
}

/// 供应商退款一次提交命令。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CommitSupplierRefundRequest {
    #[validate(custom(function = "non_blank", message = "原付款不能为空"))]
    pub source_fact_id: String,
    pub amount: Option<Amount>,
    #[validate(custom(function = "non_blank", message = "原因说明不能为空"))]
    pub reason: String,
    #[validate(length(min = 1, max = 128))]
    pub idempotency_key: String,
    #[serde(default)]
    pub settlement_method: crate::entity::returns::SupplierSettlementMethod,
    /// 可指定已审批并过账的采购退货单，作为本次退款或留抵依据。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_return_order_id: Option<PurchaseReturnOrderId>,
    pub source_purchase_order_id: Option<String>,
    #[serde(default)]
    pub settlement_decision_key: Option<String>,
}

/// 回款冲正一次提交命令。
pub type CommitReceiptReversalRequest = CommitReturnFactRequest;

/// 付款冲正一次提交命令。
pub type CommitPaymentReversalRequest = CommitReturnFactRequest;

/// 客户退款创建请求（W11 纠错入口：草稿，财务经办/复核分离）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateCustomerRefundRequest {
    /// 退款单号（唯一，幂等键）。
    #[validate(custom(function = "non_blank", message = "退款单号不能为空"))]
    pub refund_no: String,
    /// 销售退货/拒收处理单（可空）。
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 客户。
    pub customer_id: CustomerAccountId,
    /// 原回款（与 `original_receivable_entry_id` 必须且只能选一）。
    pub original_receipt_id: Option<CustomerReceiptId>,
    /// 原应收分录（与 `original_receipt_id` 必须且只能选一）。
    pub original_receivable_entry_id: Option<ReceivableEntryId>,
    /// 原因代码（可空）。
    pub reason_code: Option<String>,
    /// 原因说明（必填）。
    #[validate(custom(function = "non_blank", message = "退款原因不能为空"))]
    pub reason_text: String,
    /// 退款金额（正数）。
    pub amount: Amount,
    /// 财务经办人。
    #[validate(custom(function = "non_blank", message = "经办人不能为空"))]
    pub handled_by: String,
    /// 财务复核人（不得与经办人相同）。
    #[validate(custom(function = "non_blank", message = "复核人不能为空"))]
    pub reviewed_by: String,
    /// 实际退款时间（秒级时间戳）。
    pub occurred_at: Instant,
}

/// 客户退款过账请求（仅由最终通过动作内部消费；HTTP 旁路已关闭）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate, Default)]
pub struct PostCustomerRefundRequest {}

/// 客户退款提交审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitCustomerRefundRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回客户退款审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelCustomerRefundApprovalRequest {
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

// ---------------------------------------------------------------------------

/// 供应商退款创建请求（W12 纠错入口：草稿，财务经办/复核分离）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateSupplierRefundRequest {
    /// 退款单号（唯一，幂等键）。
    #[validate(custom(function = "non_blank", message = "退款单号不能为空"))]
    pub refund_no: String,
    /// 采购退货/错付款依据（可空）。
    pub purchase_return_order_id: Option<PurchaseReturnOrderId>,
    /// 供应商。
    pub supplier_id: SupplierAccountId,
    /// 原付款（与 `original_payable_entry_id` 必须且只能选一）。
    pub original_payment_id: Option<SupplierPaymentId>,
    /// 原应付分录（与 `original_payment_id` 必须且只能选一）。
    pub original_payable_entry_id: Option<PayableEntryId>,
    /// 原因代码（可空）。
    pub reason_code: Option<String>,
    /// 原因说明（必填）。
    #[validate(custom(function = "non_blank", message = "退款原因不能为空"))]
    pub reason_text: String,
    /// 退款金额（正数）。
    pub amount: Amount,
    /// 财务经办人。
    #[validate(custom(function = "non_blank", message = "经办人不能为空"))]
    pub handled_by: String,
    /// 财务复核人（不得与经办人相同）。
    #[validate(custom(function = "non_blank", message = "复核人不能为空"))]
    pub reviewed_by: String,
    /// 实际退款时间（秒级时间戳）。
    pub occurred_at: Instant,
}

/// 供应商退款过账请求（仅由最终通过动作内部消费；HTTP 旁路已关闭）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate, Default)]
pub struct PostSupplierRefundRequest {}

/// 供应商退款提交审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitSupplierRefundRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回供应商退款审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelSupplierRefundApprovalRequest {
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

// ---------------------------------------------------------------------------

/// 回款冲正创建请求（W11 纠错入口：草稿，财务经办/复核分离）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateReceiptReversalRequest {
    /// 冲正单号（唯一，幂等键）。
    #[validate(custom(function = "non_blank", message = "冲正单号不能为空"))]
    pub reversal_no: String,
    /// 被冲正的原客户回款。
    pub original_customer_receipt_id: CustomerReceiptId,
    /// 原因代码（可空）。
    pub reason_code: Option<String>,
    /// 原因说明（必填）。
    #[validate(custom(function = "non_blank", message = "冲正原因不能为空"))]
    pub reason_text: String,
    /// 冲正金额（正数）。
    pub amount: Amount,
    /// 财务经办人。
    #[validate(custom(function = "non_blank", message = "经办人不能为空"))]
    pub handled_by: String,
    /// 财务复核人（不得与经办人相同）。
    #[validate(custom(function = "non_blank", message = "复核人不能为空"))]
    pub reviewed_by: String,
    /// 冲正实际发生时间（秒级时间戳）。
    pub occurred_at: Instant,
}

/// 回款冲正过账请求（仅由最终通过动作内部消费；HTTP 旁路已关闭）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate, Default)]
pub struct PostReceiptReversalRequest {}

/// 回款冲正提交审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitReceiptReversalRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回回款冲正审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelReceiptReversalApprovalRequest {
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 付款冲正创建请求（W12 纠错入口：草稿，财务经办/复核分离）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreatePaymentReversalRequest {
    /// 冲正单号（唯一，幂等键）。
    #[validate(custom(function = "non_blank", message = "冲正单号不能为空"))]
    pub reversal_no: String,
    /// 被冲正的原供应商付款。
    pub original_supplier_payment_id: SupplierPaymentId,
    /// 原因代码（可空）。
    pub reason_code: Option<String>,
    /// 原因说明（必填）。
    #[validate(custom(function = "non_blank", message = "冲正原因不能为空"))]
    pub reason_text: String,
    /// 冲正金额（正数）。
    pub amount: Amount,
    /// 财务经办人。
    #[validate(custom(function = "non_blank", message = "经办人不能为空"))]
    pub handled_by: String,
    /// 财务复核人（不得与经办人相同）。
    #[validate(custom(function = "non_blank", message = "复核人不能为空"))]
    pub reviewed_by: String,
    /// 冲正实际发生时间（秒级时间戳）。
    pub occurred_at: Instant,
}

/// 付款冲正过账请求（仅由最终通过动作内部消费；HTTP 旁路已关闭）。
#[derive(Debug, Clone, Serialize, Deserialize, Validate, Default)]
pub struct PostPaymentReversalRequest {}

/// 付款冲正提交审批请求。客户端不得选择定义或审批人。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct SubmitPaymentReversalRequest {
    /// 驳回后重新提交的说明。
    #[serde(default)]
    #[validate(length(max = 1000, message = "重新提交说明不能超过1000个字符"))]
    pub resubmission_reason: Option<String>,
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

/// 撤回付款冲正审批请求。原因必填。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct CancelPaymentReversalApprovalRequest {
    /// 期望的单据乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 非空撤回原因。
    #[validate(length(min = 1, max = 512, message = "撤回原因不能为空"))]
    pub reason: String,
    /// 业务请求幂等键。
    #[validate(length(min = 1, max = 128, message = "本次操作缺少提交标识，请刷新页面后重新操作"))]
    pub idempotency_key: String,
}

#[cfg(test)]
mod tests {
    use validator::Validate;

    use super::*;

    #[test]
    fn waive_supplier_recovery_request_validates_fields_and_denies_unknown_fields() {
        let valid = WaiveSupplierRecoveryRequest {
            expected_version: 1,
            note: Some("供应商免追偿".into()),
            idempotency_key: "key-1".into(),
        };
        assert!(valid.validate().is_ok());

        let no_note = WaiveSupplierRecoveryRequest { note: None, ..valid.clone() };
        assert!(no_note.validate().is_ok());

        let bad_version = WaiveSupplierRecoveryRequest { expected_version: 0, ..valid.clone() };
        assert!(bad_version.validate().is_err());

        let long_note = WaiveSupplierRecoveryRequest { note: Some("a".repeat(513)), ..valid.clone() };
        assert!(long_note.validate().is_err());

        let blank_key = WaiveSupplierRecoveryRequest { idempotency_key: "   ".into(), ..valid.clone() };
        assert!(blank_key.validate().is_err());

        let long_key = WaiveSupplierRecoveryRequest { idempotency_key: "k".repeat(129), ..valid };
        assert!(long_key.validate().is_err());

        let unknown = serde_json::from_str::<WaiveSupplierRecoveryRequest>(
            r#"{"expected_version":1,"idempotency_key":"k1","extra":true}"#,
        );
        assert!(unknown.is_err());
    }

    #[test]
    fn procurement_return_sales_return_case_request_validates_fields_and_denies_unknown_fields() {
        let valid = ProcurementReturnSalesReturnCaseRequest {
            expected_version: 2,
            reason: "供应商无法承接直退".into(),
            idempotency_key: "key-2".into(),
        };
        assert!(valid.validate().is_ok());

        let bad_version =
            ProcurementReturnSalesReturnCaseRequest { expected_version: 0, ..valid.clone() };
        assert!(bad_version.validate().is_err());

        let blank_reason =
            ProcurementReturnSalesReturnCaseRequest { reason: "  ".into(), ..valid.clone() };
        assert!(blank_reason.validate().is_err());

        let long_reason =
            ProcurementReturnSalesReturnCaseRequest { reason: "r".repeat(513), ..valid.clone() };
        assert!(long_reason.validate().is_err());

        let blank_key =
            ProcurementReturnSalesReturnCaseRequest { idempotency_key: "\t".into(), ..valid.clone() };
        assert!(blank_key.validate().is_err());

        let long_key =
            ProcurementReturnSalesReturnCaseRequest { idempotency_key: "k".repeat(129), ..valid };
        assert!(long_key.validate().is_err());

        let unknown = serde_json::from_str::<ProcurementReturnSalesReturnCaseRequest>(
            r#"{"expected_version":1,"reason":"原因","idempotency_key":"k1","extra":1}"#,
        );
        assert!(unknown.is_err());
    }
}

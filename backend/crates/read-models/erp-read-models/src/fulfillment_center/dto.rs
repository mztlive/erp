//! 客户验收跨域工作台与登记响应，字段保持原 HTTP 合同。
use erp_core::money::Quantity;
use erp_fulfillment::dto::CustomerAcceptanceView;
use erp_fulfillment::entity::fulfillment::{DeliveryTrackingEntry, DeliveryType, FulfillmentFactType};
use serde::Serialize;

/// 客户验收原子登记结果。
#[derive(Debug, Clone, Serialize)]
pub struct CommitCustomerAcceptanceView {
    /// 已过账客户验收单。
    pub acceptance: CustomerAcceptanceView,
    /// 过账后重新计算的可验收事实，供前端直接刷新结果区。
    pub remaining_eligibility: AcceptanceEligibilityView,
}

/// 可验收履约事实视图（W06：服务端扣除冲正后的净数量与守恒分配）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EligibleFulfillmentFactView {
    /// 履约事实行主键。
    pub fulfillment_line_id: String,
    /// 履约事实类型。
    pub fulfillment_fact_type: FulfillmentFactType,
    /// 发货类型（仅发货事实；仓发/直发展示区分用，其他事实为空）。
    pub delivery_type: Option<DeliveryType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_purchase_order_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_purchase_order_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_supplier_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_procurement_owner_user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_procurement_owner_name: Option<String>,
    /// 批次采购来源无法确认时返回原因，供售后选择时拦截，验收资格保持独立。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_purchase_resolution_error: Option<String>,
    /// 履约单号（发货单号/履约记录号）。
    pub fulfillment_no: String,
    /// 销售稳定明细。
    pub sales_order_line_id: String,
    /// 行号。
    pub line_no: u32,
    /// 品名快照。
    pub item_snapshot: String,
    /// 单位快照。
    pub unit_code: Option<String>,
    /// 履约发生时间（秒级时间戳）。
    pub occurred_at: i64,
    /// 净成功履约数量（冲正后）。
    pub net_successful_quantity: Quantity,
    /// 已净验收分配数量（APPLY − REVERSE）。
    pub net_accepted_allocated_quantity: Quantity,
    /// 本批次已由非作废异常/退货处理单释放的数量。
    pub exception_released_quantity: Quantity,
    /// 本次最多可验收数量（守恒）。
    pub eligible_quantity: Quantity,
    /// 已验收且尚未由售后处理单占用的数量。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returnable_quantity: Option<Quantity>,
    /// 仅属于本销售明细的物流条目，逐条保留承运方。
    pub tracking_entries: Vec<DeliveryTrackingEntry>,
    /// 发货详情入口；其他履约事实为空。
    pub delivery_id: Option<String>,
    /// 是否为售后补发/重做批次。
    pub is_reship: bool,
    /// 若为补发/重做批次，指向来源销售异常/退货处理单 ID。
    pub reship_return_case_id: Option<String>,
}

/// 验收销售明细分组视图（W06 销售行 + 可验收事实）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AcceptanceSalesLineGroupView {
    /// 销售稳定明细。
    pub sales_order_line_id: String,
    /// 行号。
    pub line_no: u32,
    /// 品名快照。
    pub item_snapshot: String,
    /// 单位快照。
    pub unit_code: Option<String>,
    /// 应履约数量。
    pub required_quantity: Quantity,
    /// 净已验收数量。
    pub net_accepted_quantity: Quantity,
    /// 可验收履约事实。
    pub fulfillment_facts: Vec<EligibleFulfillmentFactView>,
}

/// 客户验收工作台视图（W06：销售明细 + 可验收事实 + 验收历史）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AcceptanceEligibilityView {
    /// 销售单。
    pub sales_order_id: String,
    /// 销售行分组。
    pub sales_lines: Vec<AcceptanceSalesLineGroupView>,
    /// 验收历史（已过账与已冲正，按验收时间倒序）。
    pub history: Vec<CustomerAcceptanceView>,
}

//! 销售退货单域查询 DTO。
use application_core::{SortDir, normalize_sort, normalized_text, page_or_default, page_size_or_default};
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAccountId, SalesOrderId};
use erp_core::money::{Amount, Quantity, UnitPrice};
use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::Result;
use crate::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseStatus};
const SALES_RETURN_CASE_SORT_FIELDS: &[&str] = &["discovered_at", "created_at"];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SalesReturnPageParams {
    pub page: u64,
    pub page_size: u32,
    pub sort_by: &'static str,
    pub sort_dir: SortDir,
}
/// 销售退货/异常明细响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SalesReturnLineView {
    /// 实体主键。
    pub id: String,
    /// 原销售明细。
    pub sales_order_line_id: String,
    /// 商品名称（读取视图补齐，可选）。
    #[serde(default)]
    pub product_name: Option<String>,
    /// 规格说明（读取视图补齐，可选）。
    #[serde(default)]
    pub specification: Option<String>,
    /// 计量单位（读取视图补齐，可选）。
    #[serde(default)]
    pub unit: Option<String>,
    /// 来源履约事实类型（可选）。
    pub source_fulfillment_fact_type: Option<String>,
    /// 来源履约事实行主键（可选）。
    pub source_fulfillment_line_id: Option<String>,
    /// 来源发货单主键（可选）。
    pub source_delivery_id: Option<String>,
    /// 申请异常/退回/补发数量。
    pub requested_quantity: Quantity,
    /// 实际退回数量。
    pub received_quantity: Option<Quantity>,
    /// 退回验收结果。
    pub quality_result: Option<String>,
    /// 可重新入库数量。
    pub restockable_quantity: Option<Quantity>,
    /// 退回不合格（隔离区）数量。
    #[serde(default)]
    pub unqualified_quantity: Option<Quantity>,
    /// 剩余待仓储退回验收数量。
    pub remaining_receive_quantity: Quantity,
    /// 退入仓库（退公司仓验收后填写）。
    pub warehouse_id: Option<String>,
    /// 累计已补发/重做数量。
    pub reshipped_quantity: Quantity,
    /// 剩余待补发/重做数量。
    pub remaining_reship_quantity: Quantity,
    /// 销售含税单价（详情视图补齐，可选）。
    #[serde(default)]
    pub unit_price_gross: Option<UnitPrice>,
    /// 本行退货对应含税金额（详情视图补齐，可选）。
    #[serde(default)]
    pub return_gross_amount: Option<Amount>,
    /// 提交冻结的参考含税单价（可选）。
    #[serde(default)]
    pub reference_unit_price_gross: Option<UnitPrice>,
    /// 本行拟红字冲减/退款含税金额（可选）。
    #[serde(default)]
    pub line_credit_amount: Option<Amount>,
}

/// 同批次内可见的其他销售售后处理单摘要。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesReturnSiblingCaseSummary {
    pub id: String,
    pub return_no: String,
    pub status: SalesReturnCaseStatus,
    pub source_purchase_order_id: Option<String>,
}

/// 销售退货/履约异常处理单响应视图。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SalesReturnCaseView {
    /// 实体主键。
    pub id: String,
    /// 退货/异常处理号。
    pub return_no: String,
    /// 原销售单。
    pub sales_order_id: String,
    /// 原销售单号（读取视图补齐，可选）。
    #[serde(default)]
    pub sales_order_no: Option<String>,
    /// 客户主键（读取视图补齐，可选）。
    #[serde(default)]
    pub customer_id: Option<String>,
    /// 客户名称（读取视图补齐，可选）。
    #[serde(default)]
    pub customer_name: Option<String>,
    /// 当前账号是否具备该原销售单的详情查看范围（供前端决定是否渲染可点击跳转链接）。
    #[serde(default)]
    pub can_view_sales_order: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_batch_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_at: Option<Instant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier_recovery_waived_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub procurement_return_reason: Option<String>,
    /// 同批次且在查询授权范围内的其他售后单。
    pub sibling_cases: Vec<SalesReturnSiblingCaseSummary>,
    /// 验收依据。
    pub acceptance_id: Option<String>,
    /// 处理类型。
    pub case_type: CaseType,
    /// 处置方式（补发/重做 或 退货/减量）。
    pub resolution_mode: ResolutionMode,
    /// 原因。
    pub reason: String,
    /// 发现时间（秒级时间戳）。
    pub discovered_at: Instant,
    /// 退货路线。
    pub return_route: ReturnRoute,
    /// 异常凭证附件列表。
    pub evidence_attachment_ids: Vec<String>,
    /// 作废原因（作废后持久化，可选）。
    #[serde(default)]
    pub void_reason: Option<String>,
    /// 最近一次仓储验收备注（可选）。
    #[serde(default)]
    pub inspection_note: Option<String>,
    /// 结案备注（可选）。
    #[serde(default)]
    pub completion_note: Option<String>,
    /// 处理单状态。
    pub status: SalesReturnCaseStatus,
    /// 乐观锁版本。
    pub version: u64,
    /// 审批提交版本（初值 0）。
    #[serde(default)]
    pub approval_subject_version: u32,
    /// 拟红字冲减/退款含税总额（可选）。
    #[serde(default)]
    pub credit_amount: Option<Amount>,
    /// 实际入账的红字冲减金额。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_posted_amount: Option<Amount>,
    /// 红字冲减入账时间。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_posted_at: Option<Instant>,
    /// 少收确认时填写的过账金额调整说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credit_posted_adjustment_reason: Option<String>,
    /// 采购确认留仓自售时间。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_confirmed_at: Option<Instant>,
    /// 留仓自售确认人。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_confirmed_by: Option<String>,
    /// 留仓自售说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_in_warehouse_note: Option<String>,
    /// 金额调整说明（可选）。
    #[serde(default)]
    pub amount_adjustment_reason: Option<String>,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 本处理单预计退货含税总额（详情视图补齐，可选）。
    #[serde(default)]
    pub expected_return_gross: Option<Amount>,
    /// 异常/退货明细行。
    pub lines: Vec<SalesReturnLineView>,
}

/// 销售退货/拒收处理单列表查询参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize, Validate)]
pub struct SalesReturnCaseListParams {
    /// 退货处理号模糊筛选。
    pub return_no: Option<String>,
    /// 原销售单筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 客户筛选（按关联销售单所属客户精确筛选）。
    #[serde(default)]
    pub customer_id: Option<CustomerAccountId>,
    /// 处理类型筛选。
    #[serde(default)]
    pub case_type: Option<CaseType>,
    /// 处置方式筛选。
    #[serde(default)]
    pub resolution_mode: Option<ResolutionMode>,
    /// 退货路线筛选。
    #[serde(default)]
    pub return_route: Option<ReturnRoute>,
    /// 处理单状态筛选。
    pub status: Option<SalesReturnCaseStatus>,
    /// 页码（1 起）。
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    /// 单页条数（1–100）。
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
    /// 排序字段（白名单：`discovered_at`/`created_at`）。
    pub sort_by: Option<String>,
    /// 排序方向（`asc`/`desc`）。
    pub sort_dir: Option<String>,
}

/// 归一化后的销售退货处理单列表查询参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SalesReturnCaseListQuery {
    /// 退货处理号模糊筛选。
    pub return_no: Option<String>,
    /// 原销售单筛选。
    pub sales_order_id: Option<SalesOrderId>,
    /// 客户筛选。
    pub customer_id: Option<CustomerAccountId>,
    /// 处理类型筛选。
    pub case_type: Option<CaseType>,
    /// 处置方式筛选。
    pub resolution_mode: Option<ResolutionMode>,
    /// 退货路线筛选。
    pub return_route: Option<ReturnRoute>,
    /// 处理单状态筛选。
    pub status: Option<SalesReturnCaseStatus>,
    /// 分页与排序参数。
    pub paging: SalesReturnPageParams,
}

impl SalesReturnCaseListParams {
    // 查询销售退货处理单列表前校验并规范化筛选和分页输入，返回独立于仓储的查询参数。
    // 排序字段不在白名单或排序方向非法时返回 `ValidationError`。
    pub(crate) fn normalized(&self) -> Result<SalesReturnCaseListQuery> {
        let (sort_by, sort_dir) =
            normalize_sort(&self.sort_by, &self.sort_dir, SALES_RETURN_CASE_SORT_FIELDS)?;
        Ok(SalesReturnCaseListQuery {
            return_no: normalized_text(self.return_no.as_deref()),
            sales_order_id: self.sales_order_id.clone(),
            customer_id: self.customer_id.clone(),
            case_type: self.case_type,
            resolution_mode: self.resolution_mode,
            return_route: self.return_route,
            status: self.status,
            paging: SalesReturnPageParams {
                page: page_or_default(self.page),
                page_size: page_size_or_default(self.page_size),
                sort_by,
                sort_dir,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sales_return_case_list_params_normalize_filters() {
        let params = SalesReturnCaseListParams {
            return_no: Some(" RT-1 ".to_string()),
            status: Some(SalesReturnCaseStatus::Processing),
            page: Some(2),
            page_size: Some(50),
            sort_by: Some("discovered_at".to_string()),
            sort_dir: Some("asc".to_string()),
            ..Default::default()
        };
        let query = params.normalized().unwrap();
        assert_eq!(query.return_no.as_deref(), Some("RT-1"));
        assert_eq!(query.status, Some(SalesReturnCaseStatus::Processing));
        assert_eq!(query.paging.page, 2);
        assert_eq!(query.paging.sort_by, "discovered_at");
        assert_eq!(query.paging.sort_dir, SortDir::Asc);
    }
}

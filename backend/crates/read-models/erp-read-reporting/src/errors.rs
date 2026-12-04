use crate::Error;

pub(crate) fn profit_loss_cost_allocation_limit() -> Error {
    Error::ValidationError("成本分配超过 100000 条，请缩小范围".into())
}

pub(crate) fn profit_loss_sales_revision_missing() -> Error {
    Error::ConflictError("销售单缺少匹配的正式版本，无法生成盈亏".into())
}

pub(crate) fn sales_effective_date_missing() -> Error {
    Error::ConflictError("销售单缺少生效日期".into())
}

pub(crate) fn sales_revision_revenue_mismatch() -> Error {
    Error::ConflictError("销售版本表头与明细收入不一致".into())
}

pub(crate) fn statistic_amount_overflow() -> Error {
    Error::ValidationError("统计金额超出范围".into())
}

pub(crate) fn profit_loss_period_basis_invalid() -> Error {
    Error::ValidationError("请选择销售单生效日口径".into())
}

pub(crate) fn profit_loss_coverage_filter_invalid() -> Error {
    Error::ValidationError("请在成本筛选中选择「已覆盖」「未覆盖」或「全部」".into())
}

pub(crate) fn profit_loss_group_unsupported() -> Error {
    Error::ValidationError("不支持该盈亏分组".into())
}

pub(crate) fn profit_loss_pagination_invalid() -> Error {
    Error::ValidationError("分页参数无效".into())
}

pub(crate) fn profit_loss_query_expired() -> Error {
    Error::ValidationError("当前盈亏报表查询已失效，请从第一页重新查询".into())
}

pub(crate) fn profit_loss_attribution_group_invalid() -> Error {
    Error::ValidationError("未选中有效的历史归属分组，请返回盈亏报表重新选择".into())
}

pub(crate) fn profit_loss_attribution_identity_invalid() -> Error {
    Error::ValidationError("未选中有效的历史归属人员或组织，请返回盈亏报表重新选择".into())
}

pub(crate) fn profit_loss_sort_invalid() -> Error {
    Error::ValidationError("排序参数无效".into())
}

pub(crate) fn profit_loss_sort_field_unsupported() -> Error {
    Error::ValidationError("不支持该排序字段".into())
}

pub(crate) fn profit_loss_cost_type_invalid() -> Error {
    Error::ValidationError("当前成本类型不在可选范围内，请重新选择费用类别".into())
}

pub(crate) fn profit_loss_scope_version_required() -> Error {
    Error::data_scope_changed("无法继续查看盈亏报表的后续页，请从第一页刷新后再翻页")
}

pub(crate) fn customer_query_limit() -> Error {
    Error::ValidationError("客户查询超过上限，请收窄组织或负责人条件".into())
}

pub(crate) fn quality_current_group_invalid() -> Error {
    Error::ValidationError("经营分析仅支持按客户、当前负责人或当前负责组织分组，请重新选择".into())
}

pub(crate) fn quality_attribution_group_invalid() -> Error {
    Error::ValidationError("贡献分析仅支持按历史归属人员或组织分组，请重新选择".into())
}

pub(crate) fn quality_pagination_invalid() -> Error {
    Error::ValidationError("页码超出范围，或每页条数不是 20、50、100，请从第一页重新查询".into())
}

pub(crate) fn quality_scope_version_required() -> Error {
    Error::ValidationError("无法继续查看后续页，请从第一页刷新后再翻页".into())
}

pub(crate) fn quality_query_expired() -> Error {
    Error::ValidationError("当前查询已失效，请从第一页重新查询".into())
}

pub(crate) fn quality_sort_invalid() -> Error {
    Error::ValidationError("无法应用当前排序，请重新选择排序列和升降顺序".into())
}

pub(crate) fn quality_sort_unsupported() -> Error {
    Error::ValidationError("客户质量报表不支持当前排序方式，请选择报表中可排序的列".into())
}

pub(crate) fn quality_group_invalid(name: &str) -> Error {
    Error::ValidationError(format!("未选中有效的{name}，请返回报表重新选择分组"))
}

pub(crate) fn customer_quality_resource_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("客户质量查询资源错配".into())
}

pub(crate) fn customer_quality_relation_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知客户质量关系".into())
}

pub(crate) fn date_format_invalid() -> Error {
    Error::ValidationError("请选择有效日期，或按「2026-01-31」的格式填写".into())
}

pub(crate) fn end_date_invalid() -> Error {
    Error::ValidationError("结束日期无效".into())
}

pub(crate) fn historical_candidate_limit() -> Error {
    Error::ValidationError("历史候选超过 10000 项，请缩小期间或指定客户".into())
}

pub(crate) fn matching_sales_order_limit() -> Error {
    Error::ValidationError("匹配销售单超过 10000 单，请缩小期间或指定客户".into())
}

pub(crate) fn report_text_filter_too_long() -> Error {
    Error::ValidationError("筛选文本过长".into())
}

pub(crate) fn report_date_range_invalid() -> Error {
    Error::ValidationError("结束日期不得早于开始日期，且查询期间最多 367 天，请重新选择日期".into())
}

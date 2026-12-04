use crate::Error;

pub(crate) fn purchase_detail_sales_revision_missing() -> Error {
    Error::BusinessLogicError("销售单缺少当前生效版本".into())
}

pub(crate) fn purchase_pagination_invalid() -> Error {
    Error::ValidationError("页码须大于零，搜索内容不能超过 100 字".into())
}

pub(crate) fn sales_change_approval_definition_missing() -> Error {
    Error::ConflictError("销售变更绑定的审批定义不存在".into())
}

pub(crate) fn sales_change_command_result_unavailable() -> Error {
    Error::ValidationError("此处无法查看销售变更处理结果，请打开销售变更单核对当前状态".into())
}

pub(crate) fn sales_change_current_submission_missing() -> Error {
    Error::ConflictError("销售变更当前提交不存在".into())
}

pub(crate) fn sales_change_not_visible() -> Error {
    Error::NotFound("销售变更单不存在或无权查看".into())
}

pub(crate) fn sales_change_query_limit() -> Error {
    Error::ValidationError("销售变更查询超过上限，请收窄原销售单条件".into())
}

pub(crate) fn sales_change_submission_content_missing() -> Error {
    Error::ConflictError("销售变更提交来源内容不存在".into())
}

pub(crate) fn sales_command_result_unavailable() -> Error {
    Error::ValidationError("暂时无法从此处查看销售处理结果，请打开原销售单核对当前状态，勿重复操作".into())
}

pub(crate) fn sales_detail_actor_required() -> Error {
    Error::Unauthenticated("销售详情必须提供当前账号".into())
}

pub(crate) fn sales_evidence_link_changed() -> Error {
    Error::NotFound("销售单凭证关联不存在或已变化".into())
}

pub(crate) fn sales_evidence_not_downloadable() -> Error {
    Error::NotFound("销售单凭证不存在或无权下载".into())
}

pub(crate) fn sales_export_encoding_failed() -> Error {
    Error::Internal("销售导出列表无法编码".into())
}

pub(crate) fn sales_export_source_changed() -> Error {
    Error::ConflictError("销售导出根或合同引用已变化，请重新查询".into())
}

pub(crate) fn sales_export_unavailable() -> Error {
    Error::ValidationError("暂时无法导出销售单，请返回销售单列表重新查询后导出".into())
}

pub(crate) fn sales_order_list_unavailable() -> Error {
    Error::ValidationError("暂时无法查看销售单列表，请从第一页重新查询".into())
}

pub(crate) fn sales_order_not_eligible_for_fee_purchase() -> Error {
    Error::NotFound("销售单不存在或不在费用采购可选范围内".into())
}

pub(crate) fn purchase_impact_sales_revision_missing() -> Error {
    Error::BusinessLogicError("销售单缺少当前版本，无法预判采购影响".into())
}

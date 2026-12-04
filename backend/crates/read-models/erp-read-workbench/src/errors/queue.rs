use crate::Error;

pub(crate) fn fulfillment_due_timezone_invalid() -> Error {
    Error::ValidationError("履约到期按北京时间计算，请切换为北京时间后重新查询".into())
}

pub(crate) fn fulfillment_operation_type_invalid() -> Error {
    Error::ValidationError("请选择采购到货入库、仓库发货、供应商直发、电子交付或线下服务履约".into())
}

pub(crate) fn fulfillment_operation_type_required() -> Error {
    Error::ValidationError("请选择至少一种履约作业类型，或清空筛选查看全部".into())
}

pub(crate) fn fulfillment_queue_operation_unregistered() -> Error {
    Error::Internal("履约队列返回未注册作业类型".into())
}

pub(crate) fn fulfillment_queue_page_limit() -> Error {
    Error::ValidationError("履约队列页码过大，请缩小筛选范围后从第一页查询".into())
}

pub(crate) fn fulfillment_queue_prerequisite_unregistered() -> Error {
    Error::Internal("履约队列返回未注册先决条件状态".into())
}

pub(crate) fn fulfillment_queue_authorization_missing() -> persistence_core::Error {
    persistence_core::Error::UnsupportedDeployment("履约队列缺少任务授权")
}

pub(crate) fn fulfillment_queue_authorization_model_mismatch() -> persistence_core::Error {
    persistence_core::Error::UnsupportedDeployment("履约队列任务授权模型不匹配")
}

pub(crate) fn fulfillment_queue_offset_overflow() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("fulfillment_queue_offset")
}

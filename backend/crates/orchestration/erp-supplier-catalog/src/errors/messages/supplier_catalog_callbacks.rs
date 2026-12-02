use crate::Error;

pub(crate) fn product_handle_conflict() -> Error {
    Error::ConflictError("商品同步通知的处理领取已失效，请等待下一轮自动恢复".into())
}

pub(crate) fn product_handle_duplicate() -> Error {
    Error::ConflictError("该商品同步通知已处理完成，无需重复处理".into())
}

pub(crate) fn product_missing() -> Error {
    Error::ValidationError("商品身份缺失".into())
}

pub(crate) fn product_permission_forbidden() -> Error {
    Error::Forbidden("商品采集授权人已无同步权限，请重新授权同步".into())
}

pub(crate) fn product_record_not_found() -> Error {
    Error::NotFound("未找到对应的商品同步通知记录，请刷新后核对".into())
}

pub(crate) fn product_specification_blocked() -> Error {
    Error::BusinessLogicError("商品或规格暂不可见，请核实原来源；不按缺项下架".into())
}

pub(crate) fn product_status_blocked() -> Error {
    Error::BusinessLogicError("商品补查未取得明确可售状态或采购报价".into())
}

pub(crate) fn product_supplier_mismatch() -> Error {
    Error::Forbidden("商品同步通知与当前供应商连接不匹配，请联系管理员核对连接配置".into())
}

pub(crate) fn product_time_mismatch() -> Error {
    Error::ConflictError("商品补查身份或观察时间不一致".into())
}

pub(crate) fn product_unsupported() -> Error {
    Error::ValidationError("不支持当前商品同步通知的目标类型，请核对通知内容".into())
}

pub(crate) fn source_product_unsupported() -> Error {
    Error::BusinessLogicError("来源尚不支持商品补查".into())
}

pub(crate) fn source_unsupported() -> Error {
    Error::BusinessLogicError("来源尚不支持可售地区补查".into())
}

pub(crate) fn update_product_conflict() -> Error {
    Error::ConflictError("已有更新商品观察，请重新查询".into())
}

pub(crate) fn update_product_not_found() -> Error {
    Error::NotFound("城市覆盖更新对应的商品目录不存在，请先同步供应商目录".into())
}

use crate::Error;

pub(crate) fn product_catalog_duplicate() -> Error {
    Error::ConflictError("商品目录同步进度不可跳过或重复处理，请刷新状态".into())
}

pub(crate) fn product_catalog_mismatch() -> Error {
    Error::ValidationError("商品目录同步通知内容不一致，请稍后重试".into())
}

pub(crate) fn product_catalog_missing() -> Error {
    Error::ValidationError("目标尚无商品目录基础数据，请先同步目录".into())
}

pub(crate) fn product_catalog_unavailable() -> Error {
    Error::ValidationError("该同步通知不属于商品目录更新，无法处理".into())
}

pub(crate) fn product_handle_conflict() -> Error {
    Error::ConflictError("商品提示已处理".into())
}

pub(crate) const RECEIVED_NORMALIZE_REQUIRED_TEXT: &str = "推送证据密文不能为空";
pub(crate) fn refresh_hints_iter_any_invalid() -> Error {
    Error::ValidationError("推送仍包含未应用的非订单变化".into())
}

pub(crate) fn result_quantity_invalid() -> Error {
    Error::ValidationError("订单同步结果数量无效，请核对后重试".into())
}

pub(crate) const SUPPLIER_CALLBACK_NORMALIZE_REQUIRED_TEXT: &str = "推送证据超限";
pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("供应商推送接收意图无效".into())
}

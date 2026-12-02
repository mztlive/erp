use crate::Error;

pub(crate) fn delete_supplier_image_failed() -> Error {
    Error::Internal("清理未使用的供应商图片失败".into())
}

pub(crate) fn image_forbidden() -> Error {
    Error::Forbidden("图片同步授权人已失效，请重新授权同步".into())
}

pub(crate) fn image_source_not_found() -> Error {
    Error::NotFound("图片来源同步任务不存在".into())
}

pub(crate) fn invalid_image_supplier_image_invalid() -> Error {
    Error::ValidationError("供应商图片格式、大小或实际尺寸无效；仅支持 PNG、JPEG、WebP".into())
}

pub(crate) fn product_image_blocked() -> Error {
    Error::BusinessLogicError("商品图片准备超时，部分图片等待重新核验".into())
}

pub(crate) fn save_supplier_failed() -> Error {
    Error::Internal("保存供应商商品图片失败，请重试".into())
}

pub(crate) fn source_image_failed() -> Error {
    Error::Internal("来源图片读取器初始化失败".into())
}

pub(crate) fn source_image_not_configured() -> Error {
    Error::ValidationError("来源图片内容校验密钥未配置".into())
}

pub(crate) fn supplier_image_blocked() -> Error {
    Error::BusinessLogicError("供应商图片不可读取，请核对图片来源".into())
}

pub(crate) fn supplier_image_failed() -> Error {
    Error::BusinessLogicError("供应商图片读取失败，请重试".into())
}

pub(crate) fn supplier_image_invalid() -> Error {
    Error::ValidationError("供应商图片地址无效，请核对来源".into())
}

pub(crate) fn supplier_image_mismatch() -> Error {
    Error::ValidationError("供应商图片实际格式与内容类型不一致".into())
}

pub(crate) fn supplier_image_read_blocked() -> Error {
    Error::BusinessLogicError("供应商图片读取超时，请重试".into())
}

pub(crate) fn supplier_product_changed() -> Error {
    Error::ConflictError("供应商商品已变化，图片将重新处理".into())
}

pub(crate) fn supplier_product_exceeded() -> Error {
    Error::ValidationError("供应商商品图片超过 10 MiB，请核对来源".into())
}

pub(crate) fn supplier_product_failed() -> Error {
    Error::Internal("供应商商品图片核验中断，请重试".into())
}

pub(crate) fn supplier_product_image_exceeded() -> Error {
    Error::ValidationError("供应商商品图片超过 100 张，请分批处理".into())
}

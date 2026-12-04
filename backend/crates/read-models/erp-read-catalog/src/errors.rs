use crate::Error;

pub(crate) fn delivery_area_not_found() -> Error {
    Error::ValidationError("找不到所选配送地区，请重新选择省、市或区县".into())
}

pub(crate) fn delivery_coverage_query_expired() -> Error {
    Error::ValidationError("当前查询已失效，请刷新商品及配送地址后重新查询".into())
}

pub(crate) fn delivery_coverage_query_limit() -> Error {
    Error::ValidationError("每次最多查询 100 个商品，每个商品最多核对 100 个配送地区，请减少后重试".into())
}

pub(crate) fn product_not_visible() -> Error {
    Error::NotFound("商品不存在或无权查看".into())
}

pub(crate) fn product_query_expired() -> Error {
    Error::ValidationError("本次商品查询已失效，请刷新商品列表后重新查询".into())
}

pub(crate) fn sellable_product_query_unavailable() -> Error {
    Error::ValidationError("暂时无法查询可售商品，请从商品列表重新查询".into())
}

pub(crate) fn sellable_product_scope_unavailable() -> Error {
    Error::ValidationError("暂时无法确认当前账号可查看的商品，请刷新商品列表后重新查询".into())
}

pub(crate) fn inquiry_template_product_selection_invalid() -> Error {
    Error::ValidationError("请选择 1 至 1000 个不重复的商品".into())
}

pub(crate) fn inquiry_template_products_unavailable(count: usize, details: &str) -> Error {
    Error::ValidationError(format!(
        "有 {count} 个商品无法生成询价模板，本次未下载：{details}{}",
        if count > 5 { "；仅显示前 5 项，请处理后重试" } else { "" }
    ))
}

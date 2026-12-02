use super::Error;

impl Error {
    pub(crate) fn delivery_area_not_found() -> Self {
        Self::ValidationError("找不到所选配送地区，请重新选择省、市或区县".into())
    }

    pub(crate) fn delivery_coverage_query_expired() -> Self {
        Self::ValidationError("当前查询已失效，请刷新商品及配送地址后重新查询".into())
    }

    pub(crate) fn delivery_coverage_query_limit() -> Self {
        Self::ValidationError("每次最多查询 100 个商品，每个商品最多核对 100 个配送地区，请减少后重试".into())
    }

    pub(crate) fn product_category_chain_invalid() -> Self {
        Self::ValidationError("商品分类链非法".into())
    }

    pub(crate) fn product_not_visible() -> Self {
        Self::NotFound("商品不存在或无权查看".into())
    }

    pub(crate) fn product_query_expired() -> Self {
        Self::ValidationError("本次商品查询已失效，请刷新商品列表后重新查询".into())
    }

    pub(crate) fn purchase_owner_filter_limit() -> Self {
        Self::ValidationError("采购负责人筛选超过上限，请收窄组织或维护人条件".into())
    }

    pub(crate) fn sellable_product_query_unavailable() -> Self {
        Self::ValidationError("暂时无法查询可售商品，请从商品列表重新查询".into())
    }

    pub(crate) fn sellable_product_scope_unavailable() -> Self {
        Self::ValidationError("暂时无法确认当前账号可查看的商品，请刷新商品列表后重新查询".into())
    }
}

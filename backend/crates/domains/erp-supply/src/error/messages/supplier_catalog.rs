use crate::Error;

pub(crate) fn catalog_too_long() -> Error {
    Error::ValidationError("目录筛选文本过长".into())
}

pub(crate) fn handle_disallowed() -> Error {
    Error::ValidationError("仅处理未入库项不能同时筛选已入库项".into())
}

pub(crate) fn procurement_invalid() -> Error {
    Error::ValidationError("采购报价区间无效".into())
}

pub(crate) fn procurement_supplier_disallowed() -> Error {
    Error::Forbidden("当前账号不能按采购报价筛选供应商商品".into())
}

pub(crate) fn product_catalog_changed() -> Error {
    Error::ConflictError("商品目录已变化，请刷新后重新匹配".into())
}

pub(crate) fn product_changed() -> Error {
    Error::ConflictError("公司商品或供给已变化，请重新核对".into())
}

pub(crate) fn product_invalid() -> Error {
    Error::ValidationError("商品城市补查未返回完整允许地区集合".into())
}

pub(crate) fn product_pagination_out_of_range() -> Error {
    Error::BusinessLogicError("商品分页未前进或已超出同步上限，请联系管理员".into())
}

pub(crate) fn product_quantity_limit_exceeded() -> Error {
    Error::BusinessLogicError("商品数量超出上限".into())
}

pub(crate) fn product_region_conflict() -> Error {
    Error::ConflictError("商品区域状态已有更新，请刷新后再试".into())
}

pub(crate) fn quantity_failed() -> Error {
    Error::ValidationError("异常数量超限".into())
}

pub(crate) fn reason_invalid() -> Error {
    Error::ValidationError("须确认同一实际销售项并填写核对原因".into())
}

pub(crate) fn record_adoption_product_catalog_changed() -> Error {
    Error::ConflictError("商品目录已变化，请重新预览选品".into())
}

pub(crate) fn selection_required() -> Error {
    Error::ValidationError("选品关联身份不能为空".into())
}

pub(crate) fn sku_selection_disallowed() -> Error {
    Error::ConflictError("已选品商品须通过专门操作重新关联，不允许直接更换SKU".into())
}

pub(crate) fn sku_source_blocked() -> Error {
    Error::BusinessLogicError("来源单位与公司基础单位不同，须重新建立正确SKU和供给".into())
}

pub(crate) fn sku_unit_disallowed() -> Error {
    Error::ValidationError("核对操作不得更换公司SKU单位".into())
}

pub(crate) fn source_blocked() -> Error {
    Error::BusinessLogicError("当前来源没有待核对的身份变化".into())
}

pub(crate) fn source_disallowed() -> Error {
    Error::ValidationError("来源未提供可靠分类层级，不能包含子分类".into())
}

pub(crate) fn source_selection_invalid() -> Error {
    Error::ValidationError("来源分类或品牌最多选择 500 项".into())
}

pub(crate) fn source_specification_changed() -> Error {
    Error::ConflictError("来源规格或单位已变化，请重新核对".into())
}

pub(crate) fn source_withdraw_already_withdrawn() -> Error {
    Error::BusinessLogicError("当前来源未建立供给或已撤回，不能恢复使用".into())
}

pub(crate) fn supplier_product_conflict() -> Error {
    Error::ConflictError("供应商商品已关联其他正式供给".into())
}

pub(crate) fn supplier_product_failed() -> Error {
    Error::ValidationError("供应商商品资料校验失败，请刷新后重试".into())
}

pub(crate) fn supplier_product_mismatch() -> Error {
    Error::ConflictError("供应商商品身份不一致".into())
}

pub(crate) fn supplier_product_missing() -> Error {
    Error::ValidationError("供应商商品编号缺失".into())
}

pub(crate) fn supplier_source_conflict() -> Error {
    Error::ConflictError("供应商同一来源版本包含不同商品资料".into())
}

pub(crate) fn supplier_source_revision_conflict() -> Error {
    Error::ConflictError("供应商同一来源版本包含不同撤回事实".into())
}

pub(crate) fn supplier_specification_missing() -> Error {
    Error::ValidationError("供应商规格编号或商品名称缺失".into())
}

pub(crate) fn update_conflict() -> Error {
    Error::ConflictError("已有更新的可售地区观察，请重新查询".into())
}

pub(crate) const CATALOG_CONFIG_VERSION_OUT_OF_RANGE: &str = "技术配置版本超限";
pub(crate) const CATALOG_PRICE_OUT_OF_RANGE: &str = "目录报价超过Decimal128范围";
pub(crate) const CATALOG_SCAN_PAGE_LIMIT: &str = "目录遍历页长必须为1至500";

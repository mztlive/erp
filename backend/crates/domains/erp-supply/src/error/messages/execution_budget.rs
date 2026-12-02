pub(crate) const FREIGHT_MISSING: &str = "运费分配缺少本次执行组";
pub(crate) const FREIGHT_SUPPLIER_INVALID: &str = "批准运费涉及多个供应商平台连接，须先明确各连接费用预算";
pub(crate) const PROCUREMENT_AMOUNT_INVALID: &str = "采购预算金额无效";
pub(crate) const PROCUREMENT_AMOUNT_OUT_OF_RANGE: &str = "采购预算分配金额超出范围";
pub(crate) const PROCUREMENT_AMOUNT_SCOPE_OUT_OF_RANGE: &str = "采购预算金额超出范围";
pub(crate) const PROCUREMENT_FEE_MISSING: &str = "采购费用缺少可核验的正金额分配说明";
pub(crate) const PROCUREMENT_INVALID: &str = "采购预算尾差无效";
pub(crate) const PROCUREMENT_MISSING: &str = "采购预算缺少执行组";
pub(crate) const PROCUREMENT_QUANTITY_INVALID: &str = "采购批准数量或金额无效";
pub(crate) const PROCUREMENT_SOURCE_DUPLICATE: &str = "采购预算来源或执行组身份不完整、重复";
pub(crate) const PRODUCT_MISSING: &str = "商品预算分配缺少执行组";
pub(crate) const SUPPLIER_FULFILLMENT_INVALID: &str =
    "本次供应商平台履约涉及尚未支持的采购收费，请明确费用归属后处理";
pub(crate) const SUPPLIER_LINE_INVALID: &str = "供应商平台预算明细不属于冻结采购或数量无效";
pub(crate) const SUPPLIER_PROCUREMENT_DISALLOWED: &str =
    "供应商平台下单分组未完整覆盖批准采购数量，不能分配费用";

use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_region_unmapped() -> ConnectorError {
    error(SupplierFailureClass::MappingError, "DGSS_REGION_UNMAPPED", "供应商城市尚未绑定公司标准地区")
}

pub(crate) const SPEC_MISSING_FROM_DETAIL: &str = "供应商商品详情中缺少列表对应的规格";
pub(crate) const SPEC_UPDATE_TIME_UNREADABLE: &str = "供应商提供的规格更新时间无法读取";
pub(crate) const INVALID_SPEC_ID: &str = "供应商提供的规格编号缺失或无效";
pub(crate) const INVALID_SETTLEMENT_PRICE: &str = "供应商提供的规格结算价不是有效金额";
pub(crate) const NEGATIVE_SETTLEMENT_PRICE: &str = "供应商提供的规格结算价不能为负数";
pub(crate) const INVALID_PRODUCT_ID: &str = "供应商商品编号缺失或无效";
pub(crate) const INVALID_PRODUCT_OR_SPEC_NAME: &str =
    "供应商未提供可读取的商品或规格名称，请核对蛋糕叔叔的商品资料";
pub(crate) const MISSING_DETAIL_PRODUCT_ID: &str = "供应商商品详情缺少有效的商品编号";
pub(crate) const DETAIL_PRODUCT_MISMATCH: &str = "供应商返回了不同商品的详情";
pub(crate) const MISSING_SPEC_LIST: &str = "供应商商品详情缺少可读取的规格清单";
pub(crate) const MISSING_DETAIL_SPEC_ID: &str = "供应商商品详情缺少有效的规格编号";
pub(crate) const DUPLICATE_SPEC_ID: &str = "供应商商品详情有重复的规格编号";
pub(crate) const INVALID_SPEC_PRODUCT_ID: &str = "供应商规格关联的商品编号无效";
pub(crate) const SPEC_PRODUCT_MISMATCH: &str = "供应商规格不属于当前商品";
pub(crate) const INVALID_SPEC_STOCK: &str = "供应商提供的规格库存无效";
pub(crate) const INVALID_MARKET_PRICE: &str = "供应商提供的规格市场价不是有效金额";
pub(crate) const NEGATIVE_MARKET_PRICE: &str = "供应商提供的规格市场价不能为负数";

pub(crate) fn unrecognized_flag(error: ConnectorError, field: &str) -> ConnectorError {
    super::shared::context(error, &format!("供应商{field}无法识别"))
}

pub(crate) fn invalid_supplier_field(error: ConnectorError, label: &str) -> ConnectorError {
    super::shared::context(error, &format!("供应商提供的{label}无效"))
}

pub(crate) fn unreadable_supplier_field(error: ConnectorError, label: &str) -> ConnectorError {
    super::shared::context(error, &format!("供应商提供的{label}无法读取"))
}

pub(crate) fn at_catalog_spec(
    mut failure: ConnectorError,
    page: impl std::fmt::Display,
    product: usize,
    spec: usize,
) -> ConnectorError {
    failure.summary = format!("第 {page} 页第 {product} 个商品第 {spec} 个规格：{}", failure.summary);
    failure
}

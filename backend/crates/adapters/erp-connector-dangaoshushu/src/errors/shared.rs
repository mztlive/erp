use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_delivery_expired() -> ConnectorError {
    error(SupplierFailureClass::BusinessRejected, "DGSS_DELIVERY_EXPIRED", "配送选项已过期，须重新查询后提交")
}

pub(crate) fn dgss_mapping() -> ConnectorError {
    error(
        SupplierFailureClass::MappingError,
        "DGSS_MAPPING",
        "蛋糕叔叔提供的业务资料不完整或无法核实，请联系管理员核对供应商资料",
    )
}

// 目录字段解析失败时补上固定的字段说明，便于定位供应商资料问题；不回显原值，也不改写非映射错误。
pub(crate) fn context(mut failure: ConnectorError, message: &str) -> ConnectorError {
    if failure.class == SupplierFailureClass::MappingError {
        failure.summary = format!("{message}，请核对蛋糕叔叔的商品资料");
    }
    failure
}

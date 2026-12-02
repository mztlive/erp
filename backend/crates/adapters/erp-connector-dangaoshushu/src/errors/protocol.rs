use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::error;

pub(crate) fn dgss_http_config() -> ConnectorError {
    error(
        SupplierFailureClass::MappingError,
        "DGSS_HTTP_CONFIG",
        "蛋糕叔叔连接设置不完整，请联系管理员核对接入配置",
    )
}

pub(crate) fn dgss_local_rate_limit() -> ConnectorError {
    error(
        SupplierFailureClass::RateLimited,
        "DGSS_LOCAL_RATE_LIMIT",
        "蛋糕叔叔连接当前处理量已满，请稍后再试",
    )
}

pub(crate) fn transport_failure(write: bool) -> ConnectorError {
    error(
        if write { SupplierFailureClass::ResultUnknown } else { SupplierFailureClass::TransientFailure },
        "DGSS_TRANSPORT",
        if write {
            "蛋糕叔叔未返回操作结果，请先查询原订单或原操作，不要重复提交"
        } else {
            "暂时无法连接蛋糕叔叔，请稍后重新查询"
        },
    )
}
pub(crate) fn invalid_response(write: bool) -> ConnectorError {
    error(
        if write { SupplierFailureClass::ResultUnknown } else { SupplierFailureClass::MappingError },
        "DGSS_RESPONSE_INVALID",
        if write {
            "蛋糕叔叔返回的信息无法确认操作结果，请查询原操作，不要重复提交"
        } else {
            "蛋糕叔叔返回的资料不完整或无法读取，请联系管理员核对供应商资料"
        },
    )
}
pub(crate) fn http_failure(status: u16, write: bool) -> ConnectorError {
    let class = match status {
        401 | 403 => SupplierFailureClass::AuthSignature,
        _ if write => SupplierFailureClass::ResultUnknown,
        429 => SupplierFailureClass::RateLimited,
        _ => SupplierFailureClass::TransientFailure,
    };
    let summary = match class {
        SupplierFailureClass::AuthSignature => "蛋糕叔叔未授权当前账号，请联系管理员核对连接授权",
        SupplierFailureClass::ResultUnknown => "蛋糕叔叔未确认操作结果，请查询原操作，不要重复提交",
        SupplierFailureClass::RateLimited => "蛋糕叔叔当前查询较多，请稍后重新查询",
        _ => "暂时无法从蛋糕叔叔读取资料，请稍后重新查询",
    };
    error(class, &format!("DGSS_HTTP_{status}"), summary)
}

pub(crate) fn business_rejection(code: i64) -> ConnectorError {
    let class = match code {
        201 | 90000 | 90001 | 90002 => SupplierFailureClass::AuthSignature,
        _ => SupplierFailureClass::BusinessRejected,
    };
    // msg 可能含地址、手机号或供应商回显的请求，不向日志/错误转发。
    let summary = if class == SupplierFailureClass::AuthSignature {
        "蛋糕叔叔拒绝当前账号访问，请联系管理员核对授权"
    } else {
        "蛋糕叔叔未接受本次业务操作，请核对商品、订单或配送资料后再处理"
    };
    error(class, &format!("DGSS_{code}"), summary)
}

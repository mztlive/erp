use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::ports::connector::common::ConnectorError;

use crate::{error, mapping};

pub(crate) fn account_configuration_incomplete() -> ConnectorError {
    mapping("京东账号执行配置不完整或归属不一致")
}

pub(crate) fn funds_query_mismatch() -> ConnectorError {
    mapping("京东资金查询账号与订单执行账号不一致")
}

pub(crate) fn connection_incomplete() -> ConnectorError {
    mapping("京东连接设置不完整，请联系管理员核对接入配置")
}

pub(crate) fn connection_invalid() -> ConnectorError {
    mapping("京东连接尚未启用，请联系管理员开通")
}

pub(crate) fn connection_unavailable() -> ConnectorError {
    mapping("京东连接无法建立，请联系管理员核对接入配置")
}

pub(crate) fn request_time_unavailable() -> ConnectorError {
    mapping("京东请求时间无法编码")
}

pub(crate) fn http_transport_failed() -> ConnectorError {
    error(
        SupplierFailureClass::TransientFailure,
        "JD_VOP_HTTP_TRANSPORT_FAILED",
        "暂时无法连接京东，请稍后重新查询",
    )
}

pub(crate) fn data_read_unreadable() -> ConnectorError {
    mapping("京东返回的资料过多，无法读取，请缩小查询范围或联系管理员核对")
}

pub(crate) const CONFIRMATION_RESULT_FAILED: &str =
    "京东尚未确认原操作结果，请查询原订单或原操作，不要重复提交";

pub(crate) fn product_pool_pagination_exceeded() -> ConnectorError {
    mapping("京东商品池分页大小超过100")
}

pub(crate) fn product_scope_out_of_range() -> ConnectorError {
    mapping("京东商品扩展枚举超出接口范围")
}

pub(crate) fn quote_quantity_invalid() -> ConnectorError {
    mapping("京东报价数量须为正整数")
}

pub(crate) fn quote_quantity_out_of_range() -> ConnectorError {
    mapping("京东报价数量超出接口范围")
}

pub(crate) fn number_invalid() -> ConnectorError {
    mapping("京东地区级别或父级编号无效")
}

pub(crate) fn product_address_mismatch() -> ConnectorError {
    mapping("京东商品或地址读取方法不匹配")
}

pub(crate) fn call_channel_out_of_range() -> ConnectorError {
    mapping("京东调用渠道超出接口范围")
}

pub(crate) fn request_channel_mismatch() -> ConnectorError {
    mapping("京东请求渠道与受控账号不一致")
}

pub(crate) fn request_encoding_unavailable() -> ConnectorError {
    mapping("京东业务请求无法编码")
}

pub(crate) fn request_invalid() -> ConnectorError {
    mapping("京东业务请求结构无效")
}

pub(crate) fn order_no_invalid() -> ConnectorError {
    mapping("京东原第三方订单号无效")
}

pub(crate) fn request_number_exceeded() -> ConnectorError {
    mapping("京东请求编号数量超过接口范围")
}

pub(crate) fn original_order_query_missing() -> ConnectorError {
    mapping("京东原订单查询身份缺失")
}

pub(crate) fn deposit_freight_unsupported() -> ConnectorError {
    mapping("京东首期仅支持预存款运费预检")
}

pub(crate) fn request_product_invalid() -> ConnectorError {
    mapping("京东请求商品数量须为1至100项")
}

pub(crate) fn product_quantity_invalid() -> ConnectorError {
    mapping("京东商品数量须为正整数")
}

pub(crate) fn funds_query_out_of_range() -> ConnectorError {
    mapping("京东资金查询分页超出接口范围")
}

pub(crate) fn batch_read_out_of_range() -> ConnectorError {
    mapping("京东消息类型批次或读取模式超出首期范围")
}

pub(crate) fn read_method_mismatch() -> ConnectorError {
    mapping("京东订单读取方法不匹配")
}

pub(crate) fn cancellation_reason_exceeded() -> ConnectorError {
    mapping("京东取消原因超过200字")
}

pub(crate) fn parameter_encoding_unavailable() -> ConnectorError {
    mapping("京东业务参数无法编码，请核对请求资料")
}

pub(crate) fn data_incomplete() -> ConnectorError {
    mapping("京东接入资料不完整，请联系管理员核对账号授权和连接配置")
}

pub(crate) fn connection_configuration_invalid() -> ConnectorError {
    mapping("京东连接配置不符合接入要求，请联系管理员核对账号授权")
}

pub(crate) fn write_result_unknown() -> ConnectorError {
    error(
        SupplierFailureClass::ResultUnknown,
        "JD_VOP_WRITE_RESULT_UNKNOWN",
        "京东原请求结果待核实，请查询原结果",
    )
}

pub(crate) fn read_closed() -> ConnectorError {
    error(SupplierFailureClass::TransientFailure, "JD_VOP_READ_CLOSED", "京东读取服务暂不可用")
}

pub(crate) fn read_timeout() -> ConnectorError {
    error(SupplierFailureClass::TransientFailure, "JD_VOP_READ_TIMEOUT", "京东读取超时，请稍后重试")
}

pub(crate) const INVALID_SUPPLIER_SCALAR: &str = "invalid supplier scalar";

pub(crate) const INVALID_SUPPLIER_IDENTIFIER: &str = "invalid supplier identifier";

pub(crate) fn decode_data_read_unreadable() -> ConnectorError {
    mapping("京东返回的资料无法读取，请联系管理员核对京东连接")
}

pub(crate) fn query_business_data_missing() -> ConnectorError {
    mapping("京东未返回所查询的业务资料，请联系管理员核对京东连接")
}

pub(crate) fn query_data_unreadable() -> ConnectorError {
    mapping("京东返回的查询资料无法读取，请联系管理员核对京东连接")
}

pub(crate) fn result_missing() -> ConnectorError {
    mapping("京东未返回所需的业务结果，请联系管理员核对京东连接")
}

pub(crate) fn result_read_unreadable() -> ConnectorError {
    mapping("京东返回的业务结果无法读取，请联系管理员核对京东连接")
}

pub(crate) fn recognition_reason_missing() -> ConnectorError {
    mapping("京东未提供可识别的失败原因，请联系管理员核对京东连接")
}

pub(crate) fn decode_result_result_missing() -> ConnectorError {
    mapping("京东未返回必要的业务结果，请联系管理员核对查询范围")
}

pub(crate) fn business_data_invalid() -> ConnectorError {
    mapping("京东返回的业务资料不符合要求，请联系管理员核对京东资料")
}

pub(crate) const MISSING_SUPPLIER_MULTIPLE: &str = "missing supplier multiple";

pub(crate) const CONFLICTING_SUPPLIER_MULTIPLES: &str = "conflicting supplier multiples";

pub(crate) fn classify_supplier_code(code: &str) -> ConnectorError {
    let class = match code {
        "2001" | "2002" | "2003" => SupplierFailureClass::AuthSignature,
        "2010" | "2011" => SupplierFailureClass::RateLimited,
        "1001" | "1002" | "1003" | "1004" | "1005" => SupplierFailureClass::BusinessRejected,
        _ => SupplierFailureClass::CapabilityGap,
    };
    let code = if code.len() <= 32 && code.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        format!("JD_VOP_{code}")
    } else {
        "JD_VOP_UNKNOWN_BUSINESS_CODE".into()
    };
    let summary = match class {
        SupplierFailureClass::AuthSignature => "京东未授权当前账号处理此业务，请联系管理员核对京东授权",
        SupplierFailureClass::RateLimited => "京东当前处理的请求较多，请稍后再试",
        SupplierFailureClass::BusinessRejected => {
            "京东未接受本次业务操作，请核对商品、订单或配送资料后再处理"
        },
        _ => "京东未确认支持本次业务，请联系管理员核对账号已开通的功能",
    };
    error(class, &code, summary)
}

pub(crate) fn read_http_failure(status: u16) -> ConnectorError {
    let class = match status {
        401 | 403 => SupplierFailureClass::AuthSignature,
        429 => SupplierFailureClass::RateLimited,
        500..=599 => SupplierFailureClass::TransientFailure,
        _ => SupplierFailureClass::MappingError,
    };
    let code = if (300..400).contains(&status) {
        "JD_VOP_HTTP_REDIRECT_REJECTED".into()
    } else {
        format!("JD_VOP_HTTP_{status}")
    };
    let summary = match class {
        SupplierFailureClass::AuthSignature => "京东未授权当前账号，请联系管理员核对连接授权",
        SupplierFailureClass::RateLimited => "京东当前查询较多，请稍后重新查询",
        SupplierFailureClass::TransientFailure => "暂时无法从京东读取资料，请稍后重新查询",
        _ => "京东未返回可读取的资料，请联系管理员核对连接配置",
    };
    error(class, &code, summary)
}

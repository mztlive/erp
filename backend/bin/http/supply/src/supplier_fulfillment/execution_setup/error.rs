use erp_http_core::http::errors::Error;

pub(super) fn supplier_order_execution_setup_missing() -> Error {
    Error::NotFound("此订单尚未配置自动下单接入，请先完善供应商连接设置".into())
}

pub(super) fn supplier_agreement_required() -> Error {
    Error::Unprocessable("供应商协议尚未配置".into())
}

pub(super) fn supplier_agreement_missing() -> Error {
    Error::NotFound("供应商协议尚未配置".into())
}

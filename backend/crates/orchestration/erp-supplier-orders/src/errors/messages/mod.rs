//! 按业务能力管理的错误文案。

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn api_not_found() -> Error {
        Error::NotFound("原 API 执行不存在".into())
    }

    pub(crate) fn procurement_not_found() -> Error {
        Error::NotFound("原采购执行不存在".into())
    }

    pub(crate) fn source_purchase_order_not_found() -> Error {
        Error::NotFound("来源采购单不存在".into())
    }

    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商订单不存在".into())
    }
}

pub(crate) mod supplier_after_sales;

pub(crate) mod supplier_api_orders;

pub(crate) mod supplier_callbacks {
    use crate::Error;

    pub(crate) fn address_update_unsupported() -> Error {
        Error::ValidationError("平台通知暂不支持地址字典更新，请通过其他方式维护".into())
    }

    pub(crate) fn code_invalid() -> Error {
        Error::ValidationError("推送正文编码格式无效，请核对后重试".into())
    }

    pub(crate) fn connection_record_mismatch() -> Error {
        Error::ConflictError("同一平台通知对应的连接或报文内容不一致，已保留原接收记录".into())
    }

    pub(crate) fn handle_invalid() -> Error {
        Error::ValidationError("平台通知身份、应答或处理方式无效，当前仅支持可补查通知".into())
    }

    pub(crate) fn object_mismatch() -> Error {
        Error::ValidationError("平台通知主题与目标对象不匹配，请核对后重试".into())
    }

    pub(crate) fn object_restore_unsupported() -> Error {
        Error::ValidationError("平台通知的目标对象暂不支持自动恢复，请人工核对".into())
    }

    pub(crate) fn persist_receipt_conflict() -> Error {
        Error::ConflictError("推送接收去重证据无法核实".into())
    }

    pub(crate) fn supplier_invalid() -> Error {
        Error::ValidationError("当前供应商未开通平台消息通知能力，请联系管理员核对连接配置".into())
    }

    pub(crate) fn supplier_missing() -> Error {
        Error::ValidationError("供应商平台通知缺少刷新内容，请核对消息格式".into())
    }
}

pub(crate) mod supplier_credentials {
    pub(crate) const CONNECTION_CONFIGURATION_CHANGED: &str = "京东连接配置已变化";
    pub(crate) const SUPPLIER_CONNECTION_DISALLOWED: &str = "当前账号不能操作此供应商连接";
    pub(crate) const SUPPLIER_CONNECTION_INVALID: &str = "未知供应商连接动作";
}

pub(crate) mod supplier_deposits;

pub(crate) mod supplier_messages;

pub(crate) mod supplier_order_tracking;

pub(crate) fn maintenance_timeout() -> erp_supply::ports::connector::common::ConnectorError {
    erp_supply::ports::connector::common::ConnectorError {
        class: erp_supply::entity::failure::SupplierFailureClass::ResultUnknown,
        code: "JD_VOP_CREDENTIAL_MAINTENANCE_TIMEOUT".into(),
        summary: "京东授权维护结果待核实，请核对原续期状态".into(),
        retry_after: None,
    }
}

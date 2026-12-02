use super::Error;

pub(in crate::http) const INVALID_CREDENTIALS_MESSAGE: &str = "用户名或密码错误";

pub(crate) fn clock_out_of_range() -> erp_identity::Error {
    erp_identity::Error::Internal("时间越界".into())
}

pub(crate) fn page_limit_out_of_range(max_limit: u32) -> String {
    format!("limit 必须在 1 到 {max_limit} 之间")
}

pub(crate) fn sales_order_id_missing() -> erp_fulfillment_execution::Error {
    erp_fulfillment_execution::Error::ValidationError("sales_order_id 不能为空".into())
}

impl Error {
    pub(crate) fn invalid_credentials() -> Self {
        Self::Unauthorized(INVALID_CREDENTIALS_MESSAGE.into())
    }

    pub(crate) fn use_authorized_customer_search() -> Self {
        Self::BadRequest("全部有权客户请使用专用查询入口".into())
    }

    pub(crate) fn inventory_post_requires_approval() -> Self {
        Self::Conflict("库存调整过账只能由审批最终通过动作调用".into())
    }

    pub(crate) fn notification_missing() -> Self {
        Self::NotFound("消息不存在，请刷新收件箱".into())
    }

    pub(crate) fn payment_request_command_mismatch() -> Self {
        Self::BadRequest("付款申请身份与付款命令不一致".into())
    }

    pub(crate) fn only_full_selection_supported() -> Self {
        Self::Unprocessable("换品与自组为后续能力，当前仅支持整套选择".into())
    }

    pub(crate) fn dangaoshushu_connection_missing() -> Self {
        Self::Unprocessable("蛋糕叔叔连接尚未配置".into())
    }

    pub(crate) fn expired_portal_session() -> Self {
        Self::Unauthorized("登录已失效，请重新登录".into())
    }

    pub(crate) fn invalid_supplier_response_status() -> Self {
        Self::Internal("供应商应答状态无效".into())
    }

    pub(crate) fn request_task_manager_unavailable() -> Self {
        Self::Internal("请求任务管理不可用".into())
    }

    pub(crate) fn request_tasks_stopping() -> Self {
        Self::Internal("服务正在停止，请查询原任务状态".into())
    }
}

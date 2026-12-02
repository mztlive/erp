use crate::Error;

pub(crate) const ACCOUNT_REQUIRED: &str = "预存款账户不能为空";
pub(crate) const ACCOUNT_TOO_LONG: &str = "预存款账户过长";
pub(crate) const ADDRESS_CONFIGURATION_REQUIRED: &str = "地址配置引用不能为空";
pub(crate) const ADDRESS_CONFIGURATION_TOO_LONG: &str = "地址配置引用过长";
pub(crate) const BIND_SUPPLIER_DEPOSIT_NORMALIZE_REQUIRED_TEXT: &str = "外部资金账号不能为空";
pub(crate) const CODES_INTO_ITER_ANY_INVALID: &str = "能力变更代码不能重复";
pub(crate) fn command_failed() -> Error {
    Error::Internal("引用命令分派错误".into())
}

pub(crate) const COMMAND_RECEIPT_MUST_BE_POSITIVE: &str = "命令回执的连接版本必须大于零";
pub(crate) fn configuration_procurement_missing() -> Error {
    Error::BusinessLogicError("能力缺少与当前配置匹配的采购业务确认".into())
}

pub(crate) const CONFIGURATION_REVISION_MUST_BE_POSITIVE: &str = "技术配置版本必须大于零";
pub(crate) const CONFIGURATION_REVISION_OVERFLOW: &str = "技术配置版本溢出";
pub(crate) fn connection_configuration_disallowed() -> Error {
    Error::BusinessLogicError("连接启用期间不能变更配置，请先停用连接".into())
}

pub(crate) fn connection_disallowed() -> Error {
    Error::BusinessLogicError("连接启用期间不能修改能力，请先停用连接".into())
}

pub(crate) fn connection_invalid() -> Error {
    Error::ValidationError("连接总数超限".into())
}

pub(crate) const CONNECTION_NORMALIZE_REQUIRED_TEXT: &str = "业务资料引用过长";
pub(crate) fn connection_not_found() -> Error {
    Error::NotFound("连接不存在".into())
}

pub(crate) const CONNECTION_OWNER_INVALID: &str = "连接根没有负责人或组织事实";
pub(crate) fn connection_query_mismatch() -> Error {
    Error::ValidationError("连接查询授权模型不匹配".into())
}

pub(crate) const CONNECTION_REQUIRED: &str = "连接代码不能为空";
pub(crate) const CONNECTION_SOURCE_INVALID: &str = "连接来源关系未登记";
pub(crate) const CONNECTION_SUPPLIER_UNAVAILABLE: &str = "暂时无法连接供应商，请检查供应商连接配置";
pub(crate) const CONNECTION_TOO_LONG: &str = "连接代码过长";
pub(crate) const CREDENTIAL_REFERENCE_INVALID: &str = "密钥引用不能为空";
pub(crate) const DATA_EVIDENCE_REFERENCES_LEN_INVALID: &str = "业务确认的证据引用不能超过20条";
pub(crate) const ENSURE_ACTIVE_SUPPLIER_CONNECTION_LOGIC_ERROR: &str =
    "供应商平台连接已停用，请先启用连接后重试";
pub(crate) const FINISH_REQUIRES_ELIGIBLE_STATE: &str = "只有执行中的健康检查可以写入终态";
pub(crate) const OBJECT_REVISION_MUST_BE_POSITIVE: &str = "业务确认的对象版本必须大于零";
pub(crate) fn prepare_business_confirmation_connection_not_found() -> Error {
    Error::NotFound("连接能力不存在".into())
}

pub(crate) const REQUEST_MUST_BE_POSITIVE: &str = "限流最大请求数必须大于零";
pub(crate) const REVISION_MUST_BE_POSITIVE: &str = "能力版本必须大于零";
pub(crate) const START_REQUIRES_ELIGIBLE_STATE: &str = "只有等待执行的健康检查可以开始";
pub(crate) fn status_command_failed() -> Error {
    Error::Internal("状态命令分派错误".into())
}

pub(crate) const SUPPLIER_API_NORMALIZE_REQUIRED_TEXT: &str = "外部资金账号过长";
pub(crate) const SUPPLIER_CONNECTION_FAILED: &str = "供应商连接异常，请检查连接配置";
pub(crate) const SUPPLIER_CONNECTION_INVALID: &str = "更换供应商资金账号须建立新连接";
pub(crate) const SUPPLIER_CONNECTION_LOGIC_ERROR: &str = "供应商平台连接不属于该供应商，请核对连接归属";
pub(crate) const SUPPLIER_CONNECTION_STATUS_LOGIC_ERROR: &str =
    "供应商平台连接处于故障状态，请先排查故障并恢复启用后重试";
pub(crate) fn supplier_submission_mismatch() -> Error {
    Error::ConflictError("本次供应商操作与之前提交的内容不一致，请先查询原操作结果".into())
}

pub(crate) const TIME_RESULT_REQUIRED: &str = "健康检查时间与结果必须同时提供或同时省略";
pub(crate) const UPDATE_BUSINESS_PROFILE_NORMALIZE_REQUIRED_TEXT: &str = "业务资料引用不能为空";
pub(crate) const WINDOW_SECS_INVALID: &str = "限流窗口时长必须大于零";

// 供应商连接阻断。
pub(crate) const CONNECTOR_TYPE_REQUIRED: &str = "请联系管理员补充供应商平台类型";
pub(crate) const DISABLE_BEFORE_CONFIGURATION_CHANGE: &str = "请先停用连接，再变更配置";
pub(crate) const REFERENCE_REGISTRY_UNAVAILABLE: &str = "平台配置服务尚未接入，暂不能绑定或更换配置";
pub(crate) const CONNECTOR_DEPLOYMENT_NOT_READY: &str = "供应商平台配置尚未就绪，请联系管理员";
pub(crate) const CONNECTION_ALREADY_DISABLED: &str = "连接已经停用";
pub(crate) const CONNECTION_ALREADY_ENABLED: &str = "连接已经启用";
pub(crate) const TECHNICAL_REFERENCES_MISSING: &str = "地址与密钥引用尚未全部绑定";
pub(crate) const TECHNICAL_HEALTH_CHECK_REQUIRED: &str = "当前连接配置尚未通过测试，请先测试连接";
pub(crate) const ORDER_LOOKUP_UNAVAILABLE: &str =
    "当前平台连接暂不支持订单结果查询，请联系管理员核实原订单状态";

pub(crate) fn connector_configuration_missing(kind: &str) -> String {
    format!("{kind} 尚未登记平台连接配置，请联系管理员")
}

pub(crate) const AUTHORITATIVE_REFERENCE_REGISTRY_MISSING: &str = "未注入权威引用注册表，引用绑定已失败关闭";

pub(crate) const CANCELLATION_STATUS_UNAVAILABLE: &str = "该供应商未提供独立取消进度查询";

pub(crate) const CAPABILITY_DATA_NOT_READY: &str = "供应商平台能力资料尚未就绪";

pub(crate) const CATALOG_SYNC_UNSUPPORTED: &str = "当前供应商平台暂不支持商品同步";

pub(crate) const CONNECTOR_ACCOUNT_CONFIGURATION_MISMATCH: &str = "供应商平台连接与当前账号配置不一致";

pub(crate) const CONNECTOR_CONNECTION_NOT_CONFIGURED: &str = "系统尚未配置该供应商平台连接，请联系管理员";

pub(crate) const CONNECTOR_TYPE_ALREADY_REGISTERED: &str = "供应商平台类型重复登记";

pub(crate) const JD_AUTHORIZATION_TOKEN_UNAVAILABLE: &str =
    "京东授权令牌无效、已过期或无法读取，请核对账号授权";

pub(crate) const NOTIFICATION_CAPABILITY_MISMATCH: &str = "供应商平台通知方式或能力不匹配";

pub(crate) const ORDER_FOLLOW_UP_RULES_UNVERIFIED: &str = "供应商原订单的后续执行规则尚未核实，请继续调查";

pub(crate) const REGISTERED_CONNECTOR_IMPLEMENTATION_MISMATCH: &str = "登记连接方式与平台实现不一致";

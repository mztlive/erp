use crate::Error;

pub(crate) const ASSIGNEE_ORGANIZATION_DISALLOWED: &str = "处理人组织不得使用公司占位";
pub(crate) const ASSIGNEE_ORGANIZATION_REQUIRED: &str = "处理人组织不能为空";
pub(crate) const ASSIGNEE_ORGANIZATION_TOO_LONG: &str = "处理人组织过长";
pub(crate) const ASSIGNEE_REQUIRED: &str = "处理人不能为空";
pub(crate) const ASSIGNEE_SELECTION_DISALLOWED: &str = "处理人请选择具体人员，不能填写当前账号简称";
pub(crate) const ASSIGNEE_TOO_LONG: &str = "处理人过长";
pub(crate) const CLOSE_DUPLICATE: &str = "领域关闭证据只接受重复或误派关闭动作";
pub(crate) const CLOSE_INVALID: &str = "领域关闭证据引用格式非法";
pub(crate) const CLOSE_REASON_RESTRICTED: &str = "关闭原因只能选择任务重复或分派错误，请重新选择";
pub(crate) const CLOSE_TASK_INVALID: &str = "以分派错误为由关闭时，不要填写替代任务";
pub(crate) const CLOSE_TASK_REQUIRED: &str = "关闭任务必须使用“关闭”解决方式";
pub(crate) const CREATE_TASK_NOT_REGISTERED: &str = "差异类型未注册固定责任规则，禁止创建任务";
pub(crate) fn handle_submission_mismatch() -> Error {
    Error::ConflictError("本次处理内容与之前提交的不一致，请先查询原处理结果".into())
}

pub(crate) const HANDLE_TIME_REQUIRED: &str = "标记已处理时必须同时提供处理完成时间";
pub(crate) const HANDLE_TIME_STATUS_REQUIRED: &str = "设置处理完成时间必须同时把状态置为已处理";
pub(crate) const INTEGRATION_OPS_KEY_REQUIRED: &str = "业务事实键不能为空";
pub(crate) const INTEGRATION_OPS_NORMALIZE_REQUIRED_TEXT: &str = "差异分类过长";
pub(crate) const KEY_REQUIRED: &str = "业务事实键不能为空";
pub(crate) const KEY_TOO_LONG: &str = "业务事实键过长";
pub(crate) const LEFT_FACT_REFERENCE_RIGHT_FACT_REFERENCE_INVALID: &str =
    "差异必须至少提供一侧不可变证据引用";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "决定人不能为空";
pub(crate) const OBJECT_NUMBER_REQUIRED: &str = "差异对象编号不能为空";
pub(crate) const OBJECT_NUMBER_TOO_LONG: &str = "差异对象编号过长";
pub(crate) const OBJECT_REQUIRED: &str = "差异对象类型不能为空";
pub(crate) const OBJECT_TOO_LONG: &str = "差异对象类型过长";
pub(crate) fn receipt_result_mismatch() -> Error {
    Error::Internal("W29 回执结果类型不一致".into())
}

pub(crate) const RECONCILIATION_DIFFERENCE_NORMALIZE_REQUIRED_TEXT: &str = "差异分类不能为空";
pub(crate) const RECONCILIATION_DIFFERENCE_RESOLUTION_NORMALIZE_REQUIRED_TEXT: &str = "决定人标识过长";
pub(crate) const RECORD_HANDLE_MISSING: &str = "缺少原业务记录，无法重新处理，请补充对应的业务凭据";
pub(crate) const RESOLUTION_TYPE_RESOLUTION_INVALID: &str = "非终态迁移不允许携带解决信息";
pub(crate) fn result_invalid() -> Error {
    Error::Internal("W29 幂等收据结果无效".into())
}

pub(crate) const RESULT_REQUIRED: &str = "该决定必须引用可追溯证据或正式结果";
pub(crate) const SOURCE_NUMBER_REQUIRED: &str = "来源事件编号不能为空";
pub(crate) const SOURCE_NUMBER_TOO_LONG: &str = "来源事件编号过长";
pub(crate) const SOURCE_REVISION_REQUIRED: &str = "来源契约版本不能为空";
pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源契约版本过长";
pub(crate) const START_REQUIRED: &str = "决定序号必须从 1 开始";
pub(crate) const STATUS_HANDLE_REQUIRED: &str = "消息状态为已处理时必须提供处理完成时间";
pub(crate) const STATUS_MISMATCH: &str = "决定后的派生状态与决定不一致";
pub(crate) const TASK_ASSIGNEE_REQUIRED: &str = "错误任务必须指定合格内部处理人";
pub(crate) const TASK_CLOSE_DISALLOWED: &str = "解决任务不得使用“关闭”解决方式，请走关闭迁移";
pub(crate) const TASK_DISALLOWED: &str = "替代任务不能引用自身";
pub(crate) const TASK_OBJECT_REQUIRED: &str = "错误任务必须关联消息或业务对象";
pub(crate) const TASK_REASON_INVALID: &str = "请说明任务分派错误的原因";
pub(crate) const TASK_RECORD_DISALLOWED: &str = "终态任务不允许再记录尝试";
pub(crate) const TASK_REQUIRED: &str = "解决任务必须提供解决方式";
pub(crate) const VALUE_CONTAINS_INVALID: &str = "证据引用不能包含分号";
pub(crate) const VALUE_INVALID: &str = "证据引用格式无效，请重新选择有效证据";
pub(crate) const VALUE_LEN_INVALID: &str = "终态证据引用为空或过长";

pub(crate) const INTEGRATION_ACCESS_EXPIRED: &str = "集成授权阶段已失效";
pub(crate) const INTEGRATION_ACCESS_MODEL_MISMATCH: &str = "集成授权模型与仓储不匹配";

pub(crate) const DUPLICATE_TASK_REQUIRED: &str = "DUPLICATE 必须提供替代任务";

pub(crate) const CLOSE_EVIDENCE_REQUIRED: &str = "关闭任务必须提供替代任务或终态证据";

pub(crate) const CLOSE_EVIDENCE_TOO_LONG: &str = "关闭证据过长";

pub(crate) const PROCESSING_TASK_REQUIRED: &str = "处理任务不能为空";

pub(crate) const OPERATION_RECORD_REQUIRED: &str = "操作记录不能为空";

pub(crate) const TERMINAL_EVIDENCE_REQUIRED: &str = "解决任务必须提供终态证据";

pub(crate) const RESOLUTION_EVIDENCE_TOO_LONG: &str = "解决证据过长";

pub(crate) const EVIDENCE_SET_TOO_LONG: &str = "证据引用汇总过长";

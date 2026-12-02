use crate::Error;

pub(crate) fn authorized_background_page_task_invalid() -> Error {
    Error::ValidationError("后台任务总数超限".into())
}

pub(crate) const BACKGROUND_JOB_NORMALIZE_REQUIRED_TEXT: &str = "发起人过长";
pub(crate) const BULK_JOB_OBJECT_REQUIRED: &str = "对象类型不能为空";
pub(crate) const BULK_JOB_OBJECT_TOO_LONG: &str = "对象类型过长";
pub(crate) const BULK_JOB_SCOPE_OUT_OF_RANGE: &str = "目标总数超出范围";
pub(crate) const ITEM_SEQUENCE_OUT_OF_RANGE: &str = "逐项序号超出范围";
pub(crate) fn cancel_candidate_task_not_found() -> Error {
    Error::NotFound("后台任务不存在".into())
}

pub(crate) const DATA_ITEM_COUNT_INVALID: &str = "冻结目标数必须大于零";
pub(crate) const DATA_TIME_OUT_OF_RANGE: &str = "数据截止时间超出支持范围";
pub(crate) const DOCUMENT_IDS_ITER_ANY_NOT_FOUND: &str = "找不到该业务单据类型，请联系管理员核对";
pub(crate) const HANDLE_DISALLOWED: &str = "仍有目标未处理，不能标记成功";
pub(crate) const HANDLE_DISALLOWED_EXCEEDED: &str = "已处理数不能超过目标总数";
pub(crate) const HANDLE_FAILED: &str = "失败项数超过已处理数";
pub(crate) const HANDLE_OVERFLOW: &str = "处理计数溢出";
pub(crate) const HANDLE_REQUIRED: &str = "全部行终态时已处理数必须等于目标总数";
pub(crate) const HEARTBEAT_EXECUTION_TASK_INVALID: &str = "任务执行权已失效，请查询原任务";
pub(crate) const IMPORT_TASK_INVALID: &str = "该导入任务已开始处理，请等待结果后核对，不能中途取消";
pub(crate) const ITEM_COUNT_INVALID: &str = "冻结目标不能为空";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "发起人不能为空";
pub(crate) const OBJECT_REQUIRED: &str = "对象ID不能为空";
pub(crate) const OBJECT_TOO_LONG: &str = "对象ID过长";
pub(crate) const PAGE_INVALID: &str = "页码必须大于0";
pub(crate) fn read_task_unreadable() -> Error {
    Error::ValidationError("无法读取任务提交时的资料，请核对任务详情并联系管理员".into())
}

pub(crate) const RECORD_REASON_FAILED: &str = "失败项必须记录原因代码";
pub(crate) const RECORD_REASON_FAILED_REQUIRED: &str = "失败项必须记录脱敏原因代码";
pub(crate) const RESULT_OVERFLOW: &str = "成功结果计数溢出";
pub(crate) const RESULT_QUANTITY_REQUIRED: &str = "目标总数必须与逐项结果数量一致";
pub(crate) const RESULT_RECORD_RESTRICTED: &str = "逐项结果只能记录一次";
pub(crate) const RESULT_REQUIRED: &str = "逐项结果不能为空";
pub(crate) const SAVE_SELECTION_NOT_FOUND: &str = "找不到此前保存的批量选择结果，请重新选择";
pub(crate) const SCOPE_OUT_OF_RANGE: &str = "冻结目标数超出范围";
pub(crate) const SELECTION_RESULT_RESTRICTED: &str = "选择项结果只能记录一次";
pub(crate) const SELECTION_SCOPE_OUT_OF_RANGE: &str = "批量选择的有效期超出允许范围，请重新设置";
pub(crate) const SELECTION_SUPPLIER_INVALID: &str = "请选择供应商连接后重试";
pub(crate) const SELECTION_UNSUPPORTED: &str = "不支持该批量选择操作，请刷新页面后重试";
pub(crate) const SPEC_REQUESTED_BY_TRIM_INVALID: &str = "发起人不能为空";
pub(crate) const START_REQUIRED: &str = "逐项序号必须从 1 开始";
pub(crate) const STATUS_LINE_FAILED: &str = "仅处于待确认状态的明细项可确认失败，请刷新查看最新状态";
pub(crate) const STATUS_LINE_INVALID: &str = "仅处于待确认状态的明细项可确认成功，请刷新查看最新状态";
pub(crate) const SUBMISSION_NUMBER_INVALID: &str = "本次操作的提交编号格式无效，请重新发起操作";
pub(crate) const SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
pub(crate) const SUBMISSION_NUMBER_TOO_LONG: &str = "本次操作的提交编号过长，请重新发起操作";
pub(crate) const SUBMISSION_NUMBER_UNAVAILABLE: &str =
    "本次提交编号已被其他后台任务使用，或原任务无法核对提交内容；请先查看已有任务，再发起新任务";
pub(crate) const SUBMISSION_TASK_CONFLICT: &str = "其他操作刚刚提交了后台任务，请刷新任务列表后重试";
pub(crate) const TASK_CREATE_DUPLICATE: &str = "任务创建信息不可重复绑定，请刷新任务列表后重试";
pub(crate) const TASK_END_INVALID: &str = "同步任务仍在运行或已经结束";
pub(crate) const TASK_FAILED: &str = "领域失败项与后台任务计数不一致";
pub(crate) fn task_invalid() -> Error {
    Error::ValidationError("任务所需资料格式不正确或内容过大，请检查后重新提交".into())
}

pub(crate) const TASK_NOT_FOUND: &str = "后台任务不存在";
pub(crate) const TASK_NUMBER_REQUIRED: &str = "任务编号不能为空";
pub(crate) const TASK_NUMBER_TOO_LONG: &str = "任务编号过长";
pub(crate) fn task_pagination_invalid() -> Error {
    Error::ValidationError("后台任务分页要求完整后台任务模型".into())
}

pub(crate) const TASK_STATUS_DISALLOWED: &str = "任务状态或待确认结果计数不允许核对成功";
pub(crate) const TASK_STATUS_RETRY_DISALLOWED_FAILED: &str = "当前任务状态不允许重试失败项";

pub(crate) fn cancellation_failure_message(error: &crate::Error) -> &'static str {
    use crate::Error;

    match error {
        Error::NotFound(_) => "该后台任务已不存在，请刷新任务列表",
        Error::Forbidden(_) => "当前账号无权取消该任务，请联系管理员",
        Error::Unauthenticated(_) => "登录状态已失效，请重新登录后查看任务状态",
        Error::ConflictError(_) | Error::ReceiptDuplicate(_) | Error::TransientTransaction(_) => {
            "任务状态可能已变化，请刷新任务列表并核对后再取消"
        },
        Error::OutcomeUnknown(_) => "暂时无法确认任务是否已取消，请先查看当前状态，勿重复提交",
        Error::ValidationError(_)
        | Error::InvalidInput(_)
        | Error::BusinessLogicError(_)
        | Error::Logic(_) => "当前任务无法取消，请核对任务状态；如仍无法取消，请联系管理员",
        Error::Internal(_) | Error::RepositoryError(_) => {
            "暂时无法取消该任务，请稍后查看任务状态；如仍无法取消，请联系管理员"
        },
    }
}

pub(crate) const OBJECT_TYPE_AND_ID_MISMATCH: &str = "对象类型与对象ID必须同时提供或同时省略";

pub(crate) const RESULT_TYPE_AND_ID_MISMATCH: &str = "结果对象类型与结果对象ID必须同时提供或同时省略";

pub(crate) const VERSION_AND_DIGEST_MISMATCH: &str = "预期版本与内容摘要必须同时提供或同时省略";

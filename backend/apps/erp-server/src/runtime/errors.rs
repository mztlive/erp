pub(crate) const SCHEDULER_CONFIGURATION_MISSING: &str = "Worker 必须配置 [xxl_job]";

pub(crate) const SHUTDOWN_DRAIN_TIMED_OUT: &str = "进程排空超时";

pub(crate) const SUPPLIER_TRACKING_NOT_CONFIGURED: &str = "Worker 未装配供应商跟踪能力，不能启动履约任务";

pub(crate) const UNSUPPORTED_SCHEDULER_TRIGGER: &str =
    "仅支持 BEAN、空参数、DISCARD_LATER、超时0、非分片执行";

pub(crate) const INVALID_SCHEDULER_JOB_ID: &str = "jobId 必须为正整数";

pub(crate) const SCHEDULER_AUTHENTICATION_FAILED: &str = "执行器认证失败";

pub(crate) const SCHEDULER_STOPPING: &str = "执行器正在退出";

pub(crate) const INVALID_SCHEDULER_REQUEST: &str = "调度请求格式错误或超出大小限制";

pub(crate) const INVALID_SCHEDULER_JOB: &str = "任务参数错误";

pub(crate) const SCHEDULER_JOB_BUSY: &str = "任务正在执行或等待执行";

pub(crate) const SCHEDULER_JOB_STATUS_UNKNOWN: &str = "任务状态暂不可确认";

pub(crate) const SCHEDULER_KILL_UNSUPPORTED: &str = "不支持强制终止，请等待当前轮次完成并查询 ERP 原业务记录";

pub(crate) const INVALID_SCHEDULER_LOG_QUERY: &str = "日志参数错误";

pub(crate) const SCHEDULER_RECEIPT_UNAVAILABLE: &str = "原调度回执不存在或暂不可查询";

pub(crate) const BACKGROUND_LOOP_EXITED: &str = "常驻后台循环意外退出";

pub(crate) const SCHEDULER_SCAN_UNCONFIRMED: &str = "本轮扫描未确认完成，请核对 ERP 原记录和执行日志";

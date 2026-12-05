//! 保留通过 `erp_workflow::Error` 公开的冲突错误构造器。

use crate::Error;

impl Error {
    /// 为版本已变化的任务、实例或单据生成冲突提示。
    pub fn version_conflict(target: impl Into<String>) -> Self {
        Self::ConflictError(format!("{}版本已变化，请刷新后重试", target.into()))
    }

    /// 并发修改导致版本校验失败时的通用提示。
    pub fn concurrent_modification() -> Self {
        Self::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }
}

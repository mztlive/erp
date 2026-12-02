//! BPM 纯领域错误。不含 HTTP、仓储或 ERP 业务语义。
//!
//! `Error` 用于边界值对象构造失败。模型与定义图不变式使用
//! `model::types::ModelError`，运行命令与计划计算使用 `engine::EngineError`。

pub(crate) mod engine;
mod graph;
pub(crate) mod model;

pub(crate) use model::{
    NON_CANONICAL_IDEMPOTENCY_KEY, RECEIPT_CREATION_TIME_MISMATCH, RECEIPT_EXPECTATION, RequiredText,
    TOO_MANY_RECEIPT_CREATION_TIMES,
};

/// BPM 领域操作结果。
pub type Result<T> = std::result::Result<T, Error>;

/// BPM 边界类型的稳定错误。
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum Error {
    /// 流程种类稳定代码为空、超长或不在已冻结集合内。
    #[error("流程种类稳定代码无效")]
    InvalidProcessKind,

    /// 业务对象引用缺少稳定 kind/id，或超出长度上限。
    #[error("业务对象引用无效: {0}")]
    InvalidSubjectRef(&'static str),

    /// 处理人引用为空或超出长度上限。
    #[error("处理人引用无效: {0}")]
    InvalidParticipantId(&'static str),

    /// 调用方提供的 UTC 时间无法表示为时间戳。
    #[error("时间戳无效: {0}")]
    InvalidTimestamp(&'static str),
}

impl Error {
    pub(crate) const MISSING_SUBJECT_KIND: Self = Self::InvalidSubjectRef("业务对象种类");
    pub(crate) const MISSING_SUBJECT_ID: Self = Self::InvalidSubjectRef("业务对象标识");
    pub(crate) const SUBJECT_REF_TOO_LONG: Self = Self::InvalidSubjectRef("业务对象引用字段过长");
    pub(crate) const MISSING_PARTICIPANT_ID: Self = Self::InvalidParticipantId("处理人引用不能为空");
    pub(crate) const PARTICIPANT_ID_TOO_LONG: Self = Self::InvalidParticipantId("处理人引用过长");
    pub(crate) const TIMESTAMP_OUT_OF_RANGE: Self = Self::InvalidTimestamp("超出可表示范围");
}

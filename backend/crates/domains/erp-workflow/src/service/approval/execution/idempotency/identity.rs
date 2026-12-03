//! 收据分支与当前 V3 身份。

use std::time::Duration;

use bpm::model::types::ApprovalCommandKind;
use bpm::model::{ApprovalCommandIdentity, ApprovalCommandReceipt, CanonicalCommandPayload, IdempotencyKey};

use crate::error::{Error, ErrorCode, Result};

/// 收据查找后的分支。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptBranch<'a> {
    /// 收据不存在，允许执行命令。
    Fresh,
    /// 同载荷，只允许授权回读。
    SamePayload(&'a ApprovalCommandReceipt),
    /// 异载荷或身份降级冲突。
    PayloadConflict,
}

/// 一个审批运行命令的当前 V3 身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCommandIdentity {
    current: ApprovalCommandIdentity,
}

impl PreparedCommandIdentity {
    // 用当前 V3 身份构造命令身份。
    // 返回可分类收据的命令身份。
    //
    // `current`：当前 writer 的 V3 身份。
    pub(super) fn new(current: ApprovalCommandIdentity) -> Self {
        Self { current }
    }

    /// 返回当前 writer 唯一允许写入的 V3 身份。
    /// 返回构造时冻结的当前身份。
    pub fn current(&self) -> &ApprovalCommandIdentity {
        &self.current
    }

    /// 返回已规范化幂等键。
    /// 返回当前 V3 身份上的幂等键。
    pub fn idempotency_key(&self) -> &IdempotencyKey {
        self.current.idempotency_key()
    }

    /// 返回当前 V3 收据查询 scope。
    pub fn scope_candidates(&self) -> Vec<&str> {
        vec![self.current.scope().as_str()]
    }

    /// 按完整 V3 命令身份分类收据。
    ///
    /// 无收据返回 `Fresh`；命令种类、幂等键、scope 与 digest 全部匹配返回 `SamePayload`；其余返回 `PayloadConflict`。
    ///
    /// `receipt`：已读到的命令收据；没有收据时传 `None`。
    pub fn classify<'a>(&self, receipt: Option<&'a ApprovalCommandReceipt>) -> ReceiptBranch<'a> {
        let Some(receipt) = receipt else {
            return ReceiptBranch::Fresh;
        };
        if receipt.command_kind == self.current.command_kind()
            && &receipt.idempotency_key == self.current.idempotency_key()
            && receipt.scope_id == self.current.scope().as_str()
            && receipt.payload_digest == self.current.digest().as_str()
        {
            ReceiptBranch::SamePayload(receipt)
        } else {
            ReceiptBranch::PayloadConflict
        }
    }
}

/// 在任何仓储查询前形成规范化幂等键。
/// 返回 BPM 值对象接受后的幂等键。
///
/// 空值、超长值或其他 BPM 值对象约束不满足时返回校验错误。
///
/// `raw`：调用方原始幂等键。
pub fn normalize_idempotency_key(raw: &str) -> Result<IdempotencyKey> {
    IdempotencyKey::parse(raw).map_err(|error| {
        tracing::debug!(%error, "审批提交编号校验失败");
        crate::error::messages::approval::approval_submission_number_invalid()
    })
}

// 构造当前 writer 唯一允许写入的 V3 命令身份。
// 返回 V3 `ApprovalCommandIdentity`。
//
// 幂等键或载荷字段非法时返回校验错误。
//
// `key`：已规范化幂等键；`scope_payload`：当前 scope 载荷。
// `digest_payload`：当前 digest 载荷。
pub(super) fn current_identity(
    kind: ApprovalCommandKind,
    domain: &str,
    key: IdempotencyKey,
    scope_payload: CanonicalCommandPayload,
    digest_payload: CanonicalCommandPayload,
) -> Result<ApprovalCommandIdentity> {
    ApprovalCommandIdentity::new(kind, domain, key, scope_payload, digest_payload)
        .map_err(map_submission_error)
}

/// 幂等冲突的稳定错误。
/// 返回 `ApprovalIdempotencyPayloadConflict`。
pub fn payload_conflict_error() -> Error {
    Error::from_approval_code(ErrorCode::ApprovalIdempotencyPayloadConflict)
}

/// 映射 receipt-first 第一笔写错误。
///
/// 仅审批命令收据 identity 唯一索引竞争允许退出失败会话后回读；收据主键、
/// 未知索引或其他业务集合唯一冲突均失败关闭。
///
/// 命令收据幂等索引冲突返回 `ReceiptDuplicate`；其他冲突或写入失败返回转换后的服务错误。
///
/// `error`：第一笔收据写入返回的持久化错误。
pub fn map_receipt_first_write_error(error: persistence_core::Error) -> Error {
    if error.duplicate_index_name()
        == Some(crate::repository::bpm::APPROVAL_COMMAND_RECEIPT_IDEMPOTENCY_INDEX)
    {
        Error::ReceiptDuplicate(error)
    } else {
        Error::from(error)
    }
}

/// 当命令只允许在新会话有限回读原结果时返回 `true`。
///
/// `OutcomeUnknown`、`ReceiptDuplicate` 或 `TransientTransaction` 返回 `true`。
///
/// `error`：提交返回的服务错误。
pub fn command_may_have_committed(error: &Error) -> bool {
    matches!(error, Error::OutcomeUnknown(_) | Error::ReceiptDuplicate(_) | Error::TransientTransaction(_))
}

/// 返回命令结果有限回读的指数退避，上限为 160ms。
/// 返回 `5ms` 左移最多 5 位后的等待时间。
///
/// `attempt`：从 0 开始的回放轮次。
pub fn command_recovery_delay(attempt: usize) -> Duration {
    let shift = u32::try_from(attempt).unwrap_or(u32::MAX).min(5);
    Duration::from_millis(5_u64 << shift)
}

pub(super) fn map_submission_error(error: bpm::model::ModelError) -> Error {
    tracing::debug!(%error, "审批提交内容校验失败");
    crate::error::messages::approval::approval_submission_invalid()
}

//! 四资金纠错实体共用的纯规则（§6.11 共同不变量与审批版本）。
//!
//! 原寄宿于 `customer_refund` 并被其余三实体以 `super::customer_refund::`
//! 路径复用；现下沉到同层共享模块，四实体均从此处引用。校验规则与文案不变。

use erp_core::money::Amount;
use erp_core::validation::normalize_required_text;
use erp_core::{Error, Result};

use crate::error::messages::customer_refund::{
    REFUND_RECEIVABLE_ALSO_SET, REFUND_RECEIVABLE_SOURCE_REQUIRED,
};

/// 经办人/复核人标识最大长度。
pub(crate) const ACTOR_MAX_LEN: usize = 128;
/// 纠错单据编号最大长度（退款单号/冲正单号共用）。
pub(crate) const DOCUMENT_NO_MAX_LEN: usize = 64;
/// 原因代码最大长度。
pub(crate) const REASON_CODE_MAX_LEN: usize = 32;
/// 原因文本最大长度。
pub(crate) const REASON_TEXT_MAX_LEN: usize = 512;
/// 创建人标识最大长度。
pub(crate) const CREATOR_ID_MAX_LEN: usize = 128;

// 校验财务经办人与复核人分离。
// 规则（数据模型 §6.11 共同不变量）：财务经办人与复核人不得相同。
// 返回规范化后的经办人/复核人。
// `handled_by` 为经办人；`reviewed_by` 为复核人。
// 任一方为空/超长或两者相同时返回错误。
pub(crate) fn validate_actor_pair(handled_by: String, reviewed_by: String) -> Result<(String, String)> {
    let handled_by = normalize_required_text(
        handled_by,
        crate::error::messages::returns::HANDLER_REQUIRED,
        ACTOR_MAX_LEN,
        crate::error::messages::returns::HANDLER_TOO_LONG,
    )?;
    let reviewed_by = normalize_required_text(
        reviewed_by,
        crate::error::messages::returns::RETURNS_NORMALIZE_REQUIRED_TEXT,
        ACTOR_MAX_LEN,
        crate::error::messages::returns::VALIDATE_ACTOR_PAIR_NORMALIZE_REQUIRED_TEXT,
    )?;

    if handled_by == reviewed_by {
        return Err(Error::from(crate::error::messages::returns::VALIDATE_ACTOR_PAIR_HANDLER_DISALLOWED));
    }
    Ok((handled_by, reviewed_by))
}

// 校验退款原事实二选一。
// 规则（数据模型 §6.11）：退款必须指向「原回款」或「原应收」之一。
// 二选一成立返回 `Ok(())`。
// `original_receipt_id` 为原回款；`original_receivable_entry_id` 为原应收分录。
// 同时或均未提供时返回错误。
pub(crate) fn validate_original_target<T, U>(
    original_receipt_id: &Option<T>,
    original_receivable_entry_id: &Option<U>,
) -> Result<()> {
    validate_exclusive_target(
        original_receipt_id,
        original_receivable_entry_id,
        REFUND_RECEIVABLE_ALSO_SET,
        REFUND_RECEIVABLE_SOURCE_REQUIRED,
    )
}

// 校验两类原事实引用必须且只能选其一（文案由调用方保持原语义）。
// 恰选其一时返回 `Ok(())`。
// `first` 为第一类原事实引用；`second` 为第二类原事实引用。
// `both_message` 为同时提供时的错误说明；`neither_message` 为均未提供时的错误说明。
// 同时或均未提供时按调用方文案返回错误。
pub(crate) fn validate_exclusive_target<T, U>(
    first: &Option<T>,
    second: &Option<U>,
    both_message: &str,
    neither_message: &str,
) -> Result<()> {
    match (first.is_some(), second.is_some()) {
        (true, true) => Err(Error::from(both_message)),
        (false, false) => Err(Error::from(neither_message)),
        _ => Ok(()),
    }
}

// 校验纠错金额为正数（零与负数均拒绝，文案由调用方保持原语义）。
// 金额为正时返回成功。
// `amount` 为待校验金额；`message` 为非正数时的错误说明。
// 金额为零或负数时按 `message` 返回 `LogicError`。
pub(crate) fn ensure_positive_amount(amount: Amount, message: &str) -> Result<()> {
    if amount.to_decimal().is_sign_negative() || amount.to_decimal().is_zero() {
        return Err(Error::from(message));
    }
    Ok(())
}

// 规范化创建人标识（trim/非空/长度，规则与文案四单据一致）。
// 返回去掉首尾空白后的创建人标识。
// `created_by` 为创建人标识。
// 空白或超过 `CREATOR_ID_MAX_LEN` 时返回 `LogicError`。
pub(crate) fn normalize_created_by(created_by: impl Into<String>) -> Result<String> {
    normalize_required_text(
        created_by.into(),
        crate::error::messages::returns::CREATE_REQUIRED,
        CREATOR_ID_MAX_LEN,
        crate::error::messages::returns::CREATE_TOO_LONG,
    )
}

// 递增审批提交版本（checked add，溢出文案四单据一致）。
// 返回 `current + 1`。
// `current` 为当前审批提交版本。
// `current` 为 `u32::MAX` 时返回 `LogicError`。
pub(crate) fn next_approval_version(current: u32) -> Result<u32> {
    current
        .checked_add(1)
        .ok_or_else(|| Error::from(crate::error::messages::returns::APPROVAL_SUBMISSION_REVISION_OVERFLOW))
}

// 校验单据仍是从未提交审批的初始草稿（文案由调用方保持原语义）。
// 草稿且版本为 0 时返回成功。
// `is_draft` 为当前是否为草稿，`version` 为当前审批提交版本，`message` 为不满足时的错误说明。
// 非草稿或 `version` 不是 0 时按 `message` 返回 `LogicError`。
pub(crate) fn ensure_initial_approval(is_draft: bool, version: u32, message: &str) -> Result<()> {
    if !is_draft || version != 0 {
        return Err(Error::from(message));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }

    #[test]
    fn exclusive_target_keeps_caller_messages() {
        assert!(validate_exclusive_target(&Some(1), &None::<i32>, "同时", "均无").is_ok());
        assert!(validate_exclusive_target(&None::<i32>, &Some(2), "同时", "均无").is_ok());
        assert_eq!(
            validate_exclusive_target(&Some(1), &Some(2), "同时", "均无").unwrap_err().to_string(),
            "同时"
        );
        assert_eq!(
            validate_exclusive_target(&None::<i32>, &None::<i32>, "同时", "均无").unwrap_err().to_string(),
            "均无"
        );
        assert!(validate_original_target(&Some(1), &None::<i32>).is_ok());
    }

    #[test]
    fn positive_amount_rejects_zero_and_negative() {
        assert!(ensure_positive_amount(amount("0.01"), "必须为正数").is_ok());
        assert!(ensure_positive_amount(amount("0.00"), "必须为正数").is_err());
        assert!(ensure_positive_amount(amount("-1.00"), "必须为正数").is_err());
    }

    #[test]
    fn created_by_and_approval_version_helpers() {
        assert_eq!(normalize_created_by(" creator-1 ").unwrap(), "creator-1");
        assert!(normalize_created_by("   ").is_err());

        assert_eq!(next_approval_version(0).unwrap(), 1);
        assert!(next_approval_version(u32::MAX).is_err());

        assert!(ensure_initial_approval(true, 0, "已提交").is_ok());
        assert!(ensure_initial_approval(false, 0, "已提交").is_err());
        assert!(ensure_initial_approval(true, 1, "已提交").is_err());
    }
}

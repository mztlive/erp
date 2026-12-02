//! 选品会话：不编号、不进经营账本。

use std::fmt;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{SalesSelectionBookletId, SalesSelectionDisplayItemId, SalesSelectionSessionId};
use erp_core::money::Amount;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::limits::{QUANTITY_MAX, QUANTITY_MIN};

/// 会话内一项选择。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionChoice {
    /// 本册陈列项身份。
    pub display_item_id: SalesSelectionDisplayItemId,
    /// 按份采购的份数。
    pub quantity: Option<u32>,
}

/// 选品会话。
#[derive(Serialize, Deserialize, Clone, Entity, PartialEq, Eq)]
pub struct SalesSelectionSession {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 所属选品册。
    pub booklet_id: SalesSelectionBookletId,
    /// 会话版本，成功保存后递增。
    pub session_version: u64,
    /// 当前选择。
    pub choices: Vec<SessionChoice>,
    /// 提交后冻结。
    pub frozen: bool,
}

impl fmt::Debug for SalesSelectionSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SalesSelectionSession")
            .field("id", &self.base.id)
            .field("session_version", &self.session_version)
            .field("frozen", &self.frozen)
            .finish_non_exhaustive()
    }
}

impl SalesSelectionSession {
    /// 受理首次发布时为选品册创建版本为 1 的空选择会话。
    /// 返回版本为 1 的空会话。
    ///
    /// 输入约定：
    /// - `id`：会话身份
    /// - `booklet_id`：选品册
    pub fn new(id: SalesSelectionSessionId, booklet_id: SalesSelectionBookletId) -> Self {
        Self {
            base: BaseModel::new(id.to_string()),
            booklet_id,
            session_version: 1,
            choices: Vec::new(),
            frozen: false,
        }
    }

    /// 保存完整选择集合。
    /// 成功后递增版本并替换选择。
    /// 版本冲突、冻结、重复项、非法份数或不属于本册的项使整次失败。
    ///
    /// 输入约定：
    /// - `expected_version`：预期会话版本
    /// - `choices`：完整选择
    /// - `allowed_ids`：本册允许选择的陈列项
    pub fn save(
        &mut self,
        expected_version: u64,
        choices: Vec<SessionChoice>,
        allowed_ids: &[SalesSelectionDisplayItemId],
    ) -> Result<()> {
        self.ensure_writable(expected_version)?;
        self.choices = normalize_choices(choices, allowed_ids)?;
        self.session_version = self.session_version.saturating_add(1);
        Ok(())
    }

    /// 提交前校验版本并冻结。
    /// 结果：冻结会话。
    /// 版本冲突、已冻结或未选任何项时拒绝。
    ///
    /// 输入约定：
    /// - `expected_version`：确认清单上的会话版本
    pub fn freeze_for_submit(&mut self, expected_version: u64) -> Result<()> {
        self.ensure_writable(expected_version)?;
        if self.choices.is_empty() {
            return Err(Error::from(crate::error::messages::sales_selection::SUBMISSION_DISALLOWED));
        }
        self.frozen = true;
        Ok(())
    }

    /// 按份采购重算金额合计。
    /// 结果：返回按份采购合计。
    /// 缺份数、缺售价或溢出时拒绝。
    ///
    /// 输入约定：
    /// - `price_of`：由陈列项身份取售价
    pub fn quantity_total<F>(&self, mut price_of: F) -> Result<Amount>
    where
        F: FnMut(&SalesSelectionDisplayItemId) -> Option<Amount>,
    {
        let mut total = Amount::zero();
        for choice in &self.choices {
            let quantity = choice
                .quantity
                .ok_or_else(|| Error::from(crate::error::messages::sales_selection::PROCUREMENT_REQUIRED))?;
            let price = price_of(&choice.display_item_id).ok_or_else(|| {
                Error::from(crate::error::messages::sales_selection::BUILD_PROPOSAL_LINES_SELECTION_INVALID)
            })?;
            total = super::pricing::try_add(total, super::pricing::try_mul_u32(price, quantity)?)?;
        }
        Ok(total)
    }

    // 校验可写且版本匹配。
    // 结果：通过时允许写入。
    // 已冻结或版本冲突时拒绝。
    //
    // 输入约定：
    // - `expected_version`：预期版本
    fn ensure_writable(&self, expected_version: u64) -> Result<()> {
        if self.frozen {
            return Err(Error::from(
                crate::error::messages::sales_selection::SELECTION_SUBMISSION_ALREADY_SUBMITTED,
            ));
        }
        if self.session_version != expected_version {
            return Err(Error::from(crate::error::messages::sales_selection::SELECTION_UPDATE_INVALID));
        }
        Ok(())
    }
}

/// 规范化完整选择集合。
/// 返回通过校验的选择。重复项整次拒绝，不会合并。
/// 重复、越权或份数非法时整次失败。
///
/// 输入约定：
/// - `choices`：原始选择
/// - `allowed_ids`：允许的陈列项
pub fn normalize_choices(
    choices: Vec<SessionChoice>,
    allowed_ids: &[SalesSelectionDisplayItemId],
) -> Result<Vec<SessionChoice>> {
    let allowed: std::collections::BTreeSet<&str> = allowed_ids.iter().map(|id| id.as_ref()).collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut normalized = Vec::with_capacity(choices.len());
    for choice in choices {
        let id = choice.display_item_id.as_ref();
        if !allowed.contains(id) {
            return Err(Error::from(
                crate::error::messages::sales_selection::SELECTION_SELECTION_BOOKLET_RESTRICTED,
            ));
        }
        if !seen.insert(id.to_string()) {
            return Err(Error::from(crate::error::messages::sales_selection::SELECTION_DISALLOWED));
        }
        normalized.push(SessionChoice {
            display_item_id: choice.display_item_id,
            quantity: Some(normalize_quantity(choice.quantity)?),
        });
    }
    Ok(normalized)
}

// 校验按份采购份数。
// 结果：返回 1–100000。
// 缺份数或超出范围时拒绝。
//
// 输入约定：
// - `quantity`：请求份数
fn normalize_quantity(quantity: Option<u32>) -> Result<u32> {
    let quantity =
        quantity.ok_or_else(|| Error::from(crate::error::messages::sales_selection::PROCUREMENT_REQUIRED))?;
    if !(QUANTITY_MIN..=QUANTITY_MAX).contains(&quantity) {
        return Err(Error::from(crate::error::messages::sales_selection::CONTAINS_QUANTITY_INVALID));
    }
    Ok(quantity)
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{SalesSelectionBookletId, SalesSelectionDisplayItemId, SalesSelectionSessionId};

    use super::{SalesSelectionSession, SessionChoice, normalize_choices};

    #[test]
    fn by_quantity_rejects_duplicate_and_invalid_quantities() {
        let id = SalesSelectionDisplayItemId::new("d1");
        let choice = SessionChoice { display_item_id: id.clone(), quantity: Some(2) };
        let error = normalize_choices(vec![choice.clone(), choice], std::slice::from_ref(&id)).unwrap_err();
        assert!(error.to_string().contains("重复"));

        assert!(
            normalize_choices(
                vec![SessionChoice { display_item_id: id.clone(), quantity: None }],
                std::slice::from_ref(&id),
            )
            .is_err()
        );
        assert!(
            normalize_choices(
                vec![SessionChoice { display_item_id: id.clone(), quantity: Some(0) }],
                std::slice::from_ref(&id),
            )
            .is_err()
        );
        assert!(
            normalize_choices(
                vec![SessionChoice { display_item_id: id.clone(), quantity: Some(100_001) }],
                &[id],
            )
            .is_err()
        );
    }

    #[test]
    fn save_updates_version_and_computes_quantity_total() {
        let mut session = SalesSelectionSession::new(
            SalesSelectionSessionId::new("s1"),
            SalesSelectionBookletId::new("book-1"),
        );
        let item = SalesSelectionDisplayItemId::new("d1");
        session
            .save(
                1,
                vec![SessionChoice { display_item_id: item.clone(), quantity: Some(3) }],
                std::slice::from_ref(&item),
            )
            .unwrap();
        assert_eq!(session.session_version, 2);
        assert_eq!(
            session.quantity_total(|_| Some("12.50".parse().unwrap())).unwrap(),
            "37.50".parse().unwrap()
        );
    }

    #[test]
    fn legacy_session_with_removed_fields_deserializes() {
        let session = SalesSelectionSession::new(
            SalesSelectionSessionId::new("s1"),
            SalesSelectionBookletId::new("book-1"),
        );

        let mut json = serde_json::to_value(session).unwrap();
        let object = json.as_object_mut().unwrap();
        object.insert("participant_id".into(), serde_json::Value::String(String::new()));
        object.insert("voucher_code_hash".into(), serde_json::Value::Null);
        object.insert("voucher_code_ciphertext".into(), serde_json::Value::Null);
        object.insert("proposal_id".into(), serde_json::Value::Null);
        object.insert("recipient".into(), serde_json::Value::Null);

        let restored: SalesSelectionSession = serde_json::from_value(json).unwrap();
        assert_eq!(restored.base.id, "s1");
        assert_eq!(restored.session_version, 1);
    }
}

//! 既有人员范围记录的存储兼容，仅在实体读取和交付边界使用。

use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{PersonScopeExpression, PersonScopeTerm, ScopeTargetMode};
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LegacyScopeRules {
    pub(super) additive: bool,
    history_read: bool,
    condition: Option<Vec<PersonScopeTerm>>,
}

impl LegacyScopeRules {
    pub(super) fn read_limit(
        &self,
        branches: &[Vec<PersonScopeTerm>],
        allows_history: bool,
    ) -> Result<Option<Vec<PersonScopeTerm>>> {
        if self.additive
            || (allows_history && !self.history_read && (branches.len() != 1 || self.condition.is_some()))
        {
            return Err(crate::error::messages::access_control::legacy_scope_invalid());
        }
        Ok(if allows_history && !self.history_read {
            branches.first().cloned()
        } else {
            self.condition.clone()
        })
    }
}

// 新格式与旧格式分别严格解码，避免未知字段被当作旧版许可丢弃。
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredExpression {
    Current(PersonScopeExpression),
    Legacy(LegacyExpression),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyExpression {
    #[serde(default)]
    additive: bool,
    history_read: bool,
    alternatives: Vec<Vec<PersonScopeTerm>>,
    condition: Option<Vec<PersonScopeTerm>>,
}

pub(super) fn deserialize<'de, D>(input: D) -> std::result::Result<PersonScopeExpression, D::Error>
where
    D: Deserializer<'de>,
{
    match StoredExpression::deserialize(input)? {
        StoredExpression::Current(expression) => Ok(expression),
        StoredExpression::Legacy(LegacyExpression { additive, history_read, alternatives, condition }) => {
            let unsupported_target = alternatives
                .iter()
                .flatten()
                .any(|term| term.target_mode == Some(ScopeTargetMode::ManagedOrgs));
            let legacy = (!additive || history_read || condition.is_some() || unsupported_target)
                .then_some(LegacyScopeRules { additive, history_read, condition });
            Ok(PersonScopeExpression { alternatives, legacy })
        },
    }
}

// 完整旧规则可往返存储，并供管理员在原位置核对。等价的旧附加授权采用当前形态。
pub(super) fn serialize<S>(
    expression: &PersonScopeExpression,
    output: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let Some(legacy) = &expression.legacy else {
        return expression.serialize(output);
    };

    let mut map = output.serialize_map(Some(4))?;
    map.serialize_entry("alternatives", &expression.alternatives)?;
    map.serialize_entry("additive", &legacy.additive)?;
    map.serialize_entry("history_read", &legacy.history_read)?;
    map.serialize_entry("condition", &legacy.condition)?;
    map.end()
}

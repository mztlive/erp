//! 原动作重放结果：canonical inbox 引用加上不透明业务事实键。

use erp_core::{Error, Result};

use super::CanonicalEvidenceReference;

/// 原动作重放结果：canonical inbox 引用加上不透明业务事实键。
///
/// 事实键可含 `|` 等 inbox 约定分隔符，因此不得作为证据 ID 解析，也不得
/// 作为 [`super::EvidenceReferenceSet`] 成员编码。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayOriginalReference {
    inbox: CanonicalEvidenceReference,
    business_fact_key: String,
}

impl ReplayOriginalReference {
    /// 由入站消息身份与已规范化业务事实键构造重放引用。
    ///
    /// 事实键只去首尾空白，不按证据 ID 解析；inbox 段由[`CanonicalEvidenceReference::verified`] 编码为
    /// `inbox_message:id:vN:requeued`。
    ///
    /// 返回 inbox canonical 与事实键分离持有的重放引用。inbox 身份非法或事实键为空时返回领域校验错误。
    ///
    /// `business_fact_key` 不透明业务事实键，允许含 `|`。
    pub fn new(inbox_id: &str, version: u64, business_fact_key: &str) -> Result<Self> {
        let inbox =
            CanonicalEvidenceReference::verified("inbox_message", inbox_id, Some(version), "requeued")?;
        Self::from_parts(inbox, business_fact_key)
    }

    /// 解析重放引用的持久化形态。
    ///
    /// 使用 `split_once(";business_fact_key:")`，事实键可含 `|`、额外 `;` 或 `:`。
    ///
    /// 返回 inbox canonical 与完整事实键。缺少固定分隔、inbox grammar 非法或事实键为空时返回领域校验错误。
    pub fn parse(value: &str) -> Result<Self> {
        let value = value.trim();
        let (inbox, business_fact_key) = value
            .split_once(";business_fact_key:")
            .ok_or_else(|| Error::from(crate::error::messages::integration_ops::RECORD_HANDLE_MISSING))?;
        Self::from_parts(CanonicalEvidenceReference::parse_stored(inbox)?, business_fact_key)
    }

    /// 返回 inbox canonical 引用。
    ///
    /// 只读；不重新编码事实键。
    ///
    /// 返回 `inbox_message:id:vN:requeued` 对应的值对象。
    pub fn inbox(&self) -> &CanonicalEvidenceReference {
        &self.inbox
    }

    /// 返回不透明业务事实键。
    ///
    /// 不得把返回值当作证据 ID 再解析。
    ///
    /// 返回构造时冻结的事实键，含 `|` 等原字符。
    pub fn business_fact_key(&self) -> &str {
        &self.business_fact_key
    }

    /// 消费并返回可写入业务结果引用的编码。
    ///
    /// 不把整串交给 [`super::EvidenceReferenceSet`]；事实键保持原文。
    ///
    /// 返回 `{inbox};business_fact_key:{key}`。
    pub fn into_wire(self) -> String {
        format!("{};business_fact_key:{}", self.inbox, self.business_fact_key)
    }

    // 由已解析 inbox 与原文事实键组装重放引用。
    //
    // 不把事实键按证据 ID 解析。
    //
    // 事实键为空时返回领域校验错误。
    //
    // `inbox` 为已校验的 inbox canonical。
    fn from_parts(inbox: CanonicalEvidenceReference, business_fact_key: &str) -> Result<Self> {
        let business_fact_key = business_fact_key.trim();
        if business_fact_key.is_empty() {
            return Err(Error::from(crate::error::messages::integration_ops::KEY_REQUIRED));
        }
        Ok(Self { inbox, business_fact_key: business_fact_key.to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::{CanonicalEvidenceReference, ReplayOriginalReference};

    #[test]
    fn replay_original_preserves_pipe_bearing_fact_key_without_set_encoding() {
        const KEY: &str = "mall-1|PAYMENT_SUCCEEDED|SO-2026-001|v3";
        assert!(
            CanonicalEvidenceReference::parse_stored(&format!("business_fact_key:{KEY}")).is_err(),
            "含 | 的事实键不得当作证据 ID"
        );
        assert!(
            CanonicalEvidenceReference::verified("inbox_message", KEY, Some(1), "requeued").is_err(),
            "含 | 的事实键不得走 parse_id"
        );

        let replay = ReplayOriginalReference::new("msg-1", 2, &format!(" {KEY} ")).unwrap();
        assert_eq!(replay.inbox().to_string(), "inbox_message:msg-1:v2:requeued");
        assert_eq!(replay.business_fact_key(), KEY);
        let wire = replay.into_wire();
        assert_eq!(wire, format!("inbox_message:msg-1:v2:requeued;business_fact_key:{KEY}"));

        let parsed = ReplayOriginalReference::parse(&wire).unwrap();
        assert_eq!(parsed.business_fact_key(), KEY);
        assert_eq!(parsed.inbox().id(), "msg-1");
        assert_eq!(parsed.inbox().version(), Some(2));

        assert!(ReplayOriginalReference::parse("inbox_message:msg-1:v2:requeued").is_err());
        assert!(ReplayOriginalReference::new("msg-1", 2, "  ").is_err());
    }

    #[test]
    fn construction_and_parsing_share_fact_key_normalization_and_rejection() {
        for key in ["  fact-1  ", "a|b;c:d;business_fact_key:e"] {
            let reference = ReplayOriginalReference::new("msg-1", 2, key).unwrap();
            let expected = reference.clone();
            let parsed = ReplayOriginalReference::parse(&reference.into_wire()).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(parsed.business_fact_key(), key.trim());
        }

        for key in ["", " \t "] {
            assert_eq!(
                ReplayOriginalReference::new("msg-1", 2, key).unwrap_err().to_string(),
                "业务事实键不能为空"
            );
            assert_eq!(
                ReplayOriginalReference::parse(&format!(
                    "inbox_message:msg-1:v2:requeued;business_fact_key:{key}"
                ))
                .unwrap_err()
                .to_string(),
                "业务事实键不能为空"
            );
        }
    }

    #[test]
    fn construction_checks_inbox_before_empty_fact_key() {
        let error = ReplayOriginalReference::new("invalid|id", 2, " ").unwrap_err();
        assert_eq!(error.to_string(), "证据引用格式无效，请重新选择有效证据");
    }
}

//! 主体事实、敏感令牌与资质附件的消费方端口。

/// 资质附件存在性与敏感级别的消费方端口。
mod file_asset {
    use async_trait::async_trait;
    use erp_core::ids::FileAssetId;
    use persistence_core::Executor;

    use crate::error::Result;

    /// 资质附件的最小文件事实。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FileAssetFact {
        /// 文件资产稳定 ID。
        pub id: String,
        /// 敏感级别稳定代码。
        pub sensitivity_class: String,
    }

    /// 供应商读取资质附件存在性的消费方端口。
    ///
    /// 文件资产实体与集合仍由 `erp-support` 拥有。
    #[async_trait]
    pub trait FileAssetFactsPort: Send + Sync {
        /// 按文件 ID 读取未删除附件事实。
        /// 附件不存在或已删除时返回 `None`。
        /// 文件资产查询失败时返回仓储或映射错误。
        async fn find_by_id(
            &self,
            attachment_id: &FileAssetId,
            executor: &mut dyn Executor,
        ) -> Result<Option<FileAssetFact>>;
    }

    /// Empty attachment lookup used by isolated supplier unit tests.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct EmptyFileAssetFacts;

    #[async_trait]
    impl FileAssetFactsPort for EmptyFileAssetFacts {
        async fn find_by_id(
            &self,
            _attachment_id: &FileAssetId,
            _executor: &mut dyn Executor,
        ) -> Result<Option<FileAssetFact>> {
            Ok(None)
        }
    }
}
mod party;
/// 主体持有的敏感字段揭示令牌消费方端口。
mod sensitive {
    use crate::error::Result;

    /// 敏感字段种类快照；与主体 `SensitiveFieldKind` 稳定代码对齐。
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SensitiveFieldKindFact {
        /// 联系人手机号。
        ContactMobile,
        /// 履约地址。
        Address,
        /// 银行账号。
        BankAccountNumber,
    }

    /// 签发短时揭示令牌的消费方端口。
    ///
    /// 编解码与密钥留在 `erp-party`；供应商只提交字段种类、事实行与供应商 ID。
    pub trait SensitiveTokenPort: Send + Sync {
        /// 签发受字段、事实行和供应商约束的短时令牌。
        /// 成功时返回令牌字符串。
        /// 令牌序列化或签名失败时返回内部错误。
        fn issue_reveal_token(
            &self,
            kind: SensitiveFieldKindFact,
            record_id: &str,
            supplier_id: &str,
            expires_at: u64,
        ) -> Result<String>;
    }

    /// Empty token issuer used when详情不签发揭示令牌。
    #[derive(Debug, Default, Clone, Copy)]
    pub struct EmptySensitiveTokens;

    impl SensitiveTokenPort for EmptySensitiveTokens {
        fn issue_reveal_token(
            &self,
            _kind: SensitiveFieldKindFact,
            _record_id: &str,
            _supplier_id: &str,
            _expires_at: u64,
        ) -> Result<String> {
            Err(crate::error::messages::ports::configuration_field_not_configured())
        }
    }
}

pub use file_asset::{EmptyFileAssetFacts, FileAssetFact, FileAssetFactsPort};
pub use party::{
    AddressTypeFact, EffectiveRecordStatusFact, EmptyPartyFacts, PartyAddressFact, PartyBankAccountFact,
    PartyContactFact, PartyFactsPort, PartyListFact, PartyRevisionFact, PartyStatusFact, PartyTaxProfileFact,
    select_current_default,
};
pub use sensitive::{EmptySensitiveTokens, SensitiveFieldKindFact, SensitiveTokenPort};

pub use crate::authorization::CompiledScope as SupplierResolvedScope;

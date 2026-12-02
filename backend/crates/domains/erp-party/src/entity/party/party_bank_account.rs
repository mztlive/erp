//! `party_bank_account`：银行账户（数据模型 §6.2，P1 §2.1 敏感字段）。
//!
//! 账号是低熵敏感值（§4.5.5）：实体不保存明文，只保存
//! `account_number_ciphertext`（P3 加密填充）与 `account_number_query_hmac`
//! （带密钥 HMAC 查询指纹）；明文字段只出现在创建入参
//! [`PartyBankAccountData`] 中。查询与重复校验只能使用 keyed HMAC，
//! 不得回退为明文或裸哈希（§6.2）。

use std::fmt;

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::time::BusinessDate;
use erp_core::field_update::FieldUpdate;
pub use erp_core::ids::{PartyBankAccountId, PartyId};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::sensitive::{hmac_sha256_hex, normalize_account_number};
use super::status::EffectiveRecordStatus;

/// 账户编号最大长度。
const BANK_ACCOUNT_NO_MAX_LEN: usize = 64;
/// 户名最大长度。
const ACCOUNT_NAME_MAX_LEN: usize = 200;
/// 银行名称最大长度。
const BANK_NAME_MAX_LEN: usize = 128;
/// 支行名称最大长度。
const BANK_BRANCH_NAME_MAX_LEN: usize = 128;
/// 账号明文最大长度。
const ACCOUNT_NUMBER_MAX_LEN: usize = 64;

/// 银行账户创建数据（不含系统字段）。
///
/// `account_number` 为账号明文，仅用于指纹计算与后续加密，实体不保留明文。
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartyBankAccountData {
    /// ERP 内部稳定账户编号（全局唯一，创建后不可修改）。
    pub bank_account_no: String,
    /// 所属企业主体 ID。
    pub party_id: PartyId,
    /// 户名。
    pub account_name: String,
    /// 银行名称。
    pub bank_name: String,
    /// 支行名称。
    pub bank_branch_name: Option<String>,
    /// 银行联行号；历史资料未维护时为空。
    #[serde(default)]
    pub bank_routing_number: Option<String>,
    /// 账号（明文入参；敏感值，§4.5.5）。
    pub account_number: String,
    /// 生效开始日期。
    pub valid_from: BusinessDate,
    /// 生效结束日期；`None` 表示长期有效。
    pub valid_to: Option<BusinessDate>,
    /// 是否为当前默认账户。
    pub is_default: bool,
    /// 启停状态。
    pub status: EffectiveRecordStatus,
}

/// 银行账户更新数据。
///
/// 账户内容按有效期事实追加/结束维护（W03：新增与修改仅财务），
/// 原地更新只允许切换启停状态、结束有效期与调整默认标记。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartyBankAccountUpdate {
    /// 启停状态；`None` 表示不修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<EffectiveRecordStatus>,
    /// 生效结束日期更新意图（`Set` 时校验晚于 `valid_from`）。
    #[serde(default, skip_serializing_if = "FieldUpdate::is_unchanged")]
    pub valid_to: FieldUpdate<BusinessDate>,
    /// 默认标记；`None` 表示不修改。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
}

/// 银行账户实体（§6.2；账号密文 + 带密钥 HMAC 查询指纹，P1 §2.1）。
///
/// 自定义 `Debug`：账号密文与指纹字段不进入任何输出，明文永不入库。
#[derive(Serialize, Deserialize, Clone, Entity)]
pub struct PartyBankAccount {
    #[serde(flatten)]
    pub base: BaseModel,
    /// ERP 内部稳定账户编号。
    pub bank_account_no: String,
    /// 所属企业主体 ID。
    pub party_id: PartyId,
    /// 户名。
    pub account_name: String,
    /// 银行名称。
    pub bank_name: String,
    /// 支行名称。
    pub bank_branch_name: Option<String>,
    /// 银行联行号；历史资料未维护时为空。
    #[serde(default)]
    pub bank_routing_number: Option<String>,
    /// 账号密文（数据库加密列；P3 按密钥体系填充，P1 定义字段与校验）。
    pub account_number_ciphertext: String,
    /// 规范化账号的带密钥 HMAC 查询指纹（低熵值精确查询，禁止裸摘要）。
    pub account_number_query_hmac: String,
    /// 账号末四位，仅用于生成不可逆的列表掩码；历史记录缺省为空。
    #[serde(default)]
    pub account_number_last4: String,
    /// 生效开始日期。
    pub valid_from: BusinessDate,
    /// 生效结束日期。
    pub valid_to: Option<BusinessDate>,
    /// 启停状态。
    pub status: EffectiveRecordStatus,
    /// 是否为当前默认账户（同一主体同一时点最多一个默认有效账户，
    /// 跨行约束由 P3 事务校验，§6.2）。
    pub is_default: bool,
    /// 创建人。
    pub created_by: String,
    /// 最后更新人。
    pub updated_by: String,
}

impl fmt::Debug for PartyBankAccount {
    // 格式化银行账户调试信息时隐藏密文和查询指纹，避免账户数据随日志输出。
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PartyBankAccount")
            .field("base", &self.base)
            .field("bank_account_no", &self.bank_account_no)
            .field("party_id", &self.party_id)
            .field("account_name", &self.account_name)
            .field("bank_name", &self.bank_name)
            .field("bank_branch_name", &self.bank_branch_name)
            .field("bank_routing_number", &self.bank_routing_number)
            .field("account_number", &"[REDACTED]")
            .field("valid_from", &self.valid_from)
            .field("valid_to", &self.valid_to)
            .field("status", &self.status)
            .field("is_default", &self.is_default)
            .field("created_by", &self.created_by)
            .field("updated_by", &self.updated_by)
            .finish()
    }
}

impl fmt::Debug for PartyBankAccountData {
    // 在录入数据的调试输出中遮蔽账号明文，降低排查问题时记录敏感内容的风险。
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PartyBankAccountData")
            .field("bank_account_no", &self.bank_account_no)
            .field("party_id", &self.party_id)
            .field("account_name", &self.account_name)
            .field("bank_name", &self.bank_name)
            .field("bank_branch_name", &self.bank_branch_name)
            .field("bank_routing_number", &self.bank_routing_number)
            .field("account_number", &"[REDACTED]")
            .field("valid_from", &self.valid_from)
            .field("valid_to", &self.valid_to)
            .field("status", &self.status)
            .field("is_default", &self.is_default)
            .finish()
    }
}

impl PartyBankAccount {
    /// 先按账号匹配规则去掉分隔符，再生成带密钥的查询指纹，供同一主体的账户查重和定位使用。
    ///
    /// 规范化规则：去首尾空白并移除空格、连字符与下划线后，以带密钥
    /// HMAC-SHA256 计算并输出 64 位小写 hex（§6.2：查询和重复校验只能
    /// 使用 keyed HMAC；换密钥后旧指纹全部失效）。
    ///
    /// # 参数
    /// * `plain` - 账号明文
    /// * `key` - 查询密钥
    ///
    /// 返回指纹字符串。
    pub fn account_number_fingerprint(plain: &str, key: &[u8]) -> String {
        hmac_sha256_hex(key, normalize_account_number(plain).as_bytes())
    }

    /// 根据开户资料构造账户及账号查询指纹，供新开户档案写入；明文账号由调用方另行加密。
    ///
    /// 完成编号、户名、银行名称的必填校验与文本规范化，账号明文
    /// 校验非空与长度；以 `fingerprint_key` 从明文账号生成查询指纹，
    /// 密文字段留空由 P3 加密填充；强制 `valid_to` 晚于 `valid_from`。
    ///
    /// # 参数
    /// * `id` - 实体主键（`erp_core::ids::PartyBankAccountId`）
    /// * `data` - 创建数据（含账号明文）
    /// * `fingerprint_key` - 查询指纹密钥
    /// * `created_by` - 创建人（账号或系统身份）
    ///
    /// 返回新建的银行账户实体。
    ///
    /// 当必填字段为空/超长、账号为空/超长或生效区间倒挂时返回错误。
    pub fn new(
        id: PartyBankAccountId,
        data: PartyBankAccountData,
        fingerprint_key: &[u8],
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let bank_account_no = normalize_required_text(
            data.bank_account_no,
            crate::error::messages::party::ACCOUNT_NUMBER_REQUIRED,
            BANK_ACCOUNT_NO_MAX_LEN,
            crate::error::messages::party::ACCOUNT_NUMBER_TOO_LONG,
        )?;
        let account_name = normalize_required_text(
            data.account_name,
            crate::error::messages::party::NEW_NORMALIZE_REQUIRED_TEXT,
            ACCOUNT_NAME_MAX_LEN,
            crate::error::messages::party::PARTY_BANK_ACCOUNT_NORMALIZE_REQUIRED_TEXT,
        )?;
        let bank_name = normalize_required_text(
            data.bank_name,
            crate::error::messages::party::PARTY_NAME_REQUIRED,
            BANK_NAME_MAX_LEN,
            crate::error::messages::party::PARTY_NAME_TOO_LONG,
        )?;
        let bank_branch_name =
            normalize_optional_text(data.bank_branch_name, "支行名称", BANK_BRANCH_NAME_MAX_LEN)?;

        let account_number = normalize_required_text(
            data.account_number,
            crate::error::messages::party::PARTY_NORMALIZE_REQUIRED_TEXT,
            ACCOUNT_NUMBER_MAX_LEN,
            crate::error::messages::party::ACCOUNT_NAME_TOO_LONG,
        )?;
        let normalized_account_number = normalize_account_number(&account_number);
        let account_number_last4 =
            normalized_account_number.chars().rev().take(4).collect::<String>().chars().rev().collect();
        let created_by = created_by.into();
        super::ensure_valid_window(data.valid_from, data.valid_to)?;

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            bank_account_no,
            party_id: data.party_id,
            account_name,
            bank_name,
            bank_branch_name,
            bank_routing_number: normalize_routing_number(data.bank_routing_number)?,
            account_number_ciphertext: String::new(),
            account_number_query_hmac: Self::account_number_fingerprint(&account_number, fingerprint_key),
            account_number_last4,
            valid_from: data.valid_from,
            valid_to: data.valid_to,
            status: data.status,
            is_default: data.is_default,
            updated_by: created_by.clone(),
            created_by,
        })
    }

    /// 修改账户资料前核对调用方看到的版本，避免覆盖已提交的更新。
    ///
    /// 冲突文案与主体 `ensure_version` 同源（见 [`super::ensure_base_version`]），
    /// Service 层只做错误类映射。
    ///
    /// # 参数
    /// * `expected` - 调用方持有的期望版本
    ///
    /// 版本一致返回 `Ok(())`。
    ///
    /// 版本不一致时返回版本冲突错误。
    pub fn ensure_version(&self, expected: u64) -> Result<()> {
        super::ensure_base_version(&self.base, expected)
    }

    /// 维护既有账户的启停、结束日及默认标记，保留开户资料和账号身份。
    ///
    /// 账户内容变更必须通过新的有效期事实行追加/结束（W03）；原地
    /// 更新只允许切换启停状态（固定状态机）、结束有效期与调整默认标记。
    ///
    /// # 参数
    /// * `updated_by` - 本次更新执行人
    ///
    /// 更新成功返回 `Ok(())`。
    ///
    /// 当状态迁移非法或 `valid_to` 不晚于 `valid_from` 时返回错误。
    pub fn update(&mut self, update: PartyBankAccountUpdate, updated_by: impl Into<String>) -> Result<()> {
        if let Some(to) = update.status {
            self.status.transition_to(to)?;
        }
        if let Some(valid_to) = update.valid_to.into_option() {
            super::ensure_valid_window(self.valid_from, Some(valid_to))?;
            self.valid_to = Some(valid_to);
        }
        if let Some(is_default) = update.is_default {
            self.is_default = is_default;
        }
        self.updated_by = updated_by.into();
        Ok(())
    }

    /// 维护账户联行号，不改变账户身份；保存后推进版本，付款任务须重新核验。
    ///
    /// # 参数
    /// * `value` - 联行号，空白清空。
    /// * `updated_by` - 当前维护人。
    ///
    /// 更新账户路由资料。
    ///
    /// 非十二位数字时拒绝。
    pub fn set_routing_number(&mut self, value: Option<String>, updated_by: impl Into<String>) -> Result<()> {
        self.bank_routing_number = normalize_routing_number(value)?;
        self.updated_by = updated_by.into();
        Ok(())
    }

    /// 判断账户是否处于启用状态，供选择有效银行账户的流程使用。有效期由调用方另行检查。
    ///
    /// 状态为 `Active` 时返回 `true`。
    pub fn is_active(&self) -> bool {
        self.status.is_active()
    }

    /// 从指定主体的当前有效账户中选出唯一默认收款账户，供资金流程冻结收款身份。
    ///
    /// 入参必须是仓储按业务日期过滤后的「当前有效」账户集合：有效期窗口、
    /// 启停状态与业务日期读取由 Repository 负责（`list_current_on`），本方法
    /// 只做默认标记的唯一性解析。零个默认返回 `Ok(None)`（未配置默认收款
    /// 账户），恰一个默认返回该账户引用，多个默认视为主数据损坏并失败关闭，
    /// 与旧 Service 手工过滤行为保持一致。
    ///
    /// # 参数
    /// * `accounts` - 同一主体在指定时点当前有效的银行账户事实集合
    ///
    /// 返回唯一默认账户引用；未配置默认账户时返回 `None`。
    ///
    /// 集合中存在多个默认账户（主数据损坏）时返回错误。
    ///
    /// # 约束
    /// 不读写数据库、不判断有效期与启停状态、不生成脱敏视图；日期读取、
    /// CAS 写入与错误到 API 的映射仍由 Repository／Service 负责。
    pub fn resolve_current_default(accounts: &[PartyBankAccount]) -> Result<Option<&PartyBankAccount>> {
        let mut defaults = accounts.iter().filter(|account| account.is_default);
        let found = defaults.next();
        if defaults.next().is_some() {
            return Err(Error::from(crate::error::messages::party::COLLECTION_ACCOUNT_INVALID));
        }
        Ok(found)
    }

    /// 核对页面确认时的收款账户 ID 和版本，供后续操作判断其是否仍能使用。
    ///
    /// 只做纯身份匹配：真实 ID 与版本同时相等才返回 `true`；任一漂移返回
    /// `false`，由 Service 映射为「请刷新并重新核对」的冲突结论。
    ///
    /// # 参数
    /// * `expected_id` - 页面提交时展示的收款账户 ID
    /// * `expected_version` - 页面提交时展示的收款账户版本
    ///
    /// 身份与版本均一致时返回 `true`；任一不一致时返回 `false`。
    ///
    /// 不执行 I/O；CAS 写入与冲突错误到 API 的映射仍由 Service 负责。
    pub fn matches_expected(&self, expected_id: &PartyBankAccountId, expected_version: u64) -> bool {
        self.base.id == expected_id.as_ref() && self.base.version == expected_version
    }
}

// 维护联行号时把空白视作未填写；录入值须为十二位数字，并保留参与路由匹配的前导零。
fn normalize_routing_number(value: Option<String>) -> Result<Option<String>> {
    let value = value.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());
    if value
        .as_ref()
        .is_some_and(|value| value.len() != 12 || !value.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err(Error::validation(
            "bank_routing_number",
            crate::error::messages::party::LINE_NO_REQUIRED,
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::BusinessDate;
    use erp_core::field_update::FieldUpdate;
    use erp_core::ids::{PartyBankAccountId, PartyId};

    use super::{PartyBankAccount, PartyBankAccountData, PartyBankAccountUpdate};
    use crate::entity::party::status::EffectiveRecordStatus;

    const KEY: &[u8] = b"test-fingerprint-key";

    fn bank_account_data() -> PartyBankAccountData {
        PartyBankAccountData {
            bank_account_no: " BA-2026-001 ".to_string(),
            party_id: PartyId::new("party-1"),
            account_name: " 上海示例科技有限公司 ".to_string(),
            bank_name: " 招商银行 ".to_string(),
            bank_branch_name: Some(" 上海分行 ".to_string()),
            bank_routing_number: None,
            account_number: " 6225-8802_1234 5678 ".to_string(),
            valid_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
            valid_to: Some(BusinessDate::from_ymd(2026, 12, 31).unwrap()),
            is_default: true,
            status: EffectiveRecordStatus::Active,
        }
    }

    #[test]
    fn routing_number_preserves_leading_zeroes_and_rejects_invalid_changes() {
        let mut data = bank_account_data();
        data.bank_routing_number = Some(" 001234567890 ".into());
        let mut account =
            PartyBankAccount::new(PartyBankAccountId::new("bank"), data, KEY, "creator").unwrap();
        assert_eq!(account.bank_routing_number.as_deref(), Some("001234567890"));

        let fingerprint = account.account_number_query_hmac.clone();
        for invalid in ["123", "12345678901A", "1234567890123", "１２３４５６７８９０１２"] {
            assert!(account.set_routing_number(Some(invalid.into()), "editor").is_err());
            assert_eq!(account.bank_routing_number.as_deref(), Some("001234567890"));
            assert_eq!(account.updated_by, "creator");
        }

        account.set_routing_number(Some("123456789012".into()), "editor").unwrap();
        assert_eq!(account.account_number_query_hmac, fingerprint);
        assert_eq!(account.updated_by, "editor");

        account.set_routing_number(Some(" ".into()), "editor").unwrap();
        assert_eq!(account.bank_routing_number, None);
    }

    #[test]
    fn legacy_bank_account_without_routing_number_remains_readable() {
        let account =
            PartyBankAccount::new(PartyBankAccountId::new("bank"), bank_account_data(), KEY, "creator")
                .unwrap();
        let mut json = serde_json::to_value(account).unwrap();
        json.as_object_mut().unwrap().remove("bank_routing_number");
        let account: PartyBankAccount = serde_json::from_value(json).unwrap();
        assert_eq!(account.bank_routing_number, None);

        let mut invalid = bank_account_data();
        invalid.bank_routing_number = Some("invalid".into());
        assert!(PartyBankAccount::new(PartyBankAccountId::new("bank"), invalid, KEY, "creator").is_err());
    }

    // 验证：编号/户名去空白，账号移除分隔符后生成指纹，实体不含明文。
    #[test]
    fn new_normalizes_and_fingerprints() {
        let account =
            PartyBankAccount::new(PartyBankAccountId::new("ba-1"), bank_account_data(), KEY, "admin-1")
                .unwrap();
        assert_eq!(account.bank_account_no, "BA-2026-001");
        assert_eq!(account.account_name, "上海示例科技有限公司");
        assert_eq!(account.bank_name, "招商银行");
        assert_eq!(account.bank_branch_name.as_deref(), Some("上海分行"));
        assert_eq!(
            account.account_number_query_hmac,
            PartyBankAccount::account_number_fingerprint("6225-8802_1234 5678", KEY)
        );
        assert_eq!(
            account.account_number_query_hmac,
            PartyBankAccount::account_number_fingerprint("6225880212345678", KEY),
            "分隔符不参与指纹"
        );
        assert!(account.account_number_ciphertext.is_empty(), "P3 加密填充");
        assert!(account.is_active());
        assert!(account.is_default);
    }

    // 验证：必填为空/超长、账号为空/超长、区间倒挂。
    #[test]
    fn new_rejects_invalid_inputs() {
        let blank_no = PartyBankAccountData { bank_account_no: "   ".to_string(), ..bank_account_data() };
        assert!(PartyBankAccount::new(PartyBankAccountId::new("b"), blank_no, KEY, "admin-1").is_err());

        let blank_number = PartyBankAccountData { account_number: "   ".to_string(), ..bank_account_data() };
        assert!(PartyBankAccount::new(PartyBankAccountId::new("b"), blank_number, KEY, "admin-1").is_err());

        let overlong_name = PartyBankAccountData { account_name: "x".repeat(201), ..bank_account_data() };
        assert!(PartyBankAccount::new(PartyBankAccountId::new("b"), overlong_name, KEY, "admin-1").is_err());

        let reversed = PartyBankAccountData {
            valid_to: Some(BusinessDate::from_ymd(2025, 12, 31).unwrap()),
            ..bank_account_data()
        };
        assert!(PartyBankAccount::new(PartyBankAccountId::new("b"), reversed, KEY, "admin-1").is_err());
    }

    // 状态机：启停切换经固定矩阵校验，非法目标被拒。
    #[test]
    fn status_transitions_are_validated() {
        let mut account =
            PartyBankAccount::new(PartyBankAccountId::new("ba-2"), bank_account_data(), KEY, "admin-1")
                .unwrap();
        account
            .update(
                PartyBankAccountUpdate {
                    status: Some(EffectiveRecordStatus::Disabled),
                    valid_to: FieldUpdate::Unchanged,
                    is_default: None,
                },
                "admin-2",
            )
            .unwrap();
        assert!(!account.is_active());

        account
            .update(
                PartyBankAccountUpdate {
                    status: Some(EffectiveRecordStatus::Active),
                    valid_to: FieldUpdate::Set(BusinessDate::from_ymd(2026, 6, 30).unwrap()),
                    is_default: Some(false),
                },
                "admin-3",
            )
            .unwrap();
        assert!(account.is_active());
        assert_eq!(account.valid_to, Some(BusinessDate::from_ymd(2026, 6, 30).unwrap()));
        assert!(!account.is_default);
        assert_eq!(account.updated_by, "admin-3");
    }

    // 敏感字段：Debug 与 Debug(Data) 均不泄漏账号明文与指纹。
    #[test]
    fn debug_never_leaks_plaintext() {
        let data = bank_account_data();
        let account =
            PartyBankAccount::new(PartyBankAccountId::new("ba-3"), data.clone(), KEY, "admin-1").unwrap();

        let debug_entity = format!("{account:?}");
        assert!(!debug_entity.contains("6225"));
        assert!(!debug_entity.contains("account_number_query_hmac"));
        assert!(!debug_entity.contains("account_number_ciphertext"));
        assert!(debug_entity.contains("[REDACTED]"));

        let debug_data = format!("{data:?}");
        assert!(!debug_data.contains("6225"));
        assert!(debug_data.contains("[REDACTED]"));
    }

    // 敏感字段：指纹稳定（同密钥同明文）且带密钥（换密钥指纹不同）。
    #[test]
    fn fingerprint_is_stable_and_keyed() {
        let a = PartyBankAccount::account_number_fingerprint("6225880212345678", b"key-a");
        let b = PartyBankAccount::account_number_fingerprint("6225880212345678", b"key-a");
        let c = PartyBankAccount::account_number_fingerprint("6225880212345678", b"key-b");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
        assert_ne!(a, "6225880212345678", "指纹不得等于明文");
    }

    // 实体 BSON 往返（密文与指纹保持原样，不出现明文）。
    #[test]
    fn entity_roundtrips_through_json() {
        let account =
            PartyBankAccount::new(PartyBankAccountId::new("ba-4"), bank_account_data(), KEY, "admin-1")
                .unwrap();
        let json = serde_json::to_string(&account).unwrap();
        let roundtrip: PartyBankAccount = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip.base, account.base);
        assert_eq!(roundtrip.account_number_query_hmac, account.account_number_query_hmac);
    }

    // 收款账户解析：无默认账户时返回 `Ok(None)`（含空集合与全部非默认两种形态）。
    #[test]
    fn resolve_current_default_returns_none_without_default() {
        let accounts = vec![
            PartyBankAccount::new(
                PartyBankAccountId::new("ba-5"),
                PartyBankAccountData {
                    bank_account_no: "BA-2026-002".to_string(),
                    is_default: false,
                    ..bank_account_data()
                },
                KEY,
                "admin-1",
            )
            .unwrap(),
            PartyBankAccount::new(
                PartyBankAccountId::new("ba-6"),
                PartyBankAccountData {
                    bank_account_no: "BA-2026-003".to_string(),
                    is_default: false,
                    ..bank_account_data()
                },
                KEY,
                "admin-1",
            )
            .unwrap(),
        ];
        assert!(PartyBankAccount::resolve_current_default(&[]).unwrap().is_none());
        assert!(PartyBankAccount::resolve_current_default(&accounts).unwrap().is_none());
    }

    // 收款账户解析：恰一个默认账户时返回该账户（与输入顺序无关）。
    #[test]
    fn resolve_current_default_returns_unique_default() {
        let default = PartyBankAccount::new(
            PartyBankAccountId::new("ba-7"),
            PartyBankAccountData {
                bank_account_no: "BA-2026-004".to_string(),
                is_default: true,
                ..bank_account_data()
            },
            KEY,
            "admin-1",
        )
        .unwrap();
        let accounts = vec![
            PartyBankAccount::new(
                PartyBankAccountId::new("ba-8"),
                PartyBankAccountData {
                    bank_account_no: "BA-2026-005".to_string(),
                    is_default: false,
                    ..bank_account_data()
                },
                KEY,
                "admin-1",
            )
            .unwrap(),
            default.clone(),
        ];
        let resolved = PartyBankAccount::resolve_current_default(&accounts).unwrap().expect("唯一默认账户");
        assert_eq!(resolved.base.id, default.base.id);
        assert!(resolved.is_default);
    }

    // 收款账户解析：多个默认账户（主数据损坏）必须失败关闭，禁止静默取首项。
    #[test]
    fn resolve_current_default_rejects_multiple_defaults() {
        let accounts = vec![
            PartyBankAccount::new(
                PartyBankAccountId::new("ba-9"),
                PartyBankAccountData {
                    bank_account_no: "BA-2026-006".to_string(),
                    is_default: true,
                    ..bank_account_data()
                },
                KEY,
                "admin-1",
            )
            .unwrap(),
            PartyBankAccount::new(
                PartyBankAccountId::new("ba-10"),
                PartyBankAccountData {
                    bank_account_no: "BA-2026-007".to_string(),
                    is_default: true,
                    ..bank_account_data()
                },
                KEY,
                "admin-1",
            )
            .unwrap(),
        ];
        assert!(PartyBankAccount::resolve_current_default(&accounts).is_err());
    }

    // expected 身份匹配：ID 与版本同时一致才通过，任一漂移必须拒绝。
    #[test]
    fn matches_expected_accepts_only_exact_identity_and_version() {
        let account =
            PartyBankAccount::new(PartyBankAccountId::new("ba-11"), bank_account_data(), KEY, "admin-1")
                .unwrap();
        let account_id = PartyBankAccountId::new("ba-11");
        assert!(account.matches_expected(&account_id, account.base.version));

        assert!(!account.matches_expected(&PartyBankAccountId::new("ba-other"), account.base.version));
        assert!(!account.matches_expected(&account_id, account.base.version + 1));
        assert!(!account.matches_expected(&PartyBankAccountId::new("ba-other"), 0));
    }
}

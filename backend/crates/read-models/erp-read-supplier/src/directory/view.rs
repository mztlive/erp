use erp_party::{
    EffectiveRecordStatus, PartyAddressView, PartyBankAccount, PartyBankAccountView, PartyContactView,
    PartyStatus, PartyTaxProfileView,
};
use erp_supplier::dto::supplier::{
    CommercialProfileView, SupplierCapabilityView, SupplierQualificationView, SupplierRatingView,
    SupplierSensitiveFieldView, SupplierView,
};
use serde::Serialize;

/// 供应商角色详情视图；当前主体名称与商务资料已由账户投影内联。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SupplierDetailView {
    /// 供应商角色响应视图。
    #[serde(flatten)]
    pub account: SupplierView,
    /// 主体状态。
    pub party_status: PartyStatus,
    /// 统一社会信用代码。
    pub unified_credit_code: Option<String>,
    /// 联系人事实行。
    pub contacts: Vec<PartyContactView>,
    /// 地址事实行（地址正文通过敏感字段揭示接口读取）。
    pub addresses: Vec<PartyAddressView>,
    /// 税务事实行。
    pub tax_profiles: Vec<PartyTaxProfileView>,
    /// 银行账户摘要；不返回账号明文。
    pub bank_accounts: Vec<SupplierBankAccountView>,
    /// 供应商能力。
    pub capabilities: Vec<SupplierCapabilityView>,
    /// 供应商资质及其适用能力。
    pub qualifications: Vec<SupplierQualificationView>,
    /// 供应商评级历史。
    pub ratings: Vec<SupplierRatingView>,
    /// 商务资料历史。
    pub commercial_profiles: Vec<CommercialProfileView>,
    /// 当前默认敏感字段的掩码与短时揭示令牌。
    pub sensitive_fields: Vec<SupplierSensitiveFieldView>,
}

/// 供应商详情的银行账户摘要，只投影现有的掩码字段。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SupplierBankAccountView {
    /// 实体主键。
    pub id: String,
    /// ERP 内部稳定账户编号。
    pub bank_account_no: String,
    /// 所属企业主体 ID。
    pub party_id: String,
    /// 户名。
    pub account_name: String,
    /// 银行名称。
    pub bank_name: String,
    /// 银行账号掩码；列表与详情均不返回明文。
    pub account_number_masked: String,
    /// 支行名称。
    pub bank_branch_name: Option<String>,
    /// 生效开始日期。
    pub valid_from: String,
    /// 生效结束日期。
    pub valid_to: Option<String>,
    /// 是否当前默认账户。
    pub is_default: bool,
    /// 启停状态。
    pub status: EffectiveRecordStatus,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

impl From<PartyBankAccount> for SupplierBankAccountView {
    fn from(account: PartyBankAccount) -> Self {
        let view = PartyBankAccountView::from(account);
        Self {
            id: view.id,
            bank_account_no: view.bank_account_no,
            party_id: view.party_id,
            account_name: view.account_name,
            bank_name: view.bank_name,
            account_number_masked: view.account_number_masked,
            bank_branch_name: view.bank_branch_name,
            valid_from: view.valid_from,
            valid_to: view.valid_to,
            is_default: view.is_default,
            status: view.status,
            version: view.version,
            created_at: view.created_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{PartyBankAccountId, PartyId};
    use erp_party::PartyBankAccountData;

    use super::*;

    #[test]
    fn supplier_bank_summary_preserves_mask_and_omits_routing_details() {
        let account = PartyBankAccount::new(
            PartyBankAccountId::new("account-1"),
            PartyBankAccountData {
                bank_account_no: "BANK-1".into(),
                party_id: PartyId::new("party-1"),
                account_name: "供应商".into(),
                bank_name: "银行".into(),
                bank_branch_name: Some("支行".into()),
                bank_routing_number: Some("123456789012".into()),
                account_number: "123456789999".into(),
                valid_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
                valid_to: None,
                is_default: true,
                status: EffectiveRecordStatus::Active,
            },
            b"test-only-key",
            "operator",
        )
        .unwrap();
        let summary = serde_json::to_value(SupplierBankAccountView::from(account)).unwrap();
        assert_eq!(summary["account_number_masked"], "****9999");
        assert_eq!(summary["bank_branch_name"], "支行");
        assert!(summary.get("bank_routing_number").is_none());
        assert!(summary.get("account_number").is_none());
    }
}

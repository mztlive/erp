//! 供应商目录与详情的跨域显示查询。

use std::collections::HashMap;
use std::sync::Arc;

use application_core::AuditActor;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::SupplierCapabilityId;
use erp_identity::{AccountDirectoryService, AuthorizationService};
use erp_permissions::supplier;
use list_view::{SupplierViewAssembleInput, assemble_supplier_views};
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use crate::{Result, errors};
use erp_party::repository::prelude::*;
use erp_party::{
    Party, PartyAddressView, PartyContactView, PartyExt, PartyRevision, PartyTaxProfileView,
    SensitiveDataCodec, SensitiveFieldKind, select_current_default,
};
use erp_supplier::SupplierAccess;
use erp_supplier::dto::supplier::{
    CommercialProfileView, SupplierCapabilityView, SupplierQualificationView, SupplierSensitiveFieldView,
    SupplierView,
};
use erp_supplier::entity::supplier::{
    SupplierAccountId, SupplierQualification, SupplierQualificationCapability,
};
use erp_supplier::repository::{SupplierAccountRow, SupplierDetailBundle, SupplierExt};

mod list;
mod list_view;
mod scope;
mod view;

pub use scope::SupplierListView;
pub use view::{SupplierBankAccountView, SupplierDetailView};

/// 在同一授权快照读取供应商目录、主体资料和敏感字段掩码。
#[derive(Clone)]
pub struct SupplierDirectoryReadService {
    db: Database,
    sensitive_data: Option<Arc<SensitiveDataCodec>>,
    data_scope: SupplierAccess,
    accounts: AccountDirectoryService,
}

impl SupplierDirectoryReadService {
    /// 绑定供应商目录使用的数据库和授权服务。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self {
            db: db.clone(),
            sensitive_data: None,
            data_scope: SupplierAccess::new(db.clone(), authorization),
            accounts: AccountDirectoryService::new(db),
        }
    }

    /// 为详情读取启用按字段揭示的短时令牌。
    pub fn with_sensitive_data(mut self, codec: Arc<SensitiveDataCodec>) -> Self {
        self.sensitive_data = Some(codec);
        self
    }

    /// 在同一事务内先以供应商详情权限核验对象，再装配当前商务资料、主体、能力、资质与评级；缺供应商或关
    /// 联主体时返回 `NotFound`，授权、读取或签发令牌失败时向上传播错误。
    pub async fn supplier_detail(&self, id: &str, actor: &AuditActor) -> Result<SupplierDetailView> {
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service.data_scope.require_with(&actor, &supplier::DETAIL, &id, executor).await?;

                    let view = service.load_supplier_detail(&id, executor).await?;
                    Ok(view)
                })
            })
            .await
    }

    // 在调用方已授权的原读取事务内读取并装配供应商详情，不重新解释数据范围。缺供应商或关联主体时返回
    // `NotFound`，其余读库或令牌签发错误向上传播。
    async fn load_supplier_detail(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<SupplierDetailView> {
        let loaded = self.load_detail_facts(id, executor).await?;
        let account = self.assemble_detail_account(&loaded, executor).await?;
        self.finish_detail_view(loaded, account)
    }

    // 为供应商详情加载本域事实束、关联企业主体及其联系人、地址、税务、账户和商务主体名称。使用原执行器；
    // 供应商或关联主体缺失时返回 `NotFound`。
    async fn load_detail_facts(&self, id: &str, executor: &mut dyn Executor) -> Result<LoadedSupplierDetail> {
        let supplier_id = SupplierAccountId::new(id);
        let bundle = self
            .db
            .supplier()
            .load_supplier_detail_bundle(&supplier_id, executor)
            .await?
            .ok_or_else(errors::supplier_not_found)?;

        let (party, party_revision) = self
            .db
            .party()
            .find_with_current_revision(&bundle.party_id, executor)
            .await?
            .ok_or_else(errors::load_detail_facts_supplier_not_found)?;

        let contacts = self
            .db
            .party_contacts()
            .list_by_party(&bundle.party_id, executor)
            .await?
            .into_iter()
            .map(PartyContactView::from)
            .collect();
        let addresses = self
            .db
            .party_addresses()
            .list_by_party(&bundle.party_id, executor)
            .await?
            .into_iter()
            .map(PartyAddressView::from)
            .collect();
        let tax_profiles = self
            .db
            .party_tax_profiles()
            .list_by_party(&bundle.party_id, executor)
            .await?
            .into_iter()
            .map(PartyTaxProfileView::from)
            .collect();
        let bank_accounts = self
            .db
            .party_bank_accounts()
            .list_by_party(&bundle.party_id, executor)
            .await?
            .into_iter()
            .map(SupplierBankAccountView::from)
            .collect();

        let commercial_party_names =
            self.db.party().current_legal_names_by_party_ids(&bundle.commercial_party_ids, executor).await?;

        Ok(LoadedSupplierDetail {
            id: id.to_string(),
            bundle,
            party,
            party_revision: party_revision.into_iter().collect(),
            contacts,
            addresses,
            tax_profiles,
            bank_accounts,
            commercial_party_names,
        })
    }

    // 把详情事实束的账户按列表相同口径投影，并补维护人名称。商务历史由后续详情步骤回填；装配无结果时返回
    // `NotFound`。
    async fn assemble_detail_account(
        &self,
        loaded: &LoadedSupplierDetail,
        executor: &mut dyn Executor,
    ) -> Result<SupplierView> {
        let row = SupplierAccountRow::from_account(&loaded.bundle.supplier);
        let maintainer_names = self
            .accounts
            .names(std::slice::from_ref(&loaded.bundle.supplier.maintainer_user_id), executor)
            .await
            .map_err(erp_supplier::Error::from)?;

        assemble_supplier_views(SupplierViewAssembleInput {
            rows: vec![row],
            parties: vec![loaded.party.clone()],
            revisions: loaded.party_revision.clone(),
            profiles: Vec::new(),
            capabilities: loaded.bundle.capabilities.clone(),
            qualifications: loaded.bundle.qualifications.clone(),
            entity_names: HashMap::new(),
            maintainer_names,
            as_of: BusinessDate::today(),
        })
        .into_iter()
        .next()
        .ok_or_else(errors::supplier_not_found)
    }

    // 完成资质/评级/商务与敏感字段装配（erp-supplier-003）。
    // 返回完整详情视图。
    // 敏感令牌签发失败时返回错误。
    fn finish_detail_view(
        &self,
        loaded: LoadedSupplierDetail,
        mut account: SupplierView,
    ) -> Result<SupplierDetailView> {
        let LoadedSupplierDetail {
            id,
            bundle,
            party,
            contacts,
            addresses,
            tax_profiles,
            bank_accounts,
            commercial_party_names,
            ..
        } = loaded;

        let capabilities: Vec<SupplierCapabilityView> =
            bundle.capabilities.into_iter().map(Into::into).collect();
        let qualifications = assemble_qualification_views(bundle.qualifications, bundle.qualification_links);
        let ratings = bundle.ratings.into_iter().map(Into::into).collect();

        let mut commercial_profiles: Vec<CommercialProfileView> =
            bundle.commercial_profiles.into_iter().map(Into::into).collect();
        for profile in &mut commercial_profiles {
            profile.fill_entity_names(&commercial_party_names);
        }
        if let Some(current_id) = account.current_commercial_profile_revision_id.as_deref() {
            account.current_profile =
                commercial_profiles.iter().find(|profile| profile.id == current_id).cloned();
        }

        let sensitive_fields = self.sensitive_field_views(&id, &contacts, &addresses, &bank_accounts)?;

        Ok(SupplierDetailView {
            account,
            party_status: party.stable.status,
            unified_credit_code: party.unified_credit_code,
            contacts,
            addresses,
            tax_profiles,
            bank_accounts,
            capabilities,
            qualifications,
            ratings,
            commercial_profiles,
            sensitive_fields,
        })
    }
}

/// 详情装载的事实束（erp-supplier-003）。
///
/// `load_detail_facts` 一次性装载，后续装配只引用或移动其字段；
///
/// # 参数
/// 各字段均为装载时的快照，不再发起 I/O。
struct LoadedSupplierDetail {
    /// 供应商角色 ID。
    id: String,
    /// 仓储返回的详情事实束。
    bundle: SupplierDetailBundle,
    /// 主体列表事实。
    party: Party,
    /// 主体当前修订。
    party_revision: Vec<PartyRevision>,
    /// 联系人事实行。
    contacts: Vec<PartyContactView>,
    /// 地址事实行。
    addresses: Vec<PartyAddressView>,
    /// 税务事实行。
    tax_profiles: Vec<PartyTaxProfileView>,
    /// 银行账户摘要。
    bank_accounts: Vec<SupplierBankAccountView>,
    /// 商务签约/付款主体名称。
    commercial_party_names: HashMap<String, String>,
}

impl SupplierDirectoryReadService {
    // 为当前默认敏感事实签发一分钟有效的字段级令牌。
    fn sensitive_field_views(
        &self,
        supplier_id: &str,
        contacts: &[PartyContactView],
        addresses: &[PartyAddressView],
        bank_accounts: &[SupplierBankAccountView],
    ) -> Result<Vec<SupplierSensitiveFieldView>> {
        let Some(codec) = &self.sensitive_data else {
            return Ok(Vec::new());
        };
        let expires_at =
            u64::try_from(Instant::now().unix_secs()).map_err(|_| errors::system_time_invalid())? + 60;
        let mut fields = Vec::new();

        if let Some(contact) =
            select_current_default(contacts, |item| item.is_default, |item| item.status.is_active())
        {
            fields.push(sensitive_field(
                codec.as_ref(),
                SensitiveFieldKind::ContactMobile,
                &contact.id,
                supplier_id,
                "联系电话",
                &contact.mobile_masked,
                expires_at,
            )?);
        }

        if let Some(address) =
            select_current_default(addresses, |item| item.is_default, |item| item.status.is_active())
        {
            fields.push(sensitive_field(
                codec.as_ref(),
                SensitiveFieldKind::Address,
                &address.id,
                supplier_id,
                "经营地址",
                "********",
                expires_at,
            )?);
        }

        if let Some(account) =
            select_current_default(bank_accounts, |item| item.is_default, |item| item.status.is_active())
        {
            fields.push(sensitive_field(
                codec.as_ref(),
                SensitiveFieldKind::BankAccountNumber,
                &account.id,
                supplier_id,
                "银行账号",
                &account.account_number_masked,
                expires_at,
            )?);
        }
        Ok(fields)
    }
}

// 把详情事实束中的资质与适用能力关联装配为视图（纯 View 映射）。
fn assemble_qualification_views(
    qualifications: Vec<SupplierQualification>,
    links: Vec<SupplierQualificationCapability>,
) -> Vec<SupplierQualificationView> {
    let mut links_by_qualification: HashMap<String, Vec<SupplierCapabilityId>> = HashMap::new();
    for link in links {
        links_by_qualification.entry(link.qualification_id.to_string()).or_default().push(link.capability_id);
    }

    qualifications
        .into_iter()
        .map(|qualification| {
            let mut view: SupplierQualificationView = qualification.into();
            view.capability_ids = links_by_qualification.remove(&view.id).unwrap_or_default();
            view
        })
        .collect()
}

// 组装带短时揭示令牌的敏感字段视图。
fn sensitive_field(
    codec: &SensitiveDataCodec,
    kind: SensitiveFieldKind,
    record_id: &str,
    supplier_id: &str,
    label: &str,
    masked_value: &str,
    expires_at: u64,
) -> Result<SupplierSensitiveFieldView> {
    Ok(SupplierSensitiveFieldView {
        label: label.to_string(),
        masked_value: masked_value.to_string(),
        reveal_token: codec.issue_reveal_token(kind, record_id, supplier_id, expires_at)?,
        expires_at,
    })
}

//! 主体使用的供应商角色 adapter。

use std::sync::Arc;

use async_trait::async_trait;
use erp_core::ids::PartyId;
use erp_identity::AuthorizationService;
use erp_party::{
    PartyAddressService, PartyBankAccountService, PartyContactService, PartyService, PartyTaxProfileService,
    SensitiveDataCodec, SupplierRolePort,
};
use erp_supplier::SupplierExt;
use erp_supplier::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

/// 读取主体当前是否具有供应商角色的 Mongo adapter。
#[derive(Clone)]
pub struct MongoSupplierRole {
    db: Database,
}

impl MongoSupplierRole {
    /// 绑定供应商账号集合所在数据库，构造时不读取。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为主体域可注入的供应商角色 Port。
    /// 返回共享的供应商角色 Port。
    pub fn shared(db: Database) -> Arc<dyn SupplierRolePort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl SupplierRolePort for MongoSupplierRole {
    async fn party_has_supplier_role(
        &self,
        party_id: &PartyId,
        executor: &mut dyn Executor,
    ) -> erp_party::Result<bool> {
        Ok(self
            .db
            .supplier_accounts()
            .find_by_party(party_id, executor)
            .await
            .map_err(erp_party::Error::from)?
            .is_some())
    }
}

/// 装配供应商角色查询与统一授权。
pub fn party_service(db: Database, authorization: Arc<AuthorizationService>) -> PartyService {
    PartyService::new(db.clone(), MongoSupplierRole::shared(db), authorization)
}

/// 装配供应商角色与敏感数据编解码。
/// `sensitive_data` 为联系人敏感字段编解码器。
/// 返回主体联系人服务。
pub fn party_contact_service(
    db: Database,
    sensitive_data: Arc<SensitiveDataCodec>,
    authorization: Arc<AuthorizationService>,
) -> PartyContactService {
    PartyContactService::new(db.clone(), sensitive_data, MongoSupplierRole::shared(db), authorization)
}

/// 装配供应商角色与敏感数据编解码。
/// `sensitive_data` 为地址敏感字段编解码器。
/// 返回主体地址服务。
pub fn party_address_service(
    db: Database,
    sensitive_data: Arc<SensitiveDataCodec>,
    authorization: Arc<AuthorizationService>,
) -> PartyAddressService {
    PartyAddressService::new(db.clone(), sensitive_data, MongoSupplierRole::shared(db), authorization)
}

/// 装配供应商角色与敏感数据编解码。
/// `sensitive_data` 为银行账户敏感字段编解码器。
/// 返回主体银行账户服务。
pub fn party_bank_account_service(
    db: Database,
    sensitive_data: Arc<SensitiveDataCodec>,
    authorization: Arc<AuthorizationService>,
) -> PartyBankAccountService {
    PartyBankAccountService::new(db.clone(), sensitive_data, MongoSupplierRole::shared(db), authorization)
}

/// 装配供应商角色查询与统一授权。
/// 返回主体税务档案服务。
pub fn party_tax_profile_service(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> PartyTaxProfileService {
    PartyTaxProfileService::new(db.clone(), MongoSupplierRole::shared(db), authorization)
}

//! 合同列表的跨域客户编号及负责人显示。

mod fingerprint;
mod query;
mod scope;

use std::sync::Arc;

use erp_contract::authorization::ContractAccess;
use erp_contract::repository::authorization::creation_facts;
use erp_customer::authorization::CustomerFacts;
use erp_identity::{AccountDirectoryService, AuthorizationService};
use mongodb::Database;

/// 读取合同列表的授权、分页与展示投影。
#[derive(Clone)]
pub struct ContractListReadService {
    db: Database,
    access: ContractAccess,
    accounts: AccountDirectoryService,
}

impl ContractListReadService {
    /// 绑定查询数据库和共享授权服务。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        let creation = creation_facts(CustomerFacts::shared(db.clone()));
        let access = ContractAccess::new(db.clone(), authorization, creation);
        Self::with_access(db, access)
    }

    fn with_access(db: Database, access: ContractAccess) -> Self {
        Self { accounts: AccountDirectoryService::new(db.clone()), db, access }
    }
}

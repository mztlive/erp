//! 客户建档使用的主体事实与统一授权。

use std::sync::Arc;

use async_trait::async_trait;
use erp_core::ids::PartyId;
use erp_customer::{CustomerAccess, CustomerAssignmentService, CustomerService, PartyExistencePort};
use erp_identity::AuthorizationService;
use erp_party::PartyExt;
use erp_party::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

/// 在客户写事务中读取往来主体是否存在。
pub(super) struct MongoCustomerParty(pub Database);

#[async_trait]
impl PartyExistencePort for MongoCustomerParty {
    async fn party_exists(
        &self,
        party_id: &PartyId,
        executor: &mut dyn Executor,
    ) -> erp_customer::Result<bool> {
        Ok(self.0.parties().find_party(party_id, executor).await?.is_some())
    }
}

/// 构造客户统一授权访问器。
pub fn customer_access(db: Database, authorization: Arc<AuthorizationService>) -> CustomerAccess {
    CustomerAccess::new(db, authorization)
}

/// 构造已接入身份域公共解析器的客户服务。
/// 返回可解析客户范围的服务。
///
/// 本域访问器直接调用 identity 统一授权服务，不解释范围条款。
pub fn scoped_customer_service(db: Database, authorization: Arc<AuthorizationService>) -> CustomerService {
    CustomerService::new(
        db.clone(),
        Arc::new(MongoCustomerParty(db.clone())),
        customer_access(db, authorization),
    )
}

/// 构造已接入身份域公共解析器的客户归属服务。
/// 返回可在事务内重验客户范围的归属服务。
///
/// 归属变更必须证明 customer:update，不得只依赖入口事前检查。
pub fn scoped_customer_assignment_service(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> CustomerAssignmentService {
    CustomerAssignmentService::new(db.clone(), customer_access(db, authorization))
}

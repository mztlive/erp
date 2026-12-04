//! 客户近期合同与生效合同计数。
use mongodb::bson::doc;
use persistence_core::{Executor, PageResult, aggregate};
use serde::Deserialize;

use super::ContractDomainRepository;
use super::scope::ContractReadScope;
use crate::ContractStatus;
use crate::repository::ContractExt;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CustomerCenterContractRow {
    pub id: String,
    pub contract_no: String,
    pub status: ContractStatus,
}

impl ContractDomainRepository<'_> {
    /// 最近记录和状态计数使用同一客户、同一授权范围及同一读取执行器。
    pub async fn customer_activity(
        &self,
        customer_id: &str,
        limit: u32,
        scope: &ContractReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<CustomerCenterContractRow>> {
        scope.ensure_current(executor)?;
        let mut stages = vec![aggregate::active_reference_match("customer_id", customer_id)];
        stages.extend(scope.stages());
        let page = aggregate::recent_and_count(
            &self.db.contracts().collection().clone_with_type::<CustomerCenterContractRow>(),
            stages,
            limit,
            doc! {"_id":0,"id":1,"contract_no":1,"status":1},
            doc! {"status": ContractStatus::Effective.as_str()},
            executor,
        )
        .await?;
        scope.ensure_current(executor)?;
        Ok(page)
    }
}

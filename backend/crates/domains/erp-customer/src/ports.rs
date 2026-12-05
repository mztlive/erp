//! 客户建档校验所需的往来主体资格。

use async_trait::async_trait;
use erp_core::ids::PartyId;
use persistence_core::Executor;

use crate::Result;

/// 在客户写事务内校验所选往来主体仍存在。
#[async_trait]
pub trait PartyExistencePort: Send + Sync {
    /// 沿用当前执行器检查稳定主体 ID。
    async fn party_exists(&self, party_id: &PartyId, executor: &mut dyn Executor) -> Result<bool>;
}

/// 主体资格提供方缺失时返回设施错误。
#[derive(Debug, Default, Clone, Copy)]
pub struct FailClosedPartyExistencePort;

#[async_trait]
impl PartyExistencePort for FailClosedPartyExistencePort {
    async fn party_exists(&self, _: &PartyId, _: &mut dyn Executor) -> Result<bool> {
        Err(crate::error::messages::ports::party_existence_unavailable())
    }
}

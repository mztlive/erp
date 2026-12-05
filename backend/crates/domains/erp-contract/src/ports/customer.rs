//! 合同归档所需的客户状态与创建资格。

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::CustomerAccountId;
use erp_identity::entity::authorization::ObjectFacts;
use persistence_core::Executor;

use crate::error::Result;

/// 合同创建所需的真实客户来源资格；在组合层完成跨域查询。
#[async_trait]
pub trait ContractCreationPort: Send + Sync {
    /// 在原事务内读取指定客户并构造合同候选归属。
    /// 从实际客户当前负责人和组织构造、无持久化版本的合同候选事实。
    /// actor 为真实操作人，customer_id 为完整客户来源，executor 为原执行器。
    /// 来源不存在、无权限、版本变化或事实读取失败时拒绝。
    async fn candidate(
        &self,
        actor: &AuditActor,
        customer_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<ObjectFacts>;
}

/// 合同归档写事务所需的客户资格读取。
#[async_trait]
pub trait CustomerFactsPort: Send + Sync {
    /// 使用原事务读取当前客户状态；缺失或已删除时为 `None`。
    async fn active_customer(
        &self,
        customer_id: &CustomerAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Option<bool>>;
}

/// 单元测试用的空客户来源。
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyCustomers;

#[async_trait]
impl CustomerFactsPort for EmptyCustomers {
    async fn active_customer(&self, _: &CustomerAccountId, _: &mut dyn Executor) -> Result<Option<bool>> {
        Ok(None)
    }
}

/// 客户资格提供方缺失时返回设施错误。
#[derive(Debug, Default, Clone, Copy)]
pub struct FailClosedCustomerFactsPort;

#[async_trait]
impl CustomerFactsPort for FailClosedCustomerFactsPort {
    async fn active_customer(&self, _: &CustomerAccountId, _: &mut dyn Executor) -> Result<Option<bool>> {
        Err(crate::error::messages::ports::customer_failed())
    }
}

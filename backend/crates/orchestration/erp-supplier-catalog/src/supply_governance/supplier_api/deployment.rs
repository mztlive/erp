//! 技术配置自动解析；任务登记事务内重验连接身份和版本。
use erp_supply::entity::supplier_api::SupplierApiConnection;
use erp_supply::ports::supplier_reference_registry::{SupplierDeploymentConfig, SupplierReferenceTarget};

use super::SupplierApiGovernanceProcess;
use crate::{Error, Result};

pub(super) struct Deployment {
    target: SupplierReferenceTarget,
    config: SupplierDeploymentConfig,
}
impl SupplierApiGovernanceProcess {
    // 只读解析当前部署，不发送外部请求。
    //
    // connection 为原授权快照中读取的连接。
    //
    // 当前连接与部署配置的绑定。
    //
    // 连接不存在或配置未登记时拒绝。
    pub(super) fn deployment(&self, connection: &SupplierApiConnection) -> Result<Deployment> {
        let target = SupplierReferenceTarget::from(connection);
        let config = self.reference_registry.deployment_config(&target).map_err(|error| {
            Error::BusinessLogicError(crate::errors::formatting::supply_governance!(
                deployment_blocked,
                error.code,
                error.summary
            ))
        })?;
        Ok(Deployment { target, config })
    }
}
impl Deployment {
    // 提交前核对连接身份，禁止将预检配置绑定给已变化的连接。
    //
    // `connection` 为当前事务连接，`actor` 为操作人。
    //
    // 配置引用发生变化时为 true。
    //
    // 连接身份变化或实体配置更新失败时拒绝。
    pub(super) fn apply(&self, connection: &mut SupplierApiConnection, actor: &str) -> Result<bool> {
        if SupplierReferenceTarget::from(&*connection) != self.target {
            return Err(crate::errors::messages::supply_governance::apply_connection_changed());
        }
        Ok(connection.apply_deployment(&self.config, actor)?)
    }
}

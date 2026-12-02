use application_core::AuditActor;
use erp_permissions::Permission;
use persistence_core::ReadExecutor;

use super::SupplierApiGovernanceProcess;
use crate::Result;
impl SupplierApiGovernanceProcess {
    // 要求当前账号持有指定权限；设施错误保持原分类。
    //
    // `permission`：权限码。
    //
    // 无权时返回 `Forbidden`；权限码无法解析或鉴权读取失败时返回对应错误。
    pub(super) async fn ensure_permission(&self, actor: &AuditActor, permission: &Permission) -> Result<()> {
        if !self.authorization.has_permission(actor, permission, &mut ReadExecutor::default()).await? {
            return Err(crate::errors::messages::supply_governance::role_connection_disallowed());
        }
        Ok(())
    }
}

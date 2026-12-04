//! 询价导入预览的本人访问由 identity 执行，确认绑定仍由预览实体核对。
use application_core::AuditActor;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use persistence_core::Executor;

use super::SalesInquiryImportProcess;
use crate::Result;

impl SalesInquiryImportProcess {
    // 在当前读取或写事务内证明询价导入预览的本人资格。
    //
    // actor 为当前操作人，id 为真实预览 ID，executor 为原执行器。
    //
    // 预览属于当前有效账号且仍有询价导入权限时成功。
    //
    // 预览不存在、无权或身份设施失败时拒绝。
    pub(crate) async fn require_preview(
        &self,
        actor: &AuditActor,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        Ok(self
            .authorization
            .require(actor, &internal::SALES_INQUIRY_IMPORT_PREVIEW, AccessTarget::record(id)?, executor)
            .await?)
    }
}

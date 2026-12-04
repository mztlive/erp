//! 依赖共享授权的支撑域服务。

use std::sync::Arc;

use erp_identity::IdentityAuditPort;
use erp_support::{BulkJobService, FileAssetService, SourceRegistryService};
use erp_workflow::service::document_registry::support_documents::MongoBusinessDocument;

use crate::Application;

impl Application {
    /// 返回身份域使用的共享审计端口，供认证与账号用例在同一事务写入业务审计。
    pub fn identity_audit(&self) -> Arc<dyn IdentityAuditPort> {
        erp_audit::identity_audit(self.db())
    }

    /// 为文件资产登记与读取装配共享授权及关联业务单据的适配器。
    pub fn file_asset_service(&self) -> FileAssetService {
        FileAssetService::new(self.db(), MongoBusinessDocument::shared(self.db()), self.authorization())
    }

    /// 装配统一后台任务授权和业务单据事实。
    /// 使用应用共享身份设施的任务服务。
    /// 不执行 I/O；固定授权目录非法时启动失败。
    pub fn bulk_job_service(&self) -> BulkJobService {
        BulkJobService::new(self.db(), MongoBusinessDocument::shared(self.db()), self.authorization())
    }

    /// 为登记和读取业务来源装配共享授权。
    pub fn source_registry_service(&self) -> SourceRegistryService {
        SourceRegistryService::new(self.db(), self.authorization())
    }
}

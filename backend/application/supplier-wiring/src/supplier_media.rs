//! 供应商来源素材与选品的生产装配；配置错误不得退化为无图成功。

use std::sync::Arc;

use erp_approval_runtime::supplier_catalog::catalog_services;
use erp_supplier_catalog::Result;
use erp_supplier_catalog::source_media::SourceMediaPreparer;
use erp_supplier_catalog::supplier_catalog_adoption::SupplierCatalogAdoptionProcess;

use super::SupplierServices;

impl SupplierServices<'_> {
    /// 从当前部署配置创建来源图片准备器。
    /// 已启用协议对应的准备器；未启用协议时返回空。
    /// 客户端初始化失败或内容密钥无效时返回错误。
    pub fn supplier_source_media_preparer(&self) -> Result<Option<Arc<SourceMediaPreparer>>> {
        let config = self.application.config_snapshot();
        if self.wiring.supplier_api.catalog_connector_types().is_empty() {
            return Ok(None);
        }
        SourceMediaPreparer::new(self.application.storage().clone(), config.app.secret.as_bytes().to_vec())
            .map(|preparer| Some(Arc::new(preparer)))
    }

    /// 装配真实商品、供给和来源素材共用的选品流程。
    /// 可执行预览、核对与逐项确认的选品流程。
    /// 已启用的素材配置非法时拒绝。
    pub fn supplier_catalog_adoption_process(&self) -> Result<SupplierCatalogAdoptionProcess> {
        let process = SupplierCatalogAdoptionProcess::new(
            self.application.db(),
            self.application.authorization(),
            catalog_services(
                self.application.db(),
                self.application.rbac(),
                self.application.authorization(),
            ),
        )
        .with_registry(Arc::clone(&self.wiring.supplier_reference_registry));
        Ok(match self.supplier_source_media_preparer()? {
            Some(preparer) => process.with_media_preparer(preparer),
            None => process,
        })
    }
}

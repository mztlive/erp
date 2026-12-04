//! 供应商门户命令：重验身份和资格，同一执行器提交申请、正式事实、任务与回执。

use std::sync::Arc;

use crate::wiring::CatalogServices;
mod access;
mod accounts;
mod assets;
mod batch;
mod command;
mod command_recovery;
mod commercial;
mod dispatch;
mod dto;
mod grants;
mod new_products;
mod offerings;
mod qualification;
mod tasks;
#[cfg(test)]
mod testing;

pub use assets::{PortalAssetKind, PortalAssetView, PortalCatalogAssetAccess, PreparedPortalAsset};
pub use batch::{
    PortalBatchInput, PortalBatchMode, PortalBatchPhase, PortalBatchResult, PortalBatchRow,
    PortalBatchRowResult,
};
pub use dto::*;
use erp_identity::AuthorizationService;
pub use erp_supplier_portal_access::{material_facts_port, request_reviewable};
use mongodb::Database;

/// 供应商门户申请读取授权的公开入口。
pub mod authorization {
    pub use erp_supplier_portal_access::request_readable;
}

/// 门户跨域用例的组合根；外部账号始终使用真实供应商身份。
#[derive(Clone)]
pub struct SupplierPortalProcess {
    services: Arc<CatalogServices>,
    db: Database,
    authorization: Arc<AuthorizationService>,
}

impl SupplierPortalProcess {
    /// 装配门户命令服务。
    ///
    /// `db`：各拥有域共享的数据库；`authorization`：当前内部权限与范围来源；`services`：应用已装配的领域服务、对象范围与正式任务操作。
    ///
    /// 返回未执行I/O的过程。
    pub fn new(
        db: Database,
        authorization: Arc<AuthorizationService>,
        services: Arc<CatalogServices>,
    ) -> Self {
        Self { db, authorization, services }
    }
}

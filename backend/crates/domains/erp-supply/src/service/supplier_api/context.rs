//! 本域版本、形态、连接读取与固定权限名；授权执行属于组合层。
use erp_permissions::{Permission, internal, supplier_api};
use sha2::{Digest, Sha256};

use super::SupplierApiService;
use crate::dto::supplier_api::{RelatedImpactView, SafeReferenceView, SupplierActionBlockerView};
use crate::entity::supplier_api::{
    SupplierApiConnection, SupplierApiConnectionId, SupplierCommandShapeRejection, SupplierConnectionAction,
    SupplierGovernanceBlocker,
};
use crate::repository::SupplierApiExt;
use crate::repository::supplier_api::SupplierConnectionImpact;
use crate::{Error, Result};
impl SupplierApiService {
    /// 使用调用方事务读取连接；不存在时保留连接命令的固定错误。
    /// 返回已存在的连接。
    /// 连接不存在返回 `NotFound`，仓储失败原样透传。
    pub async fn load_connection(
        &self,
        id: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> Result<SupplierApiConnection> {
        self.db
            .supplier_api()
            .connection(&SupplierApiConnectionId::new(id), executor)
            .await?
            .ok_or_else(crate::error::messages::supplier_api::connection_not_found)
    }
}
/// 将命令形态拒绝映射为参数校验错误（保持历史必填校验语义）。
/// 一律映射为 `ValidationError`（含新增的多余字段拒绝）。
pub fn map_command_shape_rejection(rejection: SupplierCommandShapeRejection) -> Error {
    Error::ValidationError(rejection.to_string())
}

/// 返回固定动作对应的权限名；权限求值由组合层执行。
/// 返回该动作的静态权限名。
pub fn action_permission(action: SupplierConnectionAction) -> Permission {
    match action {
        SupplierConnectionAction::UpdateBusinessProfile => internal::CONNECTION_UPDATE_BUSINESS_PROFILE,
        SupplierConnectionAction::BindEndpointReference => internal::CONNECTION_BIND_ENDPOINT,
        SupplierConnectionAction::BindCredentialReference => supplier_api::DANGAOSHUSHU_REFERENCE_TICKETS,
        SupplierConnectionAction::RunHealthCheck => internal::CONNECTION_HEALTH_CHECK,
        SupplierConnectionAction::Enable => internal::CONNECTION_ENABLE,
        SupplierConnectionAction::Disable => internal::CONNECTION_DISABLE,
        SupplierConnectionAction::StartCatalogSync => supplier_api::ADOPTIONS_PREVIEW,
    }
}

/// 构造原动作阻塞投影，不添加权限或业务判断。
/// 返回动作阻塞视图。
/// `destination`：`None` 表示不携带。
pub fn blocker(
    action: &str,
    code: &str,
    message: &str,
    destination: Option<&str>,
) -> SupplierActionBlockerView {
    SupplierActionBlockerView {
        action: action.to_string(),
        code: code.to_string(),
        message: message.to_string(),
        destination_workspace_id: destination.map(str::to_string),
    }
}

/// 将实体层治理阻塞原因转换为服务响应视图，复用原动作阻塞投影。
/// 返回动作阻塞视图。
pub fn governance_blocker_view(cause: SupplierGovernanceBlocker) -> SupplierActionBlockerView {
    blocker(cause.action.as_str(), cause.code, &cause.message, cause.destination_workspace_id)
}

/// 只投影绑定与可见状态，不暴露内部引用。
/// 返回安全引用视图；别名与版本保持为空。
pub fn safe_reference(bound: bool, visible: bool) -> SafeReferenceView {
    SafeReferenceView { state: if bound { "BOUND" } else { "MISSING" }, alias: None, version: None, visible }
}

/// 把完整权威影响事实映射为原三个计数字段。
/// 返回活跃供给、未结供应商订单和活跃同步任务三个计数。
pub fn impact_view(impact: SupplierConnectionImpact) -> RelatedImpactView {
    RelatedImpactView {
        active_offerings: impact.active_offerings,
        open_supplier_orders: impact.open_supplier_orders,
        active_sync_jobs: impact.active_sync_jobs,
    }
}

// 核对实际版本与调用方期望版本一致。
// 版本一致时无返回值。
// 版本不一致时返回 `ConflictError`。
pub(super) fn ensure_version(actual: u64, expected: u64) -> Result<()> {
    if actual == expected {
        return Ok(());
    }
    Err(crate::error::messages::shared::update_revision_conflict())
}

/// 对每段字节使用 u64 大端长度前缀后计算 SHA-256，供命令与任务共用身份。
/// 返回十六进制 SHA-256 摘要。
pub fn digest(parts: &[&str]) -> String {
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part.as_bytes());
    }
    hex::encode(digest.finalize())
}

//! 校验连接鉴权恢复记录与当前配置和最近一次鉴权结果一致。
use erp_integration::dto::ControlledEvidenceKind;
use erp_integration::entity::integration_ops::CanonicalEvidenceReference;
use erp_integration::ports::evidence::EvidenceSubject;
use erp_integration::{Error, Result};
use erp_read_integration::integration_center::evidence::connection_failure_context;
use erp_supply::entity::supplier_api::{SupplierApiConnectionId, SupplierHealthCheckRun};
use erp_supply::repository::SupplierApiExt;
use persistence_core::Executor;

use super::evidence_adapter::{MongoIntegrationEvidenceAuthority, canonical_verified, kind_mismatch};
impl MongoIntegrationEvidenceAuthority {
    pub(super) async fn verify_connection_recovery(
        &self,
        subject: &EvidenceSubject,
        record_id: &str,
        kind: ControlledEvidenceKind,
        executor: &mut dyn Executor,
    ) -> Result<CanonicalEvidenceReference> {
        if kind != ControlledEvidenceKind::BusinessObjectVerification {
            return kind_mismatch();
        }

        let (task, connection) =
            connection_failure_context(&self.db, subject, executor).await?.ok_or_else(|| {
                Error::ConflictError(
                    crate::errors::messages::integration_resolution::HANDLE_DISALLOWED.into(),
                )
            })?;
        let run =
            self.db.supplier_api_health_check_runs().find_by_id(record_id, executor).await?.ok_or_else(
                || {
                    Error::NotFound(
                        crate::errors::messages::integration_resolution::VERIFY_CONNECTION_RECOVERY_NOT_FOUND
                            .into(),
                    )
                },
            )?;
        if !run.verifies_authentication_after(&connection, task.base.created_at) {
            return Err(Error::ConflictError(
                crate::errors::messages::integration_resolution::CONFIGURATION_FAILED.into(),
            ));
        }

        let latest = self
            .db
            .supplier_api()
            .recent_health_runs(&SupplierApiConnectionId::new(&connection.base.id), 50, executor)
            .await?;
        if SupplierHealthCheckRun::latest_authentication(&latest)
            .is_none_or(|latest| latest.base.id != run.base.id)
        {
            return Err(Error::ConflictError(
                crate::errors::messages::integration_resolution::UPDATE_RECORD_CONFLICT.into(),
            ));
        }
        canonical_verified("supplier_api_health_check_run", &run.base.id, Some(run.base.version), "succeeded")
    }
}

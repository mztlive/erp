use application_core::AuditActor;
use erp_identity::AccessTarget;
use erp_permissions::supplier_api;
use erp_read_integration::integration_center::connection_job_failure_note;
use erp_support::repository::prelude::*;
use erp_support::{
    BackgroundJob, BulkJobExt, SUPPLIER_CATALOG_SYNC_JOB_TYPE, SUPPLIER_HEALTH_CHECK_JOB_TYPE,
};
use persistence_core::Transactional;

use super::SupplierApiReadService;
use super::dto::SupplierConnectionJobView;
use crate::{Result, errors};
impl SupplierApiReadService {
    /// 处理供应连接后台任务时，查询连接下健康检查或目录同步后台任务的当前终态/进度。
    ///
    /// # 参数
    /// * `connection_id` - 连接主键。
    /// * `job_id` - 后台任务主键。
    /// * `actor` - 当前认证账号，按真实连接来源核对完整读取资格。
    ///
    /// # 返回
    /// 返回任务终态与进度视图。
    ///
    /// # 错误
    /// 任务不存在或不属于指定连接时返回 `NotFound`。仓储读取失败时返回对应错误。
    pub async fn connection_job(
        &self,
        connection_id: &str,
        job_id: &str,
        actor: &AuditActor,
    ) -> Result<SupplierConnectionJobView> {
        let (db, authorization, actor) = (self.db.clone(), self.authorization.clone(), actor.clone());
        let (connection_id, job_id) = (connection_id.to_string(), job_id.to_string());
        db.client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    authorization
                        .require(
                            &actor,
                            &supplier_api::CONNECTION_JOB_DETAIL,
                            AccessTarget::record(&connection_id)?,
                            executor,
                        )
                        .await?;

                    let job = db
                        .background_jobs()
                        .find_supplier_connection_job(
                            &connection_id,
                            &job_id,
                            &[SUPPLIER_HEALTH_CHECK_JOB_TYPE, SUPPLIER_CATALOG_SYNC_JOB_TYPE],
                            executor,
                        )
                        .await?
                        .ok_or_else(errors::connection_job_not_found)?;
                    Ok(job_view(job))
                })
            })
            .await
    }
}
fn job_view(job: BackgroundJob) -> SupplierConnectionJobView {
    let error_summary = job.error_summary.as_deref().map(connection_job_failure_note);
    SupplierConnectionJobView {
        job_id: job.base.id,
        job_no: job.job_no,
        action: job.domain_job_type.unwrap_or_default(),
        status: job.status,
        total: job.total_count,
        processed: job.processed_count,
        succeeded: job.success_count,
        failed: job.failed_count,
        error_summary,
        created_at: job.base.created_at,
        finished_at: job.finished_at.map(|at| at.unix_secs() as u64),
    }
}

//! 财务单据撤回共用的审批运行事实读取。

use bpm::model::SubjectRef;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::service::approval::execution::cancel_prepare::{
    DocumentCancelRuntime, document_cancel_runtime,
};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::errors::messages::finance_posting::RECEIPT_APPROVAL_DEFINITION_MISSING;

// 按主体加载 RUNNING/BLOCKED 实例、当前执行与开放任务。
//
// `RUNNING` 必须恰有一个开放任务，`BLOCKED` 必须没有开放任务。
//
// `binding` 为创建时冻结的定义绑定；`subject_version` 为冻结提交版本；`executor` 为原命令执行器。
//
// 返回定义图、实例、当前执行、任务关闭策略与开放任务快照。实例或当前执行缺失、状态与开放任务数量不一致或仓储失败时返回错误。
pub(crate) async fn load_cancel_runtime(
    db: &Database,
    binding: &ApprovalDefinitionBinding,
    subject: &SubjectRef,
    subject_version: u32,
    executor: &mut dyn Executor,
) -> Result<DocumentCancelRuntime> {
    Ok(document_cancel_runtime(
        db,
        binding,
        subject,
        subject_version,
        RECEIPT_APPROVAL_DEFINITION_MISSING,
        executor,
    )
    .await?)
}

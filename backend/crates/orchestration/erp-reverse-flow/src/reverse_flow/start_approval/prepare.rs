use bpm::engine::DefinitionGraph;
use bpm::model::{ApprovalCommandReceipt, SubjectRef};
use erp_approval_runtime::approver_directory::resolve_start_approvers;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::service::approval::read;
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::messages::reverse_flow::approval_definition_missing;
use crate::{Error, Result, ReverseFlowPorts};

/// 加载绑定定义并解析新申请负责人；收据回放恢复原实例指派。
///
/// `rbac` 为调用方共享身份与审批能力；`binding` 为创建时冻结的定义绑定；`actor` 为本次申请人；`receipt` 为已提交启动收据，可空；沿用原事务的执行器。
///
/// 返回已解析新人员或恢复原实例人员的启动图。定义不存在或仓储失败时返回冲突或仓储错误。
pub async fn load_start_graph(
    db: &Database,
    rbac: &ReverseFlowPorts,
    document_type: DocumentType,
    binding: &ApprovalDefinitionBinding,
    actor: &str,
    receipt: Option<&ApprovalCommandReceipt>,
    executor: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let graph = load_bound_definition_graph_with_executor(db, document_type, binding, executor).await?;
    resolve_start_approvers(db, &rbac.identity, graph, actor, receipt, executor).await.map_err(Into::into)
}

/// 使用调用方执行器加载冻结绑定的定义图。
///
/// `document_type` 为单据类型；`binding` 为创建时冻结的定义绑定。返回引擎可消费的定义图。定义不存在时返回冲突。仓储读取失败时返回对应错误。
pub async fn load_bound_definition_graph_with_executor(
    db: &Database,
    document_type: DocumentType,
    binding: &ApprovalDefinitionBinding,
    executor: &mut dyn Executor,
) -> Result<DefinitionGraph> {
    let missing_message = approval_definition_missing(document_type.label());
    read::bound_definition_graph(db, binding, &missing_message, executor).await.map_err(Error::from)
}

/// 按精确单据类型依次读取当前 V3 与已知历史 StartApproval 作用域。
///
/// `document_type` 为退款或冲正单据类型；`subject` 为审批主题引用；`subject_version` 为主题版本；`idempotency_key` 为启动幂等键；沿用原事务的执行器。
///
/// 命中任一作用域时返回该收据；都未命中时返回 `None`。幂等键不合法、作用域构造失败或收据读取失败时返回对应错误。
pub async fn load_start_receipt_for_document_type(
    db: &Database,
    document_type: DocumentType,
    subject: &SubjectRef,
    subject_version: u32,
    idempotency_key: &str,
    executor: &mut dyn Executor,
) -> Result<Option<bpm::model::ApprovalCommandReceipt>> {
    read::start_receipt(db, document_type, subject, subject_version, idempotency_key, executor)
        .await
        .map_err(Error::from)
}

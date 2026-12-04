//! 核对本次审批提交冻结的合同修订、销售身份与客户范围。
use erp_contract::{ContractExt, ContractRevision};
use erp_core::ids::{ContractRevisionId, CustomerAccountId, SalesOrderId};
use erp_query_error::Result;
use erp_sales::entity::sales_order::SalesOrderSubmission;
use erp_sales::entity::sales_review::SalesChangeSubmission;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::errors::freeze as errors;

/// 销售冻结提交明确保存的合同关系，不包含合同当前修订指针。
struct ContractSource<'a> {
    sales_order_id: &'a SalesOrderId,
    customer_id: &'a CustomerAccountId,
    revision_id: Option<&'a ContractRevisionId>,
    contract_no: Option<&'a str>,
}

/// 依据本次销售提交锁定的合同版本证明客户与合同关系。
///
/// # 参数
/// * `db` - 合同与销售事实所在数据库。
/// * `submission` - 本次审批精确版本的不可变销售提交。
///
/// # 返回
/// 返回锁定的合同版本；无合同开单返回 `None`。
///
/// # 错误
/// 版本缺失或客户、合同身份、合同编号不匹配时拒绝；销售结算主体允许单独选择。
/// 仓储读取失败会返回对应错误。
pub(super) async fn submission_contract(
    db: &Database,
    submission: &SalesOrderSubmission,
    executor: &mut dyn Executor,
) -> Result<Option<ContractRevision>> {
    locked_contract(
        db,
        ContractSource {
            sales_order_id: &submission.sales_order_id,
            customer_id: &submission.customer_id,
            revision_id: submission.contract_revision_id.as_ref(),
            contract_no: submission.contract_snapshot.as_ref().map(|value| value.contract_no.as_str()),
        },
        executor,
    )
    .await
}

/// 处理采购来源销售材料的版本事实时，读取本次销售变更提交锁定的合同正文关系。
///
/// # 参数
/// * `db` - 合同与销售事实所在数据库。
/// * `submission` - 精确变更提交。
/// * `executor` - 原审批启动事务。
///
/// # 返回
/// 返回经过真实销售单和客户关系证明的合同修订。没有锁定合同修订时返回 `None`。
///
/// # 错误
/// 关系缺失或不匹配时失败关闭，不补录当前合同。仓储读取失败会返回对应错误。
pub(super) async fn change_submission_contract(
    db: &Database,
    submission: &SalesChangeSubmission,
    executor: &mut dyn Executor,
) -> Result<Option<ContractRevision>> {
    locked_contract(
        db,
        ContractSource {
            sales_order_id: &submission.sales_order_id,
            customer_id: &submission.customer_id,
            revision_id: submission.contract_revision_id.as_ref(),
            contract_no: submission.contract_snapshot.as_ref().map(|value| value.contract_no.as_str()),
        },
        executor,
    )
    .await
}

// 处理采购来源销售材料时，唯一不可变合同修订必须同时匹配真实销售单、客户和合同编号。
async fn locked_contract(
    db: &Database,
    source: ContractSource<'_>,
    executor: &mut dyn Executor,
) -> Result<Option<ContractRevision>> {
    let Some(id) = source.revision_id else { return Ok(None) };
    let revision = db
        .contract_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(errors::sales_submission_contract_revision_missing)?;
    let contract = db
        .contracts()
        .find_by_id(revision.contract_id.as_ref(), executor)
        .await?
        .ok_or_else(errors::sales_submission_contract_missing)?;
    let order = db
        .sales_orders()
        .find_by_id(source.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(errors::sales_submission_order_missing)?;

    revision
        .ensure_customer_reference(&contract, source.customer_id, source.contract_no)
        .map_err(|_| errors::sales_submission_locked_contract_mismatch())?;
    if order.contract_id.as_ref() != Some(&revision.contract_id) {
        return Err(errors::sales_submission_locked_contract_mismatch());
    }
    Ok(Some(revision))
}

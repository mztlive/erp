//! 锁定合同版本的客户身份与正文文件查询。
use erp_core::ids::{ContractRevisionId, CustomerAccountId, FileAssetId};
use mongodb::Database;
use persistence_core::Executor;

use crate::error::messages::materials as errors;
use crate::{Contract, ContractExt, ContractRevision, Result};

/// 正式合同及指定修订，供调用方在同一执行器内核对销售客户。
pub struct LockedContract {
    identity: Contract,
    revision: ContractRevision,
}

impl LockedContract {
    /// 校验客户、合同号和名称快照，返回该修订锁定的正文。
    pub fn pdf_for_customer(
        self,
        customer: &CustomerAccountId,
        customer_name: &str,
        contract_no: Option<&str>,
    ) -> Result<FileAssetId> {
        self.revision
            .ensure_customer_reference(&self.identity, customer, contract_no)
            .map_err(|_| errors::source_sales_contract_revision_mismatch())?;
        if self.revision.customer_snapshot.customer_name != customer_name {
            return Err(errors::source_sales_contract_revision_mismatch());
        }
        Ok(self.revision.contract_pdf_file_id)
    }
}

/// 先确认锁定修订及其稳定合同均存在。
pub async fn locked_contract(
    db: &Database,
    id: &ContractRevisionId,
    executor: &mut dyn Executor,
) -> Result<LockedContract> {
    let revision = db
        .contract_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(errors::source_sales_locked_contract_revision_missing)?;
    let identity = db
        .contracts()
        .find_by_id(revision.contract_id.as_ref(), executor)
        .await?
        .ok_or_else(errors::source_sales_locked_contract_missing)?;
    Ok(LockedContract { identity, revision })
}

/// 取得被继承版本的原正文，用于从继承凭证中剔除旧合同。
pub async fn previous_pdf(
    db: &Database,
    id: &ContractRevisionId,
    executor: &mut dyn Executor,
) -> Result<FileAssetId> {
    Ok(db
        .contract_revisions()
        .find_by_id(id.as_ref(), executor)
        .await?
        .ok_or_else(errors::previous_sales_locked_contract_missing)?
        .contract_pdf_file_id)
}

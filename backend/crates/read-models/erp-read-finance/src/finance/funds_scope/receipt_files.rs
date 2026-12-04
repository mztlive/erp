//! 整笔回款凭证按完整回款详情范围读取。
use application_core::AuditActor;
use persistence_core::Transactional;

use super::FundsAccess;
use crate::Result;
use crate::finance::document_files::{FinancialFileView, financial_document_files};

impl FundsAccess {
    /// 准备客户回款凭证时，在同一读取事务验证整单权限并列出回款凭证。
    ///
    /// # 参数
    /// 回款身份与当前操作人。
    ///
    /// # 返回
    /// 可读取的回款凭证。
    ///
    /// # 错误
    /// 部分份额授权、单据不可见或读取失败时拒绝。
    pub async fn customer_receipt_files_scoped(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<Vec<FinancialFileView>> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (receipt, authorization) =
                        this.customer_receipt_detail_read(&id, &actor, executor).await?;
                    let receipt = receipt.data;
                    ensure_whole_receipt(receipt.permission_limited)?;

                    let files =
                        financial_document_files(&this.db, &id, &receipt.receipt_no, executor).await?;

                    authorization.deliver(executor).await?;
                    Ok(files)
                })
            })
            .await
    }
}

// 核对客户回款凭证边界时，凭证不能按核销份额裁剪。
fn ensure_whole_receipt(limited: bool) -> Result<()> {
    if limited {
        return Err(crate::errors::whole_receipt_download_forbidden());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    #[test]
    fn receipt_files_require_full_scope() {
        ensure_whole_receipt(false).unwrap();
        assert!(matches!(ensure_whole_receipt(true), Err(Error::Forbidden(_))));
    }
}

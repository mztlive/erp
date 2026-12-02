use erp_finance::service::receivable::customer_refund::load_customer_refund_source;
use erp_returns::dto::CommitCustomerRefundRequest;
use erp_returns::service::ReturnsService;
use persistence_core::Executor;

use super::*;

impl ReturnsProcess {
    // 读取精确原资金事实并按已有领域规则准备退款，不写入数据库。
    //
    // `req` 为一次创建并提交的请求。返回原回款 ID、读取到的版本，以及尚未写入的退款实体。原回款不存在、领域准备失败或仓储读取失败时返回对应错误。
    pub(super) async fn customer_refund_commit_source(
        &self,
        req: &CommitCustomerRefundRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(CustomerReceiptId, u64, CustomerRefund)> {
        let receipt = load_customer_refund_source(&self.db, &req.source_fact_id, executor).await?;
        let mut req = req.clone();
        if let Some(case_id) = req.sales_return_case_id.as_ref() {
            let customer_id = receipt
                .customer_id
                .as_ref()
                .ok_or_else(|| Error::BusinessLogicError(crate::errors::messages::reverse_flow::CUSTOMER_REFUND_COMMIT_SOURCE_CUSTOMER_REFUND_DISALLOWED.into()))?;
            let target = credit::load_return_refund_target(&self.db, case_id, customer_id, executor).await?;
            req.amount = target.submitted_amount(&self.db, &receipt, req.amount, None, executor).await?;
        }
        let source_fact_id = CustomerReceiptId::new(receipt.base.id.clone());
        let source_version = receipt.base.version;
        let refund = ReturnsService::prepare_committed_customer_refund(
            &req,
            &customer_refund_source_fact(&receipt),
            actor.id(),
        )?;
        Ok((source_fact_id, source_version, refund))
    }
}

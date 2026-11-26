use erp_finance::service::receivable::customer_refund::load_customer_refund_source;
use erp_returns::dto::CommitCustomerRefundRequest;
use erp_returns::entity::returns::SalesReturnCaseStatus;
use erp_returns::repository::ReturnsExt;
use erp_returns::service::ReturnsService;
use erp_sales::repository::SalesOrderExt;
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
        if let Some(case_id) = req.sales_return_case_id.as_ref() {
            let case = self
                .db
                .sales_return_cases()
                .find_by_id(case_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("关联的销售退货/异常处理单不存在".to_string()))?;
            if case.stable.status() == SalesReturnCaseStatus::Voided {
                return Err(Error::BusinessLogicError("关联的销售退货/异常处理单已作废，不能关联客户退款".to_string()));
            }
            let sales_order = self
                .db
                .sales_orders()
                .find_by_id(case.sales_order_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("关联销售退货单对应的销售单不存在".to_string()))?;
            if receipt.customer_id.as_ref() != Some(&sales_order.customer_id) {
                return Err(Error::BusinessLogicError(
                    "关联的销售退货单与原回款所属客户不一致".to_string(),
                ));
            }
        }
        let source_fact_id = CustomerReceiptId::new(receipt.base.id.clone());
        let source_version = receipt.base.version;
        let refund = ReturnsService::prepare_committed_customer_refund(
            req,
            &customer_refund_source_fact(&receipt),
            actor.id(),
        )?;
        Ok((source_fact_id, source_version, refund))
    }
}

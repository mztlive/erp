//! 开票申请在数据库关联授权与业务条件后读取完整有界结果。
use erp_finance::dto::receivable::InvoiceRequestQuery;
use erp_finance::entity::receivable::SalesInvoiceRequest;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_workflow::repository::work_item::invoice_request_handler_stages;
use mongodb::bson::doc;
use persistence_core::Executor;

use super::super::{FundsAccess, FundsAuthorization};
use crate::Result;

impl FundsAccess {
    pub(in crate::finance::funds_scope) async fn request_candidates(
        &self,
        query: &InvoiceRequestQuery,
        authorization: &FundsAuthorization,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesInvoiceRequest>> {
        authorization.validate(executor).await?;
        let condition = self.request_condition(query, executor).await?;
        let mut stages = authorization.guard_stages();
        stages.extend(authorization.sales_lookup("$sales_order_id".into(), "_source", Some(&condition)));
        stages.push(doc! { "$match": { "_source_allowed": true } });
        if let Some(ids) = condition.operator_user_ids {
            stages.push(doc! { "$match": { "created_by": { "$in": ids } } });
        }
        if let Some(ids) = condition.secondary_operator_user_ids {
            stages.extend(invoice_request_handler_stages(&ids));
        }

        let candidates = self.db.sales_invoice_requests().scope_candidates(query, stages, executor).await?;
        let result = super::super::request::bounded_request_candidates(candidates)?;
        authorization.validate(executor).await?;
        Ok(result)
    }
}

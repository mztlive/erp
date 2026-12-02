//! 已接受费用向关联生效销售分摊；不授予普通销售详情读取权。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::money::Amount;
use erp_permissions::sales_inquiry as sales_inquiry_permissions;
use erp_sales::entity::sales_inquiry::SalesInquiry;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::sales_inquiry::{InquiryReadScope, SalesInquiryRepository};
use persistence_core::{Executor, Transactional};
use serde::{Deserialize, Serialize};

use super::SalesInquiryProcess;
use crate::Result;

/// 明确分摊的销售和金额；业务资格由服务端重新证明。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InquiryFeeAllocationInput {
    pub allocation_id: String,
    pub fee_id: String,
    pub sales_order_id: String,
    pub feedback_round: u32,
    pub amount: Amount,
}

/// 可重复核对的费用分摊命令。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocateInquiryFeesCommand {
    pub expected_version: u64,
    pub command_key: String,
    pub allocations: Vec<InquiryFeeAllocationInput>,
}

/// 询价来源内的最小销售摘要，不包含价格、金额、合同或附件。
#[derive(Debug, Clone, Serialize)]
pub struct InquiryFeeSalesView {
    pub id: String,
    pub order_no: String,
    pub status_label: String,
    pub eligible_for_fee_allocation: bool,
}

impl SalesInquiryProcess {
    /// 读取本询价生成的销售摘要，用于明确费用归属。
    ///
    /// `id` 为询价，`actor` 为当前具有询价详情资格的销售。返回来源台账内销售的业务编号、状态和分摊资格。询价越范围、账号失效或存储失败时拒绝。
    pub async fn fee_sales(&self, id: &str, actor: &AuditActor) -> Result<Vec<InquiryFeeSalesView>> {
        let this = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { this.fee_sales_stage(&id, &actor, executor).await })
            })
            .await
    }

    // 询价授权与台账内销售摘要读取共用原快照。
    async fn fee_sales_stage(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Vec<InquiryFeeSalesView>> {
        let (compiled, authorization) = self
            .access()
            .resolve_sales(actor, &sales_inquiry_permissions::QUERY_SALES_DETAIL, executor)
            .await?;
        let scope = InquiryReadScope::from_compiled(compiled, authorization);
        let inquiry = SalesInquiryRepository::new(&self.db)
            .find_authorized(id, &scope, executor)
            .await?
            .ok_or_else(crate::errors::messages::sales_inquiry::inquiry_not_found_or_inaccessible)?;

        let ids =
            inquiry.quantity_ledger.iter().map(|row| row.sales_order_id.clone()).collect::<HashSet<_>>();
        if ids.len() > 200 {
            return Err(crate::errors::messages::sales_inquiry::query_exceeded());
        }

        let mut items = Vec::new();
        for id in ids {
            if let Some(order) = self.db.sales_orders().find_by_id(&id, executor).await? {
                items.push(InquiryFeeSalesView {
                    id,
                    order_no: order.order_no.clone(),
                    status_label: order.commercial_status.label().to_string(),
                    eligible_for_fee_allocation: order.can_receive_inquiry_fees(),
                });
            }
        }
        items.sort_by(|a, b| (&a.order_no, &a.id).cmp(&(&b.order_no, &b.id)));

        scope.validate(executor).await?;
        Ok(items)
    }

    pub(super) async fn apply_fee_allocations(
        &self,
        inquiry: &mut SalesInquiry,
        request: &AllocateInquiryFeesCommand,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        inquiry.ensure_version(request.expected_version)?;
        if request.allocations.is_empty() || request.allocations.len() > 100 {
            return Err(crate::errors::messages::sales_inquiry::fee_invalid());
        }

        let mut ids = HashSet::new();
        for allocation in &request.allocations {
            if !ids.insert(&allocation.allocation_id) {
                return Err(crate::errors::messages::sales_inquiry::fee_duplicate());
            }

            let order = self
                .db
                .sales_orders()
                .find_by_id(&allocation.sales_order_id, executor)
                .await?
                .ok_or_else(crate::errors::messages::sales_inquiry::sales_order_not_found)?;
            if !order.can_receive_inquiry_fees() || order.customer_id.as_ref() != inquiry.customer_id {
                return Err(crate::errors::messages::sales_inquiry::inquiry_fee_blocked());
            }
            inquiry.ensure_fee_sales_attribution(
                allocation.feedback_round,
                &allocation.fee_id,
                &allocation.sales_order_id,
                Instant::now(),
            )?;

            inquiry.allocate_fee(
                &allocation.allocation_id,
                &allocation.sales_order_id,
                allocation.feedback_round,
                &allocation.fee_id,
                allocation.amount,
                Instant::now(),
            )?;
        }
        Ok(())
    }
}

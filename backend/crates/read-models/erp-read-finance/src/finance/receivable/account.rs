//! 原命令授权事务内的应收子账投影；对外读取入口归 funds_scope。
use std::collections::HashMap;

use erp_core::ids::{ReceivableAccountId, ReceivableEntryId};
use erp_core::money::Amount;
use erp_finance::dto::receivable::ReceivableEntryView;
use erp_finance::entity::receivable::{EntryDirection, ReceivableAccount, ReceivableEntry};
use erp_finance::ports::receivable::ReceivableSnapshot;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_finance::service::receivable::ReceivableService;
use erp_finance::service::receivable::mapping::{invoice_fact_views, receipt_fact_views, zero_amount};
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use super::ReceivableReadService;
use crate::Result;
use crate::finance::command_snapshot;
use crate::finance::dto::ReceivableAccountView;

impl ReceivableReadService {
    /// 生成应收子账命令结果视图时，组合应收往来子账详情视图。
    ///
    /// # 参数
    /// * `id` - 本用例已授权的实际子账 ID。
    /// * `executor` - 完成该授权的原事务执行器。
    ///
    /// # 返回
    /// 返回完整台账视图。
    ///
    /// # 错误
    /// * `NotFound` - 子账不存在
    pub async fn receivable_account_view(
        &self,
        id: String,
        executor: &mut dyn Executor,
    ) -> Result<ReceivableAccountView> {
        command_snapshot(executor)?;
        let account = self
            .db
            .receivable_accounts()
            .find_by_id(&id, executor)
            .await?
            .ok_or_else(crate::errors::receivable_account_not_found)?;

        let snapshot = load_receivable_snapshot(&self.db, &account, executor).await?;
        let entry_views = self.account_entry_views(&snapshot.entries, executor).await?;
        let receipt_facts = receipt_fact_views(&snapshot);
        let invoice_facts = invoice_fact_views(&snapshot);

        Ok(ReceivableAccountView {
            id: account.base.id.clone(),
            sales_order_id: account.sales_order_id.to_string(),
            sales_order_no: snapshot.sales_order_no.clone(),
            sales_order_revision_no: snapshot.sales_order_revision_no,
            sales_order_snapshot_at: snapshot.sales_order_snapshot_at,
            account_seq: account.account_seq,
            source_sales_order_revision_id: account.source_sales_order_revision_id.to_string(),
            current_sales_order_revision_id: snapshot.current_sales_order_revision_id.clone(),
            customer_id: account.customer_id.to_string(),
            customer_name: snapshot.customer_name.clone(),
            counterparty_party_id: account.counterparty_party_id.to_string(),
            counterparty_party_name: snapshot.counterparty_party_name.clone(),
            gross_total: account.gross_total,
            settled_total: account.settled_total,
            open_total: account.open_total,
            over_settled_total: account.over_settled_total,
            invoiceable_total: account.invoiceable_total,
            invoiced_total: account.invoiced_total,
            open_invoiceable_total: account.open_invoiceable_total,
            over_invoiced_total: account.over_invoiced_total,
            status: account.stable.status(),
            version: account.base.version,
            account_domain_version: account.base.version.to_string(),
            receipt_facts,
            invoice_facts,
            created_at: account.base.created_at,
            entries: entry_views,
        })
    }
    // 组装应收子账命令结果时，在原快照补齐分录冲销额度并映射明细。
    async fn account_entry_views(
        &self,
        entries: &[ReceivableEntry],
        executor: &mut dyn Executor,
    ) -> Result<Vec<ReceivableEntryView>> {
        let offsets = entries
            .iter()
            .filter(|entry| entry.direction == EntryDirection::Decrease)
            .map(|entry| entry.base.id.clone().into())
            .collect::<Vec<ReceivableEntryId>>();
        let mut offset_map: HashMap<String, Amount> = HashMap::new();
        for offset in self.db.receivable_entry_offsets().find_offsets_by_decreases(&offsets, executor).await?
        {
            let key = offset.increase_entry_id.to_string();
            let total = offset_map.entry(key).or_insert_with(zero_amount);
            *total = total.checked_add(offset.offset_amount);
        }

        let entry_views = entries
            .iter()
            .map(|entry| {
                let offset_total = offset_map.get(&entry.base.id).copied().unwrap_or_else(zero_amount);
                ReceivableEntryView {
                    receipt_available: None,
                    receipt_reserved: None,
                    id: entry.base.id.clone(),
                    entry_type: entry.entry_type,
                    direction: entry.direction,
                    amount: entry.amount,
                    due_date: entry.due_date,
                    source_document_id: entry.source_document_id.clone(),
                    source_sequence: entry.source_sequence,
                    posted_at: entry.posted_at,
                    offset_total,
                }
            })
            .collect();
        Ok(entry_views)
    }
}

/// 为财务销售快照取数时，读取当前销售版本、账户分录与票款分配。
///
/// # 参数
/// * `account` - 应收子账。
///
/// # 返回
/// 返回当前销售版本、账户分录与票款分配快照。
///
/// # 错误
/// 来源销售单或当前正式版本不存在、销售单缺少当前正式版本、引用的回款或发票数量与事实不符，或仓储读取失败时返回错误。
async fn load_receivable_snapshot(
    db: &Database,
    account: &ReceivableAccount,
    executor: &mut dyn Executor,
) -> Result<ReceivableSnapshot> {
    let sales_order_id = account.sales_order_id.to_string();
    let sales_order = db
        .sales_orders()
        .find_by_id(&sales_order_id, executor)
        .await?
        .ok_or_else(crate::errors::receivable_sales_order_not_found)?;
    let current_sales_order_revision_id = sales_order
        .stable
        .current_revision_id
        .ok_or_else(crate::errors::receivable_source_effective_revision_missing)?;
    let current_revision = db
        .sales_order_revisions()
        .find_by_id(&current_sales_order_revision_id, executor)
        .await?
        .ok_or_else(crate::errors::source_sales_current_revision_not_found)?;

    let account_id = ReceivableAccountId::new(account.base.id.clone());
    let facts = ReceivableService::new(db.clone()).account_records(&account_id, executor).await?;
    Ok(facts.into_snapshot(
        current_sales_order_revision_id,
        sales_order.order_no,
        current_revision.revision.revision_no,
        u64::try_from(current_revision.effective_at.unix_secs()).unwrap_or_default(),
        current_revision.customer_snapshot.customer_name,
        current_revision.settlement_party_snapshot.map(|snapshot| snapshot.settlement_party_name),
    ))
}

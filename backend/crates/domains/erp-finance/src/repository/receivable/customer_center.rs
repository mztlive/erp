//! 域 D18 `receivable` 仓储：客户对象中心的应收汇总读模型。
//!
//! `impl Repository<ReceivableAccount>` 归属应收域，由
//! `receivable.rs` 经 `customer_center` 子模块挂载；
//! 应收余额、可开票余额、逾期未核销金额和最早逾期日在 MongoDB 内按客户聚合；
//! 金额始终保持 Decimal128，不经过二进制浮点数。

use std::str::FromStr;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::time::BusinessDate;
use erp_core::money::Amount;
use mongodb::Database;
use mongodb::bson::{Bson, Decimal128, Document, doc};
use persistence_core::{Executor, Result, aggregate};
use serde::Deserialize;

use crate::entity::receivable::{AllocationAction, EntryDirection, ReceivableAccount};
use crate::repository::extensions::ReceivableExt;

const RECEIVABLE_ENTRIES: &str = <Database as ReceivableExt>::RECEIVABLE_ENTRIES;
const RECEIVABLE_ENTRY_OFFSETS: &str = <Database as ReceivableExt>::RECEIVABLE_ENTRY_OFFSETS;
const RECEIPT_ALLOCATIONS: &str = <Database as ReceivableExt>::RECEIPT_ALLOCATIONS;

/// 客户中心应收汇总行；金额保持定点数值。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CustomerCenterReceivableRow {
    pub receivable_balance: Amount,
    pub overdue_amount: Amount,
    pub open_invoiceable_total: Amount,
    pub earliest_overdue_date: Option<BusinessDate>,
}

#[allow(async_fn_in_trait)]
pub trait ReceivableAccountCustomerCenterExt {
    /// 查询指定客户的应收跨账户汇总。
    /// 返回余额、逾期和可开票汇总；无账户时返回全零汇总。
    /// 传播数据库聚合或定点数值反序列化失败。
    /// 调用边界：仅查询本域的应收子账、分录、抵销和实际回款核销集合；调用方负责客户及子账授权。
    ///
    /// 输入约定：
    /// - `customer_id`：已授权客户 ID
    /// - `account_ids`：已按应收来源范围证明的子账 ID，空集不得查询全客户
    /// - `today`：服务端业务日期；逾期上界不接受客户端输入
    async fn customer_center_receivable(
        &self,
        customer_id: &str,
        account_ids: &[String],
        today: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<CustomerCenterReceivableRow>;
}

impl ReceivableAccountCustomerCenterExt for persistence_core::Repository<'_, ReceivableAccount> {
    async fn customer_center_receivable(
        &self,
        customer_id: &str,
        account_ids: &[String],
        today: BusinessDate,
        executor: &mut dyn Executor,
    ) -> Result<CustomerCenterReceivableRow> {
        let pipeline = receivable_pipeline(customer_id, account_ids, &today.to_string());
        let collection = self.collection();
        let rows =
            aggregate::rows(&collection.clone_with_type::<CustomerCenterReceivableRow>(), pipeline, executor)
                .await?;
        rows.into_iter().next().map_or_else(zero_summary, Ok)
    }
}

fn zero_decimal() -> Bson {
    Bson::Decimal128(Decimal128::from_str("0").expect("零必须可表示为 Decimal128"))
}

fn zero_summary() -> Result<CustomerCenterReceivableRow> {
    Ok(CustomerCenterReceivableRow {
        receivable_balance: "0".parse().expect("零必须是合法金额"),
        overdue_amount: "0".parse().expect("零必须是合法金额"),
        open_invoiceable_total: "0".parse().expect("零必须是合法金额"),
        earliest_overdue_date: None,
    })
}

// 为客户中心汇总未删除子账的开放余额、可开票余额和扣减冲销后的逾期未核销额。
fn receivable_pipeline(customer_id: &str, account_ids: &[String], today: &str) -> Vec<Document> {
    let zero = zero_decimal();
    vec![
        doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "customer_id": customer_id, "id": { "$in": account_ids } } },
        doc! { "$facet": {
            "accounts": [{ "$group": { "_id": null, "receivable_balance": { "$sum": "$open_total" }, "open_invoiceable_total": { "$sum": "$open_invoiceable_total" } } }],
            "overdue": overdue_pipeline(today, &zero),
        } },
        doc! { "$project": { "_id": 0,
            "receivable_balance": { "$ifNull": [{ "$arrayElemAt": ["$accounts.receivable_balance", 0] }, zero.clone()] },
            "open_invoiceable_total": { "$ifNull": [{ "$arrayElemAt": ["$accounts.open_invoiceable_total", 0] }, zero.clone()] },
            "overdue_amount": { "$ifNull": [{ "$arrayElemAt": ["$overdue.overdue_amount", 0] }, zero] },
            "earliest_overdue_date": { "$arrayElemAt": ["$overdue.earliest_overdue_date", 0] },
        } },
    ]
}

// 按到期增加分录扣减抵销和已核销净额，排除已结清分录后再按子账 open_total 封顶。
fn overdue_pipeline(today: &str, zero: &Bson) -> Vec<Document> {
    vec![
        doc! { "$match": { "open_total": { "$gt": zero } } },
        overdue_entries(today),
        doc! { "$unwind": "$_overdue_entries" },
        overdue_offsets(),
        overdue_receipt_allocations(),
        doc! { "$set": { "_outstanding": { "$subtract": ["$_overdue_entries.amount", { "$add": [
            { "$ifNull": [{ "$arrayElemAt": ["$_offsets.offset_total", 0] }, zero] },
            { "$ifNull": [{ "$arrayElemAt": ["$_receipt_allocations.net_allocated", 0] }, zero] },
        ] }] } } },
        doc! { "$match": { "_outstanding": { "$gt": zero } } },
        doc! { "$group": {
            "_id": "$id",
            "account_open_total": { "$first": "$open_total" },
            "account_overdue_raw": { "$sum": "$_outstanding" },
            "earliest_overdue_date": { "$min": "$_overdue_entries.due_date" },
        } },
        doc! { "$set": {
            "account_overdue": { "$min": ["$account_overdue_raw", "$account_open_total"] },
        } },
        doc! { "$match": { "account_overdue": { "$gt": zero } } },
        doc! { "$group": {
            "_id": null,
            "overdue_amount": { "$sum": "$account_overdue" },
            "earliest_overdue_date": { "$min": "$earliest_overdue_date" },
        } },
    ]
}

fn overdue_entries(today: &str) -> Document {
    doc! { "$lookup": { "from": RECEIVABLE_ENTRIES, "let": { "account_id": "$id" }, "as": "_overdue_entries",
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "direction": EntryDirection::Increase.as_str(), "due_date": { "$lt": today }, "$expr": { "$eq": ["$receivable_account_id", "$$account_id"] } } },
            { "$project": { "_id": 0, "id": 1, "amount": 1, "due_date": 1 } },
        ]
    } }
}

fn overdue_offsets() -> Document {
    doc! { "$lookup": { "from": RECEIVABLE_ENTRY_OFFSETS, "let": { "increase_entry_id": "$_overdue_entries.id" }, "as": "_offsets",
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$expr": { "$eq": ["$increase_entry_id", "$$increase_entry_id"] } } },
            { "$group": { "_id": null, "offset_total": { "$sum": "$offset_amount" } } },
        ]
    } }
}

fn overdue_receipt_allocations() -> Document {
    doc! { "$lookup": { "from": RECEIPT_ALLOCATIONS,
        "localField": "_overdue_entries.id", "foreignField": "receivable_entry_id", "as": "_receipt_allocations",
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "allocation_action": { "$in": [AllocationAction::Apply.as_str(), AllocationAction::Reverse.as_str()] },
            } },
            { "$group": { "_id": null, "net_allocated": { "$sum": { "$cond": [
                { "$eq": ["$allocation_action", AllocationAction::Apply.as_str()] },
                "$allocated_amount",
                { "$multiply": ["$allocated_amount", -1] },
            ] } } } },
        ]
    } }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};

    use super::{overdue_offsets, receivable_pipeline, zero_decimal};

    #[test]
    fn receivable_pipeline_aggregates_decimal_balances_and_offsets() {
        assert!(matches!(zero_decimal(), Bson::Decimal128(_)));
        for ids in [vec!["account-1".into()], Vec::new()] {
            let pipeline = receivable_pipeline("customer-1", &ids, "2026-08-30");
            let scope = pipeline[0].get_document("$match").unwrap();
            assert_eq!(scope.get_str("customer_id").unwrap(), "customer-1");
            assert_eq!(
                scope.get_document("id").unwrap().get_array("$in").unwrap(),
                &ids.iter().cloned().map(Bson::String).collect::<Vec<_>>()
            );
        }

        let offsets = overdue_offsets();
        let lookup = offsets.get_document("$lookup").unwrap();
        let group =
            lookup.get_array("pipeline").unwrap()[1].as_document().unwrap().get_document("$group").unwrap();
        assert_eq!(group.get_document("offset_total").unwrap().get_str("$sum").unwrap(), "$offset_amount");

        let pipeline = receivable_pipeline("customer-1", &["account-1".into()], "2026-08-30");
        let facet = pipeline[1].get_document("$facet").unwrap();
        let overdue_stages = facet.get_array("overdue").unwrap();
        // 1. 先排除 open_total <= 0 的子账，防止已归零子账计入逾期额或最早逾期日。
        let open_match = overdue_stages[0].as_document().unwrap().get_document("$match").unwrap();
        assert!(open_match.get_document("open_total").unwrap().contains_key("$gt"));
        // 2. 逐子账汇总并按 account_open_total 封顶，避免未抵销红字虚增逾期。
        let per_account_group = overdue_stages[7].as_document().unwrap().get_document("$group").unwrap();
        assert_eq!(per_account_group.get_str("_id").unwrap(), "$id");
        assert_eq!(
            per_account_group.get_document("account_open_total").unwrap().get_str("$first").unwrap(),
            "$open_total"
        );
        let cap_stage = overdue_stages[8].as_document().unwrap().get_document("$set").unwrap();
        let min_args = cap_stage.get_document("account_overdue").unwrap().get_array("$min").unwrap();
        assert_eq!(
            min_args,
            &vec![Bson::String("$account_overdue_raw".into()), Bson::String("$account_open_total".into())]
        );
        let final_group = overdue_stages[10].as_document().unwrap().get_document("$group").unwrap();
        assert_eq!(
            final_group.get_document("overdue_amount").unwrap().get_str("$sum").unwrap(),
            "$account_overdue"
        );
        assert_eq!(
            final_group.get_document("earliest_overdue_date").unwrap().get_str("$min").unwrap(),
            "$earliest_overdue_date"
        );
    }

    #[test]
    fn overdue_pipeline_excludes_paid_entries_and_restores_reversed_allocations() {
        let zero = zero_decimal();
        let stages = super::overdue_pipeline("2026-08-30", &zero);
        let lookup = stages[4].get_document("$lookup").unwrap();
        assert_eq!(lookup.get_str("from").unwrap(), "receipt_allocations");
        assert_eq!(lookup.get_str("localField").unwrap(), "_overdue_entries.id");
        assert_eq!(lookup.get_str("foreignField").unwrap(), "receivable_entry_id");
        let allocation_stages = lookup.get_array("pipeline").unwrap();
        assert_eq!(
            allocation_stages[0],
            Bson::Document(doc! { "$match": {
                "deleted_at": super::NOT_DELETED_TIMESTAMP_BSON,
                "allocation_action": { "$in": ["apply", "reverse"] },
            } })
        );
        assert_eq!(
            allocation_stages[1],
            Bson::Document(doc! { "$group": { "_id": null,
                "net_allocated": { "$sum": { "$cond": [
                    { "$eq": ["$allocation_action", "apply"] }, "$allocated_amount",
                    { "$multiply": ["$allocated_amount", -1] },
                ] } },
            } })
        );
        assert_eq!(
            stages[5],
            doc! { "$set": { "_outstanding": { "$subtract": ["$_overdue_entries.amount", { "$add": [
                { "$ifNull": [{ "$arrayElemAt": ["$_offsets.offset_total", 0] }, &zero] },
                { "$ifNull": [{ "$arrayElemAt": ["$_receipt_allocations.net_allocated", 0] }, &zero] },
            ] }] } } }
        );
        assert_eq!(stages[6], doc! { "$match": { "_outstanding": { "$gt": zero } } });
        assert_eq!(
            stages[7].get_document("$group").unwrap().get_document("earliest_overdue_date").unwrap(),
            &doc! { "$min": "$_overdue_entries.due_date" }
        );
    }
}

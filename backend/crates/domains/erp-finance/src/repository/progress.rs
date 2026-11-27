//! 应收应付共用的金额 BSON、进度管道与条件写入机制。

use std::future::Future;

use erp_core::money::Amount;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::{Executor, Repository, Result, mongo_ops};
use serde::Serialize;
use serde::de::DeserializeOwned;

// 将金额按 BSON Decimal128 形态转换（仓储层禁止任何舍入或换算）。
//
// `bson::serialize_to_bson` 默认走 human-readable 字符串形态，与实体持久化的
// Decimal128 形态不一致；这里直接构造 Decimal128，确保 `$add`/`$lte`
// 等表达式与库内金额类型一致。
// 返回 Decimal128 形态的 BSON 值。
// 金额无法表示为 Decimal128 时返回错误。
//
// 输入约定：
// - `amount`：定点金额
pub(super) fn amount_bson(amount: &Amount) -> Result<Bson> {
    Ok(Bson::Decimal128(amount.to_string().parse()?))
}

#[derive(Clone, Copy)]
pub(super) enum AccountProgress {
    Settlement,
    Invoicing,
}

// 按更新后的款票进度重算开放余额和超额，兼容缺少超额字段的存量文档。
// 核销进度同时派生子账状态。开票和收票只更新票额。
pub(super) fn progress_pipeline(
    progress: AccountProgress,
    amount: &Bson,
    increase: bool,
    updated_by: &str,
) -> Vec<Document> {
    let (progress_field, total_field, open_field, over_field) = match progress {
        AccountProgress::Settlement => ("settled_total", "$gross_total", "open_total", "over_settled_total"),
        AccountProgress::Invoicing => {
            ("invoiced_total", "$invoiceable_total", "open_invoiceable_total", "over_invoiced_total")
        },
    };
    let progress_ref = format!("${progress_field}");
    let new_progress = if increase {
        doc! { "$add": [progress_ref, amount] }
    } else {
        doc! { "$subtract": [progress_ref, amount] }
    };
    let zero = doc! { "$toDecimal": "0" };
    let non_negative = |raw: Document| doc! { "$cond": [{ "$gt": [&raw, &zero] }, &raw, &zero] };
    let new_open = non_negative(doc! { "$subtract": [total_field, &new_progress] });
    let new_over = non_negative(doc! { "$subtract": [&new_progress, total_field] });

    let mut set = doc! {
        progress_field: &new_progress,
        open_field: &new_open,
        over_field: &new_over,
        "updated_by": updated_by,
        "version": { "$add": ["$version", 1] },
        "updated_at": chrono::Local::now().timestamp(),
    };

    if matches!(progress, AccountProgress::Settlement) {
        set.insert(
            "status",
            doc! {
                "$switch": {
                    "branches": [
                        { "case": { "$gt": [&new_over, &zero] }, "then": "over_settled" },
                        { "case": { "$eq": [&new_open, &zero] }, "then": "settled" },
                        { "case": { "$eq": [&new_progress, &zero] }, "then": "open" },
                    ],
                    "default": "partially_settled",
                },
            },
        );
    }
    vec![doc! { "$set": set }]
}

/// 财务账户进度的单文档条件写入。
pub(crate) trait AccountProgressWrite: Sync {
    // 沿用调用方执行器执行条件更新，不开启或提交事务。
    // 结果：条件匹配一个账户时返回 `true`，未匹配时返回 `false`。
    // 失败条件：数据库更新失败时返回原仓储错误。
    //
    // 输入约定：
    // - `filter`：账户身份、软删除与额度条件。
    // - `pipeline`：更新进度及派生余额的聚合管道。
    // - `executor`：调用方的数据访问执行器。
    fn conditional_update(
        &self,
        filter: Document,
        pipeline: Vec<Document>,
        executor: &mut dyn Executor,
    ) -> impl Future<Output = Result<bool>> + Send;
}

impl<T> AccountProgressWrite for Repository<'_, T>
where
    T: Serialize + DeserializeOwned + Send + Sync,
{
    async fn conditional_update(
        &self,
        filter: Document,
        pipeline: Vec<Document>,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let collection = self.collection();
        let result = mongo_ops::update_one_pipeline(&collection, filter, pipeline, executor).await?;
        Ok(result.matched_count == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settlement_reversal_recalculates_both_balances_and_prioritizes_excess() {
        let amount = amount_bson(&"40.00".parse().unwrap()).unwrap();
        let pipeline = progress_pipeline(AccountProgress::Settlement, &amount, false, "actor");
        let set = pipeline[0].get_document("$set").unwrap();

        let zero = doc! { "$toDecimal": "0" };
        let remaining = doc! { "$subtract": ["$settled_total", &amount] };
        let raw_open = doc! { "$subtract": ["$gross_total", &remaining] };
        let raw_over = doc! { "$subtract": [&remaining, "$gross_total"] };
        let open = doc! { "$cond": [{ "$gt": [&raw_open, &zero] }, raw_open, &zero] };
        let over = doc! { "$cond": [{ "$gt": [&raw_over, &zero] }, raw_over, &zero] };

        assert_eq!(set.get_document("settled_total").unwrap(), &remaining);
        assert_eq!(set.get_document("open_total").unwrap(), &open);
        assert_eq!(set.get_document("over_settled_total").unwrap(), &over);
        assert_eq!(
            set.get_document("status").unwrap(),
            &doc! { "$switch": {
                "branches": [
                    { "case": { "$gt": [over, &zero] }, "then": "over_settled" },
                    { "case": { "$eq": [open, &zero] }, "then": "settled" },
                    { "case": { "$eq": [remaining, &zero] }, "then": "open" },
                ],
                "default": "partially_settled",
            } }
        );
    }
}

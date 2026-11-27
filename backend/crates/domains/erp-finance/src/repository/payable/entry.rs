use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::time::BusinessDate;
use erp_core::ids::{PayableAccountId, PayableEntryId, PurchaseReturnOrderId};
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Result, aggregate, mongo_ops};
use serde::Deserialize;

use crate::entity::payable::{
    EntryDirection, PURCHASE_RETURN_REDUCTION_SOURCE_FACT_TYPE, PURCHASE_RETURN_REDUCTION_SOURCE_SEQUENCE,
    PayableEntry, PayableEntryOffset, PayableEntryType,
};

/// 应付账户最早到期日聚合行。
#[derive(Debug, Deserialize)]
struct AccountDueDateRow {
    /// 应付账户 ID。
    #[serde(rename = "_id")]
    account_id: String,
    /// 最早到期日。
    due_date: BusinessDate,
}

/// 增加分录到期日最小投影行（FIN-R07 只投影到期日）。
#[derive(Debug, Deserialize)]
struct IncreaseDueDateRow {
    /// 到期日。
    due_date: BusinessDate,
}

#[allow(async_fn_in_trait)]
pub trait PayableEntryRepositoryExt {
    /// 按唯一过账身份读取采购退货红字分录，供同一事务核验重试。
    async fn find_purchase_return_reduction(
        &self,
        account_id: &PayableAccountId,
        return_order_id: &PurchaseReturnOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Option<PayableEntry>>;

    /// 按应付账户聚合最早分录到期日。
    /// 结果：每个存在分录的账户至多返回一个最早到期日；无分录账户不上表。
    /// 传播数据库聚合或反序列化失败。
    ///
    /// 输入约定：
    /// - `account_ids`：应付账户 ID；空集合不访问数据库
    async fn minimum_due_dates_by_accounts(
        &self,
        account_ids: &[PayableAccountId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, BusinessDate>>;

    /// 批量按子账集合取回分录（`$in` 一次取回，禁止 N+1）。
    ///
    /// 用于账龄汇总与付款核销锁定；只返回未删除分录（事实类恒未删除）。
    /// 返回全部匹配分录。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `account_ids`：应付往来子账 ID 集合
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_entries_by_accounts(
        &self,
        account_ids: &[PayableAccountId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>>;

    /// 按主键集合批量取回应付分录（`$in` 一次取回，禁止 N+1）。
    /// 返回全部匹配分录；空集合直接返回空列表。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `entry_ids`：应付分录 ID 集合
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_entries_by_ids(
        &self,
        entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>>;

    /// 按子账取回全部分录（按来源序号升序）。
    /// 返回按 `source_sequence` 升序的全部分录。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `account_id`：应付往来子账 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_entries_by_account(
        &self,
        account_id: &PayableAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>>;

    /// 按业务范围取最早增加分录到期日（FIN-R07）。
    ///
    /// 按子账过滤 `direction = increase`，只投影 `due_date`，按
    /// `(due_date, id)` 稳定升序取第一条；无增加分录时返回 `None`，
    /// 由 Service 转译既有“缺少增加分录”错误。空集不访问数据库；
    /// 查询形状由 `idx_payable_entries_account_direction_due` 覆盖。
    /// 返回确定性最早到期日；无增加分录时返回 `None`。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `account_id`：应付往来子账 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn earliest_increase_due_date(
        &self,
        account_id: &PayableAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Option<BusinessDate>>;
}

impl PayableEntryRepositoryExt for persistence_core::Repository<'_, PayableEntry> {
    async fn find_purchase_return_reduction(
        &self,
        account_id: &PayableAccountId,
        return_order_id: &PurchaseReturnOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Option<PayableEntry>> {
        let return_id = return_order_id.as_ref().trim();
        self.find_one(
            doc! {
                "payable_account_id": account_id.as_ref(),
                "source_fact_type": PURCHASE_RETURN_REDUCTION_SOURCE_FACT_TYPE,
                "source_document_id": return_id,
                "source_revision_id": return_id,
                "entry_type": PayableEntryType::PurchaseReturnReduction.as_str(),
                "source_sequence": i64::from(PURCHASE_RETURN_REDUCTION_SOURCE_SEQUENCE),
            },
            executor,
        )
        .await
    }

    async fn minimum_due_dates_by_accounts(
        &self,
        account_ids: &[PayableAccountId],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, BusinessDate>> {
        if account_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let ids = account_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        let pipeline = minimum_due_dates_for_payable_accounts(ids);
        let rows =
            aggregate::rows(&self.collection().clone_with_type::<AccountDueDateRow>(), pipeline, executor)
                .await?;
        Ok(rows.into_iter().map(|row| (row.account_id, row.due_date)).collect())
    }

    async fn find_entries_by_accounts(
        &self,
        account_ids: &[PayableAccountId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>> {
        if account_ids.is_empty() {
            return Ok(Vec::new());
        }
        let account_ids: Vec<String> = account_ids.iter().map(ToString::to_string).collect();
        self.find_many(doc! { "payable_account_id": { "$in": account_ids } }, executor).await
    }

    async fn find_entries_by_ids(
        &self,
        entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>> {
        if entry_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = entry_ids.iter().map(ToString::to_string).collect();
        self.find_many(doc! { "id": { "$in": ids } }, executor).await
    }

    async fn find_entries_by_account(
        &self,
        account_id: &PayableAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntry>> {
        self.find_many_sorted(
            doc! { "payable_account_id": account_id.to_string() },
            doc! { "source_sequence": 1 },
            executor,
        )
        .await
    }

    async fn earliest_increase_due_date(
        &self,
        account_id: &PayableAccountId,
        executor: &mut dyn Executor,
    ) -> Result<Option<BusinessDate>> {
        use crate::entity::payable::EntryDirection;
        let options = FindOptions::builder()
            .sort(doc! { "due_date": 1, "id": 1 })
            .limit(1)
            .projection(doc! { "due_date": 1 })
            .build();
        let rows = mongo_ops::find_many(
            &self.collection().clone_with_type::<IncreaseDueDateRow>(),
            doc! {
                "payable_account_id": account_id.to_string(),
                "direction": EntryDirection::Increase.as_str(),
            },
            options,
            executor,
        )
        .await?;
        Ok(rows.into_iter().next().map(|row| row.due_date))
    }
}

// 仅按增加分录计算应付账户最早到期日，避免退货红字等减少分录的入账日污染到期日。
fn minimum_due_dates_for_payable_accounts(account_ids: Vec<String>) -> Vec<Document> {
    minimum_due_dates_pipeline("payable_account_id", account_ids, Some(EntryDirection::Increase.as_str()))
}

// 组装按账户求最早到期日的聚合管道。
fn minimum_due_dates_pipeline(
    account_field: &str,
    account_ids: Vec<String>,
    direction: Option<&str>,
) -> Vec<Document> {
    let mut matched = doc! {
        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        account_field: { "$in": account_ids },
    };
    if let Some(direction) = direction {
        matched.insert("direction", direction);
    }
    vec![
        doc! { "$match": matched },
        doc! {
            "$group": {
                "_id": format!("${account_field}"),
                "due_date": { "$min": "$due_date" },
            }
        },
        doc! { "$sort": { "_id": 1 } },
    ]
}

#[allow(async_fn_in_trait)]
pub trait PayableEntryOffsetRepositoryExt {
    /// 批量读取增加分录的冲减抵销事实，避免申请详情逐行查询。
    /// 返回引用这些分录的全部抵销；空输入不访问数据库。
    /// 查询或反序列化失败时返回仓储错误。
    ///
    /// 输入约定：
    /// - `increase_entry_ids`：需要读取的增加分录身份。
    /// - `executor`：当前来源读取或付款事务执行器。
    async fn find_offsets_by_increases(
        &self,
        increase_entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>>;
    /// 按减少分录取回全部抵销（按抵销序号升序）。
    ///
    /// 用于校验「减少分录分配合计等于其金额」（数据模型 §6.9）。
    /// 返回按 `offset_sequence` 升序的抵销记录。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `decrease_entry_id`：减少分录 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_offsets_by_decrease(
        &self,
        decrease_entry_id: &PayableEntryId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>>;

    /// 按增加分录取回被冲减的抵销集合。
    ///
    /// 用于校验「累计冲减不得超额」（数据模型 §6.9）。
    /// 返回全部引用该增加分录的抵销记录。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `increase_entry_id`：增加分录 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_offsets_by_increase(
        &self,
        increase_entry_id: &PayableEntryId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>>;
}

impl PayableEntryOffsetRepositoryExt for persistence_core::Repository<'_, PayableEntryOffset> {
    async fn find_offsets_by_increases(
        &self,
        increase_entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>> {
        if increase_entry_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = increase_entry_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        self.find_many(doc! {"increase_entry_id": {"$in": ids}}, executor).await
    }
    async fn find_offsets_by_decrease(
        &self,
        decrease_entry_id: &PayableEntryId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>> {
        self.find_many_sorted(
            doc! { "decrease_entry_id": decrease_entry_id.to_string() },
            doc! { "offset_sequence": 1 },
            executor,
        )
        .await
    }

    async fn find_offsets_by_increase(
        &self,
        increase_entry_id: &PayableEntryId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PayableEntryOffset>> {
        self.find_many(doc! { "increase_entry_id": increase_entry_id.to_string() }, executor).await
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    use super::{minimum_due_dates_for_payable_accounts, minimum_due_dates_pipeline};

    #[test]
    fn minimum_due_date_pipeline_groups_one_row_per_account() {
        let pipeline = minimum_due_dates_pipeline(
            "payable_account_id",
            vec!["pa-1".to_string(), "pa-2".to_string()],
            None,
        );
        let matched = pipeline[0].get_document("$match").unwrap();
        assert_eq!(matched.get_i64("deleted_at").unwrap(), 0);
        assert!(matched.get_document("payable_account_id").is_ok());
        let group = pipeline[1].get_document("$group").unwrap();
        assert_eq!(group.get_str("_id").unwrap(), "$payable_account_id");
        assert_eq!(group.get_document("due_date").unwrap(), &doc! { "$min": "$due_date" });
    }

    #[test]
    fn payable_minimum_due_dates_only_consider_increase_entries() {
        let pipeline = minimum_due_dates_for_payable_accounts(vec!["pa-1".to_string()]);
        let matched = pipeline[0].get_document("$match").unwrap();
        assert_eq!(matched.get_str("direction").unwrap(), "increase");
    }
}

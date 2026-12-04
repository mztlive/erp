//! 审批来源查询使用的本域集合及真实外键。
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::Executor;

use super::{PayableExt, ReceivableExt};

pub const RECEIVABLE_ENTRY: (&str, &str) =
    (<Database as ReceivableExt>::RECEIVABLE_ENTRIES, "receivable_account_id");

pub const PAYABLE_ENTRY: (&str, &str) = (<Database as PayableExt>::PAYABLE_ENTRIES, "payable_account_id");

/// 退款所引用原分录的财务方向，决定应收或应付子账的来源字段。
#[derive(Clone, Copy)]
pub enum RefundEntry {
    Receivable,
    Payable,
}

impl RefundEntry {
    fn source(self) -> (&'static str, &'static str) {
        match self {
            Self::Receivable => RECEIVABLE_ENTRY,
            Self::Payable => PAYABLE_ENTRY,
        }
    }

    /// 按退款引用读取有效原分录所属账户，引用损坏或原分录已删除时返回原校验错误。
    pub async fn account(
        self,
        db: &Database,
        id: &str,
        executor: &mut dyn Executor,
    ) -> erp_identity::Result<String> {
        let rows = persistence_core::aggregate::rows(
            &db.collection::<Document>(self.source().0),
            self.account_stages(id),
            executor,
        )
        .await?;
        self.account_from(rows.first())
    }

    fn account_stages(self, id: &str) -> Vec<Document> {
        let field = self.source().1;
        vec![
            doc! { "$match": { "id": id, "deleted_at": 0 } },
            doc! { "$project": { "_id": 0, field: 1 } },
            doc! { "$limit": 1 },
        ]
    }

    fn account_from(self, row: Option<&Document>) -> erp_identity::Result<String> {
        row.and_then(|entry| entry.get_str(self.source().1).ok())
            .map(str::to_owned)
            .ok_or_else(crate::query_errors::refund_original_entry_not_found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refund_account_survives_missing_entry_amount() {
        for (source, field) in
            [(RefundEntry::Receivable, "receivable_account_id"), (RefundEntry::Payable, "payable_account_id")]
        {
            // 退款只依赖原分录与子账的关联。此金额缺失的分录保留了其所属子账。
            let row = doc! { "id":"old-entry", "deleted_at":0, "version":1, "created_at":1, "updated_at":1,
            field: "account-1", "entry_type":"original", "direction":"increase", "due_date":"2025-09-30",
            "source_fact_type":"order", "source_document_id":"order-1", "source_revision_id":"revision-1",
            "source_sequence":1, "posted_at":1 };
            assert_eq!(source.account_from(Some(&row)).unwrap(), "account-1");
            assert_eq!(
                source.account_stages("old-entry"),
                [
                    doc! { "$match": { "id": "old-entry", "deleted_at": 0 } },
                    doc! { "$project": { "_id": 0, field: 1 } },
                    doc! { "$limit": 1 },
                ]
            );
        }
    }
    #[test]
    fn missing_entry_or_invalid_account_keeps_the_refund_validation_error() {
        for (source, field) in
            [(RefundEntry::Receivable, "receivable_account_id"), (RefundEntry::Payable, "payable_account_id")]
        {
            for row in [None, Some(doc! {}), Some(doc! {field: 42}), Some(doc! {field: null})] {
                assert!(
                    matches!(source.account_from(row.as_ref()), Err(erp_identity::Error::ValidationError(message)) if message == "退款原资金分录不存在")
                );
            }
        }
    }
}

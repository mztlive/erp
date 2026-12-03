//! `purchase_receipt_line` 累计合格收货聚合（FUL-R01）。
//!
//! 入库过账路径需要「历史累计 + 本次收货不超过采购数量」中的历史累计：
//! 按采购版本行汇总采购单全部已过账、未删除入库行的合格数量。本模块在
//! 数据库内完成过滤与聚合，只返回强类型「采购版本行 → 累计合格数量」映射，
//! 不再把入库单/入库行整实体反序列化进 Service（§6.1 责任边界）。
//!
//! 索引适配：已过账入库单查询走 `idx_purchase_receipts_po_status_posted`
//! （`purchase_order_id + status + posted_at`），入库行 `$in` 走
//! `uk_purchase_receipt_lines_header_line`（`purchase_receipt_id` 前缀）；
//! 两次固定查询，访问次数不随单据或行数增长。

use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{PurchaseOrderId, PurchaseOrderRevisionLineId, PurchaseReceiptLineId};
use erp_core::money::Quantity;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Result, aggregate, mongo_ops};
use serde::Deserialize;

use crate::entity::fulfillment::PurchaseReceiptState;
use crate::repository::extensions::FulfillmentExt;

/// 已过账入库单 ID 投影行。
#[derive(Debug, Deserialize)]
struct PostedReceiptIdRow {
    /// 入库单主键。
    id: String,
}

/// 采购入库累计合格收货聚合行。
#[derive(Debug, Deserialize)]
struct QualifiedReceivedTotalRow {
    /// 采购版本行主键（聚合分组键）。
    #[serde(rename = "_id")]
    purchase_order_revision_line_id: PurchaseOrderRevisionLineId,
    /// 累计合格数量（Decimal128 求和结果）。
    total: Quantity,
}

#[derive(Debug, Deserialize)]
struct PostedReceiptLineIdRow {
    id: PurchaseReceiptLineId,
    purchase_order_revision_line_id: PurchaseOrderRevisionLineId,
}

async fn load_posted_receipt_ids(
    db: &Database,
    purchase_order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    let receipts = mongo_ops::find_many(
        &db.collection::<PostedReceiptIdRow>(<mongodb::Database as FulfillmentExt>::PURCHASE_RECEIPTS),
        doc! {
            "purchase_order_id": purchase_order_id.to_string(),
            "status": PurchaseReceiptState::Posted.as_str(),
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        },
        FindOptions::builder().projection(doc! { "id": 1 }).build(),
        executor,
    )
    .await?;
    Ok(receipts.into_iter().map(|row| row.id).collect())
}

pub(super) async fn load_posted_receipt_line_mappings(
    db: &Database,
    purchase_order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<(PurchaseReceiptLineId, PurchaseOrderRevisionLineId)>> {
    let receipt_ids = load_posted_receipt_ids(db, purchase_order_id, executor).await?;
    if receipt_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = mongo_ops::find_many(
        &db.collection::<PostedReceiptLineIdRow>(super::PURCHASE_RECEIPT_LINES),
        doc! {
            "purchase_receipt_id": { "$in": receipt_ids },
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        },
        FindOptions::builder().projection(doc! { "id": 1, "purchase_order_revision_line_id": 1 }).build(),
        executor,
    )
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.purchase_order_revision_line_id)).collect())
}

pub(super) async fn load_qualified_received_totals(
    db: &Database,
    purchase_order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<HashMap<PurchaseOrderRevisionLineId, Quantity>> {
    let receipt_ids = load_posted_receipt_ids(db, purchase_order_id, executor).await?;
    if receipt_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = aggregate::rows(
        &db.collection::<QualifiedReceivedTotalRow>(super::PURCHASE_RECEIPT_LINES),
        qualified_received_totals_pipeline(&receipt_ids),
        executor,
    )
    .await?;
    Ok(rows.into_iter().map(|row| (row.purchase_order_revision_line_id, row.total)).collect())
}

// 构造入库行累计合格收货聚合管道。
// 返回两段聚合管道：`$match` 按入库单过滤未删除行，`$group` 按采购版本行对 `qualified_quantity` 求和。
// `receipt_ids` 为已过账且未删除的入库单主键集合（非空）。
fn qualified_received_totals_pipeline(receipt_ids: &[String]) -> Vec<Document> {
    vec![
        doc! {
            "$match": {
                "purchase_receipt_id": { "$in": receipt_ids },
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            }
        },
        doc! {
            "$group": {
                "_id": "$purchase_order_revision_line_id",
                "total": { "$sum": "$qualified_quantity" },
            }
        },
    ]
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use mongodb::bson::Bson;

    use super::*;

    // 验证聚合管道只包含未删除行并按采购版本行求和合格数量。
    #[test]
    fn totals_pipeline_filters_undelted_lines_and_groups_by_revision_line() {
        let pipeline =
            qualified_received_totals_pipeline(&["receipt-1".to_string(), "receipt-2".to_string()]);
        let match_stage = pipeline[0].get_document("$match").expect("过滤阶段");
        let receipt_ids = match_stage
            .get_document("purchase_receipt_id")
            .expect("入库单主键条件")
            .get_array("$in")
            .expect("入库单主键 $in 条件");
        assert_eq!(
            receipt_ids,
            &[Bson::String("receipt-1".to_string()), Bson::String("receipt-2".to_string())]
        );
        assert_eq!(match_stage.get_i64("deleted_at").expect("未删除条件"), 0);

        let group_stage = pipeline[1].get_document("$group").expect("分组阶段");
        assert_eq!(group_stage.get_str("_id").expect("分组键"), "$purchase_order_revision_line_id");
        assert_eq!(
            group_stage.get_document("total").expect("求和字段").get_str("$sum").expect("求和表达式"),
            "$qualified_quantity"
        );
    }

    // 验证Decimal128 聚合结果可反序列化为 `Quantity`。
    #[test]
    fn row_deserializes_decimal128_total() {
        let document = doc! { "_id": "po-line-1", "total": { "$numberDecimal": "12.500000" } };
        let row: QualifiedReceivedTotalRow =
            mongodb::bson::deserialize_from_document(document).expect("合法 Decimal128 必须成功");
        assert_eq!(row.purchase_order_revision_line_id, PurchaseOrderRevisionLineId::new("po-line-1"));
        assert_eq!(row.total, Quantity::from_str("12.5").expect("合法数量"));
    }

    // 验证超精度 Decimal128 必须返回反序列化错误而非 panic。
    #[test]
    fn row_rejects_precision_overflow_without_panicking() {
        let document = doc! { "_id": "po-line-2", "total": { "$numberDecimal": "1.1234567" } };
        let result: std::result::Result<QualifiedReceivedTotalRow, mongodb::bson::error::Error> =
            mongodb::bson::deserialize_from_document(document);
        assert!(result.is_err(), "超精度 Decimal128 必须失败而非 panic");
    }
}

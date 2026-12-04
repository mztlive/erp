//! 原申请提交事务冻结精确采购生效版本、完整销售版本与允许材料身份。

use erp_core::ids::PurchaseOrderRevisionId;
use erp_finance::entity::payable::{PaymentRequestSalesSource, PaymentRequestSourceSnapshot};
use erp_procurement::dto::purchase_order::{PurchaseOrderLineView, TotalsView};
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderRevision};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::payment_paused_by_source_update;
use erp_sales::entity::sales_order::SalesOrderRevision;
use erp_sales::ports::materials::RevisionMaterialsReader;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;
use serde_json::{Value, json};

use super::source_sales::source_sales;
use crate::{Error, Result};

/// 处理采购付款申请时，冻结已证明的采购生效版本；后续草稿和当前合同不会覆盖审批材料。
///
/// # 参数
/// * `db` / `executor` - 原申请提交事务。
/// * `order` / `revision` - 已授权的采购单及其精确生效版本。
///
/// # 返回
/// 返回完整采购成本、销售成交金额与允许文件引用。
///
/// # 错误
/// 版本不属于采购、销售关系不符、主体缺失或读取失败时拒绝。
pub async fn freeze_payment_request_source(
    db: &Database,
    order: &PurchaseOrder,
    revision: &PurchaseOrderRevision,
    read_materials: RevisionMaterialsReader,
    executor: &mut dyn Executor,
) -> Result<PaymentRequestSourceSnapshot> {
    if revision.purchase_order_id.as_ref() != order.base.id
        || order.stable.current_revision_id.as_deref() != Some(revision.base.id.as_str())
        || revision.payment_subject.sales_order_id != order.sales_order_id
    {
        return Err(crate::errors::payment_purchase_revision_mismatch());
    }

    let lines = db
        .purchase_order()
        .list_revision_lines(&PurchaseOrderRevisionId::new(&revision.base.id), executor)
        .await?;
    let lines = lines.iter().map(PurchaseOrderLineView::from_revision).collect::<Vec<_>>();

    let sales_preview = source_sales(db, order, &lines, read_materials, executor).await?;
    let sales = db
        .sales_order_revisions()
        .find_by_id(&sales_preview.revision_id, executor)
        .await?
        .ok_or_else(crate::errors::payment_source_sales_revision_missing)?;
    ensure_sales_subject(&sales, order, revision)?;
    let sales_order = db
        .sales_orders()
        .find_by_id(order.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::payment_source_sales_order_missing)?;
    if sales_order.stable.current_revision_id.as_deref() != Some(sales.base.id.as_str())
        && payment_paused_by_source_update(db, &order.base.id, executor).await?
    {
        return Err(crate::errors::payment_request_source_paused());
    }

    let allowed_attachment_ids =
        sales_preview.materials.iter().map(|file| file.file_asset_id.clone()).collect();
    let sales_source = PaymentRequestSalesSource {
        sales_order_id: sales.sales_order_id.to_string(),
        sales_revision_id: sales.base.id,
        customer_id: sales_order.customer_id.to_string(),
        payer_party_id: revision.payment_subject.settlement_party_id.to_string(),
        payer_party_name: revision.payment_subject.settlement_party_name.clone(),
        preview: serde_json::to_value(sales_preview).map_err(|error| Error::Internal(error.to_string()))?,
    };
    Ok(PaymentRequestSourceSnapshot {
        purchase_preview: purchase_preview(order, revision, &lines),
        sales_sources: vec![sales_source],
        allowed_attachment_ids,
    })
}

// 核对采购付款申请边界时，采购付款主体须与其冻结的精确销售版本一致。
//
// 调用参数：
// * `sales` - 采购付款主体引用的销售版本
// * `order` / `revision` - 采购单及其生效版本
//
// 销售版本、结算主体与名称均一致时返回 `Ok(())`。
//
// 任一不一致时返回冲突。
fn ensure_sales_subject(
    sales: &SalesOrderRevision,
    order: &PurchaseOrder,
    revision: &PurchaseOrderRevision,
) -> Result<()> {
    let subject = &revision.payment_subject;
    if sales.base.id != subject.sales_order_revision_id.as_ref()
        || sales.settlement_party_id != subject.settlement_party_id
        || sales.sales_order_id != order.sales_order_id
        || sales
            .settlement_party_snapshot
            .as_ref()
            .is_none_or(|snapshot| snapshot.settlement_party_name != subject.settlement_party_name)
    {
        return Err(crate::errors::payment_purchase_subject_mismatch());
    }
    Ok(())
}

fn purchase_preview(
    order: &PurchaseOrder,
    revision: &PurchaseOrderRevision,
    lines: &[PurchaseOrderLineView],
) -> Value {
    json!({
        "purchase_order_id": order.base.id, "purchase_no": order.purchase_no,
        "revision_id": revision.base.id, "revision_no": revision.revision.revision_no,
        "supplier_id": order.supplier_id, "supplier_name": revision.supplier_snapshot.supplier_name,
        "purchase_type": order.purchase_type, "fulfillment_responsibility": order.fulfillment_responsibility,
        "payment_subject": revision.payment_subject,
        "payment_term_snapshot": revision.payment_term_snapshot,
        "totals": TotalsView::from_revision(revision), "lines": lines,
    })
}

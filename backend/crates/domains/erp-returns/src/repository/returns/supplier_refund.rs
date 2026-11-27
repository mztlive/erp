//! 供应商退款原事实 `$in` 查询。

use erp_core::ids::{PayableEntryId, PurchaseOrderId, PurchaseReturnOrderId, SupplierPaymentId};
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Repository, Result};

use super::search::originals_filter;
use crate::entity::returns::{SupplierRefund, SupplierRefundStatus};

/// 供应商退款集合仓储扩展。
#[allow(async_fn_in_trait)]
pub trait SupplierRefundRepositoryExt {
    /// 批量按原事实取回供应商退款（`$in`，用于累计冲正校验）。
    /// 返回全部匹配退款。
    /// `payment_ids` 为原付款 ID 集合（可为空）；`entry_ids` 为原应付分录 ID 集合（可为空）。
    /// 沿用调用方执行器 `executor`。
    /// 传播 MongoDB 查询或游标读取错误。
    async fn find_refunds_by_originals(
        &self,
        payment_ids: &[SupplierPaymentId],
        entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>>;

    /// 读取同采购全部审批中的退款和留抵，包括只登记退货单来源的历史记录。
    async fn pending_for_purchase(
        &self,
        purchase_id: &PurchaseOrderId,
        return_order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>>;

    /// 读取同采购全部未删除的退款和留抵记录（覆盖各状态，含只登记退货单来源的历史记录）。
    async fn list_for_purchase(
        &self,
        purchase_id: &PurchaseOrderId,
        return_order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>>;
}

impl SupplierRefundRepositoryExt for Repository<'_, SupplierRefund> {
    async fn find_refunds_by_originals(
        &self,
        payment_ids: &[SupplierPaymentId],
        entry_ids: &[PayableEntryId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>> {
        let filter = supplier_refund_originals_filter(payment_ids, entry_ids);
        self.find_many(filter, executor).await
    }

    async fn pending_for_purchase(
        &self,
        purchase_id: &PurchaseOrderId,
        return_order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>> {
        self.find_many(pending_for_purchase_filter(purchase_id, return_order_ids), executor).await
    }

    async fn list_for_purchase(
        &self,
        purchase_id: &PurchaseOrderId,
        return_order_ids: &[PurchaseReturnOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SupplierRefund>> {
        self.find_many(for_purchase_filter(purchase_id, return_order_ids), executor).await
    }
}

fn for_purchase_filter(
    purchase_id: &PurchaseOrderId,
    return_order_ids: &[PurchaseReturnOrderId],
) -> Document {
    if return_order_ids.is_empty() {
        return doc! { "source_purchase_order_id": purchase_id.as_ref() };
    }
    let ids = return_order_ids.iter().map(AsRef::as_ref).collect::<Vec<_>>();
    doc! {
        "$or": [
            { "source_purchase_order_id": purchase_id.as_ref() },
            { "source_purchase_order_id": null, "purchase_return_order_id": { "$in": ids } },
        ],
    }
}

// 新退款登记采购来源；存量退款可能只记录采购退货单，仍需计入在途额度。
fn pending_for_purchase_filter(
    purchase_id: &PurchaseOrderId,
    return_order_ids: &[PurchaseReturnOrderId],
) -> Document {
    let mut filter = for_purchase_filter(purchase_id, return_order_ids);
    filter.insert("status", SupplierRefundStatus::InApproval.as_str());
    filter
}

// 保留原事实筛选：两个来源集合都非空时同时匹配，都为空时交给基础仓储查询全部未删除事实。
fn supplier_refund_originals_filter(
    payment_ids: &[SupplierPaymentId],
    entry_ids: &[PayableEntryId],
) -> Document {
    originals_filter(payment_ids, "original_payment_id", entry_ids, "original_payable_entry_id")
}

#[cfg(test)]
mod original_lookup_contract {
    use erp_core::ids::{PayableEntryId, PurchaseOrderId, PurchaseReturnOrderId, SupplierPaymentId};
    use mongodb::bson::{Document, doc};

    use super::{for_purchase_filter, pending_for_purchase_filter, supplier_refund_originals_filter};

    #[test]
    fn list_for_purchase_query_omits_status_and_includes_legacy_return_links() {
        let purchase = PurchaseOrderId::new("purchase");
        let returned = [PurchaseReturnOrderId::new("return-1")];
        assert_eq!(for_purchase_filter(&purchase, &[]), doc! { "source_purchase_order_id": "purchase" });
        assert_eq!(
            for_purchase_filter(&purchase, &returned),
            doc! {
                "$or": [
                    { "source_purchase_order_id": "purchase" },
                    { "source_purchase_order_id": null, "purchase_return_order_id": { "$in": ["return-1"] } },
                ],
            }
        );
    }

    #[test]
    fn pending_refund_query_includes_legacy_return_links() {
        let purchase = PurchaseOrderId::new("purchase");
        let returned = [PurchaseReturnOrderId::new("return-1")];

        assert_eq!(
            pending_for_purchase_filter(&purchase, &[]),
            doc! { "status": "IN_APPROVAL", "source_purchase_order_id": "purchase" }
        );
        assert_eq!(
            pending_for_purchase_filter(&purchase, &returned),
            doc! {
                "status": "IN_APPROVAL",
                "$or": [
                    { "source_purchase_order_id": "purchase" },
                    { "source_purchase_order_id": null, "purchase_return_order_id": { "$in": ["return-1"] } },
                ],
            }
        );
    }

    #[test]
    fn supplier_refund_sources_keep_and_and_empty_lookup() {
        let payments = [SupplierPaymentId::new("payment-1")];
        let entries = [PayableEntryId::new("entry-1")];
        assert_eq!(supplier_refund_originals_filter(&[], &[]), Document::new());
        assert_eq!(
            supplier_refund_originals_filter(&payments, &[]),
            doc! {
                "original_payment_id": { "$in": ["payment-1"] },
            }
        );
        assert_eq!(
            supplier_refund_originals_filter(&[], &entries),
            doc! {
                "original_payable_entry_id": { "$in": ["entry-1"] },
            }
        );
        assert_eq!(
            supplier_refund_originals_filter(&payments, &entries),
            doc! {
                "original_payment_id": { "$in": ["payment-1"] },
                "original_payable_entry_id": { "$in": ["entry-1"] },
            }
        );
    }
}

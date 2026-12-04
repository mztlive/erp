//! 当前变化只形成明确阻断，不替换提交时的采购、销售和银行账户依据。

use std::collections::HashMap;

use erp_core::common::time::BusinessDate;
use erp_core::money::Amount;
use erp_finance::entity::payable::{
    PayableAccount, PaymentRequestExecutionMethod, PaymentRequestSourceSnapshot, PurchasePaymentRequest,
    PurchasePaymentRequestLine,
};
use erp_finance::repository::SupplierDepositExt;
use erp_party::PartyExt;
use erp_party::repository::prelude::*;
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderStatus};
use erp_procurement::repository::purchase_source_update::payment_paused_by_source_update;
use erp_sales::entity::sales_order::SalesOrder;
use persistence_core::Executor;

use super::PurchasePaymentRequestReadService;
use crate::Result;

impl PurchasePaymentRequestReadService {
    pub(super) async fn bank_account_changed(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if let PaymentRequestExecutionMethod::SupplierDeposit { account_id } = &request.data.execution_method
        {
            let Some(snapshot) = &request.deposit_account else { return Ok(true) };
            let Some(account) = self.db.supplier_deposit_accounts().find_by_id(account_id, executor).await?
            else {
                return Ok(true);
            };
            return Ok(!account.enabled
                || account.base.id != snapshot.account_id
                || account.identity != snapshot.identity);
        }

        let Some(snapshot) = &request.payee_account else { return Ok(true) };
        let Some(account) = self.db.party_bank_accounts().find_by_id(&snapshot.account_id, executor).await?
        else {
            return Ok(true);
        };
        if account.base.version != snapshot.version || account.party_id.as_ref() != snapshot.supplier_party_id
        {
            return Ok(true);
        }
        Ok(!self
            .db
            .party_bank_accounts()
            .list_current_on(&account.party_id, BusinessDate::today(), executor)
            .await?
            .iter()
            .any(|candidate| candidate.base.id == snapshot.account_id))
    }

    pub(super) async fn source_changed(
        &self,
        request: &PurchasePaymentRequest,
        line: &PurchasePaymentRequestLine,
        order: &PurchaseOrder,
        account: &PayableAccount,
        sales_orders: &HashMap<String, SalesOrder>,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if account_source_changed(request, line, order, account) {
            return Ok(true);
        }

        for source in &line.source_snapshot.sales_sources {
            let Some(current) = sales_orders.get(&source.sales_order_id) else {
                return Ok(true);
            };
            if current.stable.current_revision_id.as_deref() != Some(source.sales_revision_id.as_str())
                && payment_paused_by_source_update(&self.db, &order.base.id, executor).await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

// 采购退货红字会下调应付总额但不切换采购版本；只要主体版本一致、未付余额仍覆盖待付额及全部占用，即不视作来源失效。
fn account_source_changed(
    request: &PurchasePaymentRequest,
    line: &PurchasePaymentRequestLine,
    order: &PurchaseOrder,
    account: &PayableAccount,
) -> bool {
    order.supplier_id.as_ref() != request.supplier_id
        || account.supplier_id.as_ref() != request.supplier_id
        || order.stable.current_revision_id.as_deref() != Some(line.purchase_revision_id.as_str())
        || account.purchase_revision_id.as_deref() != Some(line.purchase_revision_id.as_str())
        || subject_changed(
            &request.payer_party_id,
            &line.source_snapshot,
            account.settlement_party_id.as_deref(),
            account.settlement_party_name.as_deref(),
        )
        || account.gross_total < Amount::zero()
        || account.gross_total > line.gross_total
        || account.open_total < Amount::zero()
        || account.open_total < line.remaining()
        || account.payment_request_reserved_total > account.open_total
        || !matches!(
            order.stable.status,
            PurchaseOrderStatus::Effective
                | PurchaseOrderStatus::PartiallyExecuted
                | PurchaseOrderStatus::Completed
        )
}

fn subject_changed(
    payer_id: &str,
    frozen: &PaymentRequestSourceSnapshot,
    account_payer_id: Option<&str>,
    account_payer_name: Option<&str>,
) -> bool {
    // 名称证明属于各笔冻结来源；同一主体更名不要求历史名称与申请表头统一。
    account_payer_id != Some(payer_id)
        || frozen.sales_sources.is_empty()
        || frozen.sales_sources.iter().any(|source| {
            source.payer_party_id != payer_id || account_payer_name != Some(source.payer_party_name.as_str())
        })
}

#[cfg(test)]
mod tests {
    use erp_finance::entity::payable::PaymentRequestSalesSource;
    use serde_json::json;

    use super::*;

    fn source(name: &str) -> PaymentRequestSourceSnapshot {
        PaymentRequestSourceSnapshot {
            purchase_preview: json!({}),
            sales_sources: vec![PaymentRequestSalesSource {
                sales_order_id: "sales-1".into(),
                sales_revision_id: "sales-v1".into(),
                customer_id: "customer-1".into(),
                payer_party_id: "company-a".into(),
                payer_party_name: name.into(),
                preview: json!({}),
            }],
            allowed_attachment_ids: vec![],
        }
    }

    #[test]
    fn each_payable_matches_its_own_historical_name_for_one_company() {
        for name in ["我方公司原名称", "我方公司新名称"] {
            assert!(!subject_changed("company-a", &source(name), Some("company-a"), Some(name)));
        }
    }

    #[test]
    fn mismatched_company_or_own_frozen_name_blocks_source() {
        let frozen = source("我方公司原名称");
        assert!(subject_changed("company-b", &frozen, Some("company-b"), Some("我方公司原名称")));
        assert!(subject_changed("company-a", &frozen, Some("company-b"), Some("我方公司原名称")));
        assert!(subject_changed("company-a", &frozen, Some("company-a"), Some("我方公司新名称")));
        assert!(subject_changed("company-a", &frozen, Some("company-a"), None));
        let mut missing = frozen;
        missing.sales_sources.clear();
        assert!(subject_changed("company-a", &missing, Some("company-a"), Some("我方公司原名称")));
    }

    #[test]
    fn partial_purchase_return_reduction_keeps_request_fresh_while_open_total_covers_remaining() {
        use erp_core::ids::{
            PayableAccountId, PurchaseOrderId, SalesOrderId, SalesOrderRevisionId, SupplierAccountId,
            WarehouseId,
        };
        use erp_finance::entity::payable::{
            PayableAccountData, PayableSourceType, PaymentRequestLineData, PurchasePaymentRequestData,
        };
        use erp_procurement::entity::facts::PaymentTermFact;
        use erp_procurement::entity::purchase_order::{
            FulfillmentResponsibility, PurchaseOrderData, PurchaseType,
        };

        let amt = |v: &str| v.parse::<Amount>().unwrap();
        let mut order = PurchaseOrder::new(
            PurchaseOrderId::new("po-1"),
            PurchaseOrderData {
                business_org_unit_id: "procurement".into(),
                purchase_no: "PO-1".into(),
                sales_order_id: SalesOrderId::new("sales-1"),
                sales_order_revision_id: SalesOrderRevisionId::new("sales-v1"),
                creation_basis_id: "basis-1".into(),
                supplier_id: SupplierAccountId::new("supplier-1"),
                purchase_type: PurchaseType::Physical,
                payment_term_code: "POSTPAY_NET30".into(),
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                owner_user_id: "buyer-1".into(),
                target_warehouse_id: Some(WarehouseId::new("wh-1")),
            },
            "buyer-1",
            |_| Ok(PaymentTermFact::new("POSTPAY_NET30").with_days_after_delivery(30)),
        )
        .unwrap();
        order.stable.status = PurchaseOrderStatus::Effective;
        order.stable.current_revision_id = Some("po-v1".into());

        let mut account = PayableAccount::new(
            PayableAccountId::new("pa-1"),
            PayableAccountData {
                source_document_id: "po-1".into(),
                supplier_id: SupplierAccountId::new("supplier-1"),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amt("1000"),
                settled_total: Amount::zero(),
                invoiceable_total: amt("1000"),
                invoiced_total: Amount::zero(),
            },
            "buyer-1",
        )
        .unwrap();
        account.purchase_revision_id = Some("po-v1".into());
        account.settlement_party_id = Some("company-a".into());
        account.settlement_party_name = Some("我方公司".into());
        account.payment_request_reserved_total = amt("400");

        let mut request = PurchasePaymentRequest::new(
            "req-1".into(),
            PurchasePaymentRequestData {
                execution_method: Default::default(),
                supplier_id: "supplier-1".into(),
                payee_bank_account_id: "bank-1".into(),
                lines: vec![PaymentRequestLineData { payable_account_id: "pa-1".into(), amount: amt("400") }],
                desired_payment_date: BusinessDate::from_ymd(2026, 11, 27).unwrap(),
                reason: "付款".into(),
                attachment_ids: Vec::new(),
            },
            "buyer-1",
        )
        .unwrap();
        request.payer_party_id = "company-a".into();
        let line = PurchasePaymentRequestLine {
            payable_account_id: "pa-1".into(),
            purchase_order_id: "po-1".into(),
            purchase_revision_id: "po-v1".into(),
            requested_amount: amt("400"),
            paid_amount: Amount::zero(),
            closed_amount: Amount::zero(),
            gross_total: amt("1000"),
            settled_total: Amount::zero(),
            open_total: amt("1000"),
            other_reserved_total: Amount::zero(),
            payment_terms: json!({}),
            source_snapshot: source("我方公司"),
        };

        // 退货红字冲减 300 后 gross_total=700 < line.gross_total=1000，但 open_total=700 >= remaining=400：不应标为来源变化。
        account.gross_total = amt("700");
        account.open_total = amt("700");
        assert!(!account_source_changed(&request, &line, &order, &account));

        // 若 open_total 跌破待付余额（350 < 400），必须标为来源变化。
        let mut short_open = account.clone();
        short_open.open_total = amt("350");
        short_open.payment_request_reserved_total = amt("350");
        assert!(account_source_changed(&request, &line, &order, &short_open));

        // 采购版本变化或供应商变化仍必须标为来源变化。
        let mut rev_changed = order.clone();
        rev_changed.stable.current_revision_id = Some("po-v2".into());
        assert!(account_source_changed(&request, &line, &rev_changed, &account));

        let mut supplier_changed = account.clone();
        supplier_changed.supplier_id = SupplierAccountId::new("supplier-2");
        assert!(account_source_changed(&request, &line, &order, &supplier_changed));

        // 无新采购版本时 gross_total 意外高于冻结值也必须标为来源变化。
        let mut inflated = account;
        inflated.gross_total = amt("1100");
        assert!(account_source_changed(&request, &line, &order, &inflated));
    }
}

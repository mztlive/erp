//! 逐采购证明申请资格，并冻结精确生效版本、销售来源与账户。

mod funding;
use erp_approval_runtime::sales_materials::revision_materials;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::PurchaseOrderRevisionId;
use erp_finance::entity::payable::{
    PayableAccount, PayableSourceType, PaymentRequestAccountSnapshot, PaymentRequestSubmission,
    PurchasePaymentRequestLine,
};
use erp_identity::AuthorizationService;
use erp_party::PartyExt;
use erp_party::repository::prelude::PartyBankAccountRepositoryExt;
use erp_procure_to_pay::procure_to_pay::sync_payment_arrangement;
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderRevision, PurchaseOrderStatus};
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_purchase::purchase_center::payment_request_source::freeze_payment_request_source;
use erp_supplier::SupplierExt;
use erp_support::FileAssetExt;
use erp_support::authorization::files::require_owned;

use super::*;
use crate::errors::messages::finance_posting as messages;

// 按付款申请动作已授权的采购来源冻结申请依据，不再要求采购提交权限。
//
// db、executor 为原事务；sources 为本次申请动作已授权对象，request、actor 为申请及操作人。 reserve 控制是否原子占用应付金额。
//
// 返回已校验当前生效版本、金额、付款主体和账户的完整申请依据。来源不在授权结果中、业务事实变化、余额不足、附件或账户无效时拒绝。
pub(super) async fn prepare_submission(
    db: &Database,
    authorization: &AuthorizationService,
    sources: &[PurchaseOrder],
    request: &PurchasePaymentRequest,
    actor: &AuditActor,
    reserve: bool,
    executor: &mut dyn Executor,
) -> Result<PaymentRequestSubmission> {
    let mut lines = Vec::with_capacity(request.data.lines.len());
    let mut subject: Option<(String, String, String)> = None;
    for data in &request.data.lines {
        let account = db
            .payable_accounts()
            .find_by_id(&data.payable_account_id, executor)
            .await?
            .ok_or_else(|| Error::NotFound(messages::PROCUREMENT_PAYABLE_NOT_FOUND.into()))?;
        let order = authorized_source(sources, &account.source_document_id)?;
        let revision = current_revision(db, order, executor).await?;
        validate_account(&account, order, &revision, request)?;

        let payer = &revision.payment_subject;
        if subject.as_ref().is_some_and(|(id, _, _)| id != payer.settlement_party_id.as_ref()) {
            return Err(Error::ValidationError(messages::PROCUREMENT_PAYMENT_INVALID.into()));
        }
        // 表头保留首笔所选采购的冻结名称；主体归组按身份，不统一改写各来源的历史名称。
        subject.get_or_insert((
            payer.settlement_party_id.to_string(),
            payer.settlement_party_name.clone(),
            order.business_org_unit_id.clone(),
        ));

        lines.push(freeze_line(db, &account, order, &revision, data.amount, executor).await?);
        if reserve
            && !db
                .payable_accounts()
                .reserve_payment_request(&account.base.id, &data.amount, actor.id(), executor)
                .await?
        {
            return Err(Error::ConflictError(messages::PROCUREMENT_CHANGED.into()));
        }
    }

    if reserve {
        sync_reserved_arrangements(db, &lines, executor).await?;
    }

    validate_attachments(db, authorization, request, actor, executor).await?;
    let (payer_party_id, payer_party_name, org_unit_id) =
        subject.ok_or_else(|| Error::ValidationError(messages::PAYMENT_PROCUREMENT_MISSING.into()))?;
    let (payee_account, deposit_account) =
        funding::selected_accounts(db, request, &payer_party_id, reserve, executor).await?;
    ensure_company(db, &payer_party_id, executor).await?;

    Ok(PaymentRequestSubmission {
        supplier_id: request.data.supplier_id.clone(),
        payer_party_id,
        payer_party_name,
        org_unit_id: Some(org_unit_id),
        payee_account,
        deposit_account,
        lines,
    })
}

// 只复用本次申请动作已授权的精确采购对象，不以其他来源或默认对象回退。
fn authorized_source<'a>(sources: &'a [PurchaseOrder], id: &str) -> Result<&'a PurchaseOrder> {
    sources
        .iter()
        .find(|order| order.base.id == id)
        .ok_or_else(|| Error::Forbidden(messages::PROCUREMENT_PAYABLE_FORBIDDEN.into()))
}

async fn sync_reserved_arrangements(
    db: &Database,
    lines: &[PurchasePaymentRequestLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    for line in lines {
        sync_payment_arrangement(db, &line.purchase_order_id, false, executor).await?;
    }
    Ok(())
}

async fn freeze_line(
    db: &Database,
    account: &PayableAccount,
    order: &PurchaseOrder,
    revision: &PurchaseOrderRevision,
    amount: Amount,
    executor: &mut dyn Executor,
) -> Result<PurchasePaymentRequestLine> {
    Ok(PurchasePaymentRequestLine {
        payable_account_id: account.base.id.clone(),
        purchase_order_id: order.base.id.clone(),
        purchase_revision_id: revision.base.id.clone(),
        requested_amount: amount,
        paid_amount: Amount::zero(),
        closed_amount: Amount::zero(),
        gross_total: account.gross_total,
        settled_total: account.settled_total,
        open_total: account.open_total,
        other_reserved_total: account.payment_request_reserved_total,
        payment_terms: serde_json::to_value(&revision.payment_term_snapshot)
            .map_err(|e| Error::Internal(e.to_string()))?,
        source_snapshot: freeze_payment_request_source(db, order, revision, revision_materials, executor)
            .await?,
    })
}

fn validate_account(
    account: &erp_finance::entity::payable::PayableAccount,
    order: &PurchaseOrder,
    revision: &PurchaseOrderRevision,
    request: &PurchasePaymentRequest,
) -> Result<()> {
    // 采购退货红字会在不新增采购版本的情况下调减应付总额，因此允许应付总额低于等于生效版本含税额。
    if account.source_type != PayableSourceType::PurchaseOrder
        || account.supplier_id.as_ref() != request.data.supplier_id
        || order.supplier_id.as_ref() != request.data.supplier_id
        || account.gross_total < Amount::zero()
        || account.gross_total > revision.gross_amount
        || account.purchase_revision_id.as_deref() != Some(revision.base.id.as_str())
        || account.settlement_party_id.as_deref()
            != Some(revision.payment_subject.settlement_party_id.as_ref())
        || account.settlement_party_name.as_deref()
            != Some(revision.payment_subject.settlement_party_name.as_str())
    {
        return Err(Error::ConflictError(messages::PROCUREMENT_SUPPLIER_MISMATCH.into()));
    }
    if account.open_total < Amount::zero() || account.payment_request_reserved_total > account.open_total {
        return Err(Error::ConflictError(messages::PROCUREMENT_PAYABLE_FAILED.into()));
    }
    Ok(())
}

async fn current_revision(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<PurchaseOrderRevision> {
    if !matches!(
        order.stable.status,
        PurchaseOrderStatus::Effective
            | PurchaseOrderStatus::PartiallyExecuted
            | PurchaseOrderStatus::Completed
    ) {
        return Err(Error::ConflictError(messages::PROCUREMENT_PAYMENT_RESTRICTED.into()));
    }
    let revision_id = order
        .stable
        .current_revision_id
        .as_ref()
        .ok_or_else(|| Error::ConflictError(messages::PURCHASE_ORDER_RECORD_NOT_FOUND.into()))?;
    db.purchase_order()
        .find_revisions_by_ids(&[PurchaseOrderRevisionId::new(revision_id)], executor)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| Error::NotFound(messages::PROCUREMENT_EFFECTIVE_REVISION_NOT_FOUND.into()))
}

async fn selected_account(
    db: &Database,
    request: &PurchasePaymentRequest,
    lock: bool,
    executor: &mut dyn Executor,
) -> Result<PaymentRequestAccountSnapshot> {
    let supplier = db
        .supplier_accounts()
        .find_by_id(&request.data.supplier_id, executor)
        .await?
        .ok_or_else(|| Error::NotFound(messages::SUPPLIER_NOT_FOUND.into()))?;
    let accounts =
        db.party_bank_accounts().list_active_on(&supplier.party_id, BusinessDate::today(), executor).await?;
    let account = accounts
        .into_iter()
        .find(|a| a.base.id == request.data.payee_bank_account_id)
        .ok_or_else(|| Error::ConflictError(messages::COLLECTION_ACCOUNT_SUPPLIER_CONFLICT.into()))?;

    if lock
        && !db
            .party_bank_accounts()
            .lock_for_payment_request(&account.base.id, account.base.version, executor)
            .await?
    {
        return Err(Error::ConflictError(messages::COLLECTION_ACCOUNT_CHANGED.into()));
    }
    Ok(PaymentRequestAccountSnapshot {
        account_id: account.base.id,
        version: account.base.version,
        supplier_party_id: supplier.party_id.to_string(),
        account_name: account.account_name,
        bank_name: account.bank_name,
        masked_account_number: format!("********{}", account.account_number_last4),
    })
}

async fn validate_attachments(
    db: &Database,
    authorization: &AuthorizationService,
    request: &PurchasePaymentRequest,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let ids = request.data.attachment_ids.iter().map(AsRef::as_ref).collect::<Vec<&str>>();
    require_owned(authorization, actor, &ids, executor).await?;

    for id in &request.data.attachment_ids {
        let asset = db
            .file_assets()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(|| Error::NotFound(messages::ATTACHMENT_NOT_FOUND.into()))?;
        if !asset.is_usable_at(Instant::now()) {
            return Err(Error::Forbidden(messages::ATTACHMENT_UNAVAILABLE.into()));
        }
    }
    Ok(())
}

// 审批及付款重验冻结来源和账户；不读取可变销售草稿。
pub(super) async fn revalidate(
    db: &Database,
    request: &PurchasePaymentRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    funding::revalidate(db, request, executor).await?;
    ensure_company(db, &request.payer_party_id, executor).await?;

    for line in &request.lines {
        let order = db
            .purchase_orders()
            .find_by_id(&line.purchase_order_id, executor)
            .await?
            .ok_or_else(|| Error::NotFound(messages::SOURCE_PROCUREMENT_NOT_FOUND.into()))?;
        let revision = current_revision(db, &order, executor).await?;
        if order.supplier_id.as_ref() != request.supplier_id
            || revision.base.id != line.purchase_revision_id
            || revision.payment_subject.settlement_party_id.as_ref() != request.payer_party_id
        {
            return Err(Error::ConflictError(messages::PROCUREMENT_REVISION_CHANGED.into()));
        }
        current_sales::revalidate(db, &order.base.id, &revision.payment_subject, request, executor).await?;

        let account = db
            .payable_accounts()
            .find_by_id(&line.payable_account_id, executor)
            .await?
            .ok_or_else(|| Error::NotFound(messages::PROCUREMENT_PAYABLE_NOT_FOUND.into()))?;
        validate_revalidated_account(&account, &revision, line, request)?;
    }
    Ok(())
}

// 采购退货红字仅下调应付总额而不切换采购版本；只要主体版本未变且剩余未付额覆盖本申请待付及全部占用即允许继续执行。
fn validate_revalidated_account(
    account: &PayableAccount,
    revision: &PurchaseOrderRevision,
    line: &PurchasePaymentRequestLine,
    request: &PurchasePaymentRequest,
) -> Result<()> {
    if account.source_document_id != line.purchase_order_id
        || account.supplier_id.as_ref() != request.supplier_id
        || account.gross_total < Amount::zero()
        || account.gross_total > line.gross_total
        || account.gross_total > revision.gross_amount
        || account.purchase_revision_id.as_deref() != Some(line.purchase_revision_id.as_str())
        || account.settlement_party_id.as_deref() != Some(request.payer_party_id.as_str())
        || account.settlement_party_name.as_deref()
            != Some(revision.payment_subject.settlement_party_name.as_str())
        || account.open_total < line.remaining()
        || account.payment_request_reserved_total > account.open_total
    {
        return Err(Error::ConflictError(messages::PROCUREMENT_SOURCE_CHANGED.into()));
    }
    Ok(())
}

async fn ensure_company(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<()> {
    let party = db
        .parties()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(|| Error::ConflictError(messages::ENSURE_COMPANY_PAYMENT_NOT_FOUND.into()))?;
    if !party.is_active() || party.company_profile.is_none() {
        return Err(Error::ConflictError(messages::PROCUREMENT_PAYMENT_REQUIRED.into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{
        PurchaseOrderId, SalesOrderId, SalesOrderRevisionId, SupplierAccountId, WarehouseId,
    };
    use erp_procurement::entity::facts::PaymentTermFact;
    use erp_procurement::entity::purchase_order::{
        FulfillmentResponsibility, PurchaseOrderData, PurchaseType,
    };

    use super::*;

    fn purchase(id: &str) -> PurchaseOrder {
        let mut order = PurchaseOrder::new(
            PurchaseOrderId::new(id),
            PurchaseOrderData {
                business_org_unit_id: "procurement".into(),
                purchase_no: format!("PO-{id}"),
                sales_order_id: SalesOrderId::new("sales-1"),
                sales_order_revision_id: SalesOrderRevisionId::new("sales-revision-1"),
                creation_basis_id: format!("basis-{id}"),
                supplier_id: SupplierAccountId::new("supplier-1"),
                purchase_type: PurchaseType::Physical,
                payment_term_code: "POSTPAY_NET30".into(),
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                owner_user_id: "buyer-1".into(),
                target_warehouse_id: Some(WarehouseId::new("warehouse-1")),
            },
            "buyer-1",
            |_| Ok(PaymentTermFact::new("POSTPAY_NET30").with_days_after_delivery(30)),
        )
        .unwrap();
        order.stable.status = PurchaseOrderStatus::Effective;
        order.stable.current_revision_id = Some(format!("revision-{id}"));
        order
    }

    #[test]
    fn submission_reuses_the_exact_source_authorized_for_the_payment_action() {
        let sources = [purchase("purchase-2"), purchase("purchase-1")];
        let order = authorized_source(&sources, "purchase-1").unwrap();
        assert_eq!(order.base.id, "purchase-1");
        assert_eq!(order.owner_user_id.as_deref(), Some("buyer-1"));
        assert_eq!(order.stable.status, PurchaseOrderStatus::Effective);
        assert_eq!(order.stable.current_revision_id.as_deref(), Some("revision-purchase-1"));
    }

    #[test]
    fn submission_rejects_sources_outside_the_payment_authorization_result() {
        for sources in [Vec::new(), vec![purchase("purchase-2")]] {
            assert!(matches!(authorized_source(&sources, "purchase-1"), Err(Error::Forbidden(_))));
        }
    }

    #[test]
    fn partial_purchase_return_reduction_allows_new_and_existing_payment_requests_while_enforcing_invariants()
    {
        use erp_core::ids::{
            PartyId, PayableAccountId, PurchaseOrderRevisionId, SupplierCommercialProfileRevisionId,
        };
        use erp_finance::entity::payable::{
            PayableAccountData, PaymentRequestLineData, PaymentRequestSourceSnapshot,
            PurchasePaymentRequestData,
        };
        use erp_procurement::entity::purchase_order::{
            PaymentSubjectSnapshot, PaymentTermSnapshot, PurchaseOrderRevisionData, SupplierSnapshot,
        };
        use serde_json::json;

        let amt = |v: &str| v.parse::<Amount>().unwrap();
        let order = purchase("purchase-1");
        let revision = PurchaseOrderRevision::new(
            PurchaseOrderRevisionId::new("revision-purchase-1"),
            PurchaseOrderRevisionData {
                revision_no: 1,
                purchase_order_id: PurchaseOrderId::new("purchase-1"),
                supplier_revision_id: SupplierCommercialProfileRevisionId::new("sup-rev-1"),
                supplier_snapshot: SupplierSnapshot { supplier_name: "测试供应商".into() },
                payment_subject: PaymentSubjectSnapshot {
                    sales_order_id: SalesOrderId::new("sales-1"),
                    sales_order_revision_id: SalesOrderRevisionId::new("sales-revision-1"),
                    settlement_party_id: PartyId::new("company-1"),
                    settlement_party_name: "我方公司".into(),
                },
                payment_term_snapshot: PaymentTermSnapshot {
                    payment_term_code: "POSTPAY_NET30".into(),
                    prepay_gate: false,
                    prepay_minimum_amount: None,
                    prepay_minimum_ratio: None,
                },
                gross_amount: amt("1000.00"),
                net_amount: amt("1000.00"),
                tax_amount: Amount::zero(),
                effective_at: Instant::from_unix_secs(1),
            },
        )
        .unwrap();

        let mut account = PayableAccount::new(
            PayableAccountId::new("pa-1"),
            PayableAccountData {
                source_document_id: "purchase-1".into(),
                supplier_id: SupplierAccountId::new("supplier-1"),
                source_type: PayableSourceType::PurchaseOrder,
                gross_total: amt("1000.00"),
                settled_total: Amount::zero(),
                invoiceable_total: amt("1000.00"),
                invoiced_total: Amount::zero(),
            },
            "buyer-1",
        )
        .unwrap();
        account.purchase_revision_id = Some("revision-purchase-1".into());
        account.settlement_party_id = Some("company-1".into());
        account.settlement_party_name = Some("我方公司".into());

        let mut request = PurchasePaymentRequest::new(
            "req-1".into(),
            PurchasePaymentRequestData {
                execution_method: Default::default(),
                supplier_id: "supplier-1".into(),
                payee_bank_account_id: "bank-1".into(),
                lines: vec![PaymentRequestLineData {
                    payable_account_id: "pa-1".into(),
                    amount: amt("400.00"),
                }],
                desired_payment_date: BusinessDate::from_ymd(2026, 11, 27).unwrap(),
                reason: "部分退货后付款".into(),
                attachment_ids: Vec::new(),
            },
            "buyer-1",
        )
        .unwrap();
        request.payer_party_id = "company-1".into();

        // 1. 发生 300 部分采购退货红字后：gross_total = 700 <= revision.gross_amount = 1000，新建付款申请可通过。
        account.gross_total = amt("700.00");
        account.open_total = amt("700.00");
        assert!(validate_account(&account, &order, &revision, &request).is_ok());

        // 若应付总额意外大于采购生效版本含税额，仍必须拒绝。
        let mut inflated = account.clone();
        inflated.gross_total = amt("1000.01");
        assert!(matches!(
            validate_account(&inflated, &order, &revision, &request),
            Err(Error::ConflictError(_))
        ));

        // 若未付占用超过未付余额，仍必须拒绝。
        let mut over_reserved = account.clone();
        over_reserved.payment_request_reserved_total = amt("700.01");
        assert!(matches!(
            validate_account(&over_reserved, &order, &revision, &request),
            Err(Error::ConflictError(_))
        ));

        // 2. 已提交/批准的既有申请（冻结 line.gross_total = 1000, requested = 400）在退货冲减 300 后重验：
        // account.gross_total = 700 <= 1000 且 open_total = 700 >= remaining = 400 -> 重验通过。
        let line = PurchasePaymentRequestLine {
            payable_account_id: "pa-1".into(),
            purchase_order_id: "purchase-1".into(),
            purchase_revision_id: "revision-purchase-1".into(),
            requested_amount: amt("400.00"),
            paid_amount: Amount::zero(),
            closed_amount: Amount::zero(),
            gross_total: amt("1000.00"),
            settled_total: Amount::zero(),
            open_total: amt("1000.00"),
            other_reserved_total: Amount::zero(),
            payment_terms: json!({}),
            source_snapshot: PaymentRequestSourceSnapshot {
                purchase_preview: json!({}),
                sales_sources: Vec::new(),
                allowed_attachment_ids: Vec::new(),
            },
        };
        account.payment_request_reserved_total = amt("400.00");
        assert!(validate_revalidated_account(&account, &revision, &line, &request).is_ok());

        // 若 open_total 小于本申请待付余额（例如 350 < 400），必须拒绝。
        let mut short_open = account.clone();
        short_open.open_total = amt("350.00");
        short_open.payment_request_reserved_total = amt("350.00");
        assert!(matches!(
            validate_revalidated_account(&short_open, &revision, &line, &request),
            Err(Error::ConflictError(_))
        ));

        // 供应商、采购版本、付款主体变化或 gross_total 高于冻结值时仍必须拒绝。
        let mut wrong_supplier = account.clone();
        wrong_supplier.supplier_id = SupplierAccountId::new("supplier-2");
        assert!(validate_revalidated_account(&wrong_supplier, &revision, &line, &request).is_err());

        let mut wrong_revision = account.clone();
        wrong_revision.purchase_revision_id = Some("revision-purchase-2".into());
        assert!(validate_revalidated_account(&wrong_revision, &revision, &line, &request).is_err());

        let mut wrong_gross = account;
        wrong_gross.gross_total = amt("1000.01");
        assert!(validate_revalidated_account(&wrong_gross, &revision, &line, &request).is_err());
    }
}

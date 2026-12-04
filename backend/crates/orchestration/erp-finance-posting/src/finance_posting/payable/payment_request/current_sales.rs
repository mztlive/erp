//! 当前正式销售来源证明；销售草稿和当前可变主体不构成付款依据。

use erp_procurement::entity::purchase_order::PaymentSubjectSnapshot;
use erp_procurement::repository::purchase_source_update::payment_paused_by_source_update;
use erp_sales::repository::SalesOrderExt;

use super::*;

// 付款前在原事务对照精确采购正式版本、当前正式销售版本和申请冻结的付款主体。
// 申请按主体身份归组，表头名称不覆盖各来源的历史名称。销售版本推进后，按该采购单的依据更新记录核对是否暂停付款。
// 正式来源缺失、身份或主体不匹配，或销售减量已暂停付款时返回冲突，不以可变草稿补足依据。
pub(super) async fn revalidate(
    db: &Database,
    purchase_order_id: &str,
    frozen: &PaymentSubjectSnapshot,
    request: &PurchasePaymentRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    let sales =
        db.sales_orders().find_by_id(frozen.sales_order_id.as_ref(), executor).await?.ok_or_else(|| {
            Error::ConflictError(
                crate::errors::messages::finance_posting::PAYMENT_SALES_ORDER_ALREADY_EFFECTIVE.into(),
            )
        })?;
    let revision = db
        .sales_order_revisions()
        .find_by_id(frozen.sales_order_revision_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::ConflictError(crate::errors::messages::finance_posting::PAYMENT_SALES_ORDER_REVISION_ALREADY_EFFECTIVE_NOT_FOUND.into()))?;

    let current_revision_id = sales.stable.current_revision_id.as_deref();
    let payment_paused = current_revision_id != Some(frozen.sales_order_revision_id.as_ref())
        && payment_paused_by_source_update(db, purchase_order_id, executor).await?;
    validate(
        frozen,
        &request.payer_party_id,
        CurrentSalesFacts {
            order_id: &sales.base.id,
            current_revision_id,
            revision_id: &revision.base.id,
            revision_order_id: revision.sales_order_id.as_ref(),
            payer_party_id: revision.settlement_party_id.as_ref(),
            payer_party_name: revision
                .settlement_party_snapshot
                .as_ref()
                .map(|snapshot| snapshot.settlement_party_name.as_str()),
            payment_paused,
        },
    )
}

struct CurrentSalesFacts<'a> {
    order_id: &'a str,
    current_revision_id: Option<&'a str>,
    revision_id: &'a str,
    revision_order_id: &'a str,
    payer_party_id: &'a str,
    payer_party_name: Option<&'a str>,
    /// 销售版本已变化且采购因数量归零或减少暂停付款。
    payment_paused: bool,
}

fn validate(
    frozen: &PaymentSubjectSnapshot,
    request_payer_id: &str,
    current: CurrentSalesFacts<'_>,
) -> Result<()> {
    if current.payment_paused {
        return Err(Error::ConflictError(
            crate::errors::messages::finance_posting::SOURCE_PROCUREMENT_CONFLICT.into(),
        ));
    }
    if current.order_id != frozen.sales_order_id.as_ref()
        || current.current_revision_id.is_none()
        || current.revision_id != frozen.sales_order_revision_id.as_ref()
        || current.revision_order_id != frozen.sales_order_id.as_ref()
        || current.payer_party_id != frozen.settlement_party_id.as_ref()
        || current.payer_party_name != Some(frozen.settlement_party_name.as_str())
        || request_payer_id != frozen.settlement_party_id.as_ref()
    {
        return Err(Error::ConflictError(
            crate::errors::messages::finance_posting::PAYMENT_SOURCE_CHANGED.into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{PartyId, SalesOrderId, SalesOrderRevisionId};

    use super::*;

    fn frozen() -> PaymentSubjectSnapshot {
        PaymentSubjectSnapshot::new(
            PartyId::new("company-a"),
            "我方公司甲".into(),
            SalesOrderId::new("sales-1"),
            SalesOrderRevisionId::new("sales-v1"),
        )
        .unwrap()
    }

    fn current() -> CurrentSalesFacts<'static> {
        CurrentSalesFacts {
            order_id: "sales-1",
            current_revision_id: Some("sales-v1"),
            revision_id: "sales-v1",
            revision_order_id: "sales-1",
            payer_party_id: "company-a",
            payer_party_name: Some("我方公司甲"),
            payment_paused: false,
        }
    }

    #[test]
    fn exact_current_formal_source_authorizes_without_reading_mutable_draft() {
        validate(&frozen(), "company-a", current()).unwrap();
    }

    #[test]
    fn one_company_can_authorize_sources_with_each_historical_frozen_name() {
        let before = frozen();
        let after = PaymentSubjectSnapshot::new(
            PartyId::new("company-a"),
            "我方公司新名称".into(),
            SalesOrderId::new("sales-2"),
            SalesOrderRevisionId::new("sales-2-v1"),
        )
        .unwrap();

        validate(&before, "company-a", current()).unwrap();
        validate(
            &after,
            "company-a",
            CurrentSalesFacts {
                order_id: "sales-2",
                current_revision_id: Some("sales-2-v1"),
                revision_id: "sales-2-v1",
                revision_order_id: "sales-2",
                payer_party_id: "company-a",
                payer_party_name: Some("我方公司新名称"),
                payment_paused: false,
            },
        )
        .unwrap();
        assert_ne!(before.settlement_party_name, after.settlement_party_name);
    }

    // 销售版本推进本身不阻断付款；只有暂停付款或缺少当前版本时拒绝。
    #[test]
    fn advanced_revision_blocks_only_when_payment_paused() {
        let mut advanced = current();
        advanced.current_revision_id = Some("sales-v2");
        validate(&frozen(), "company-a", advanced).unwrap();

        let mut paused = current();
        paused.current_revision_id = Some("sales-v2");
        paused.payment_paused = true;
        assert!(matches!(validate(&frozen(), "company-a", paused), Err(Error::ConflictError(_))));

        let mut missing = current();
        missing.current_revision_id = None;
        assert!(matches!(validate(&frozen(), "company-a", missing), Err(Error::ConflictError(_))));
    }

    #[test]
    fn mismatched_formal_identity_or_company_cannot_authorize_payment() {
        let mut variants = Vec::new();
        let mut facts = current();
        facts.order_id = "unrelated-sales";
        variants.push(facts);
        let mut facts = current();
        facts.revision_id = "sales-v2";
        variants.push(facts);
        let mut facts = current();
        facts.revision_order_id = "unrelated-sales";
        variants.push(facts);
        let mut facts = current();
        facts.payer_party_id = "company-b";
        variants.push(facts);
        let mut facts = current();
        facts.payer_party_name = Some("我方公司乙");
        variants.push(facts);
        let mut facts = current();
        facts.payer_party_name = None;
        variants.push(facts);

        for facts in variants {
            assert!(matches!(validate(&frozen(), "company-a", facts), Err(Error::ConflictError(_))));
        }
        assert!(matches!(validate(&frozen(), "company-b", current()), Err(Error::ConflictError(_))));
    }
}

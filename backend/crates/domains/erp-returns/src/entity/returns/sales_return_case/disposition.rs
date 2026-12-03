//! 已验收退货的实收红字核定与留仓处置。

use erp_core::common::time::Instant;
use erp_core::money::{Amount, round_to_cent};
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};

use super::{
    ADJUSTMENT_REASON_MAX_LEN, REASON_MAX_LEN, ResolutionMode, ReturnRoute, SalesReturnCase,
    SalesReturnCaseStatus,
};
use crate::entity::returns::SalesReturnLine;

impl SalesReturnCase {
    /// 判断是否满足无实物免追偿的前提条件（有效采购退货单和待办需由调用方同事务核验）。
    pub fn can_waive_supplier_recovery(&self) -> bool {
        self.resolution_mode == ResolutionMode::ReturnRefund
            && self.return_route == ReturnRoute::NoPhysicalReturn
            && self.stable.status() == SalesReturnCaseStatus::PendingProcurement
            && self.source_purchase_order_id().is_some()
            && self.supplier_recovery_waived_at.is_none()
    }

    /// 记录无实物退回的免追偿凭据。调用方在同一事务核验有效采购退货和待办。
    pub fn confirm_waive_supplier_recovery(
        &mut self,
        at: Instant,
        actor: &str,
        note: Option<String>,
    ) -> Result<()> {
        if !self.can_waive_supplier_recovery() {
            return Err(Error::from(crate::error::messages::returns::HANDLE_SUPPLIER_DISALLOWED));
        }
        self.supplier_recovery_waived_note = normalize_optional_text(note, "免追偿说明", REASON_MAX_LEN)?;
        self.supplier_recovery_waived_at = Some(at);
        self.supplier_recovery_waived_by = Some(actor.to_owned());
        self.stable.touch(actor);
        Ok(())
    }

    /// 将尚未过账的直退或补发单退回。调用方在同一事务核验全部明细及关联履约、采购事实。
    pub fn return_by_procurement(&mut self, actor: &str, reason: &str) -> Result<()> {
        let status = self.stable.status();
        let can_return = match self.resolution_mode {
            ResolutionMode::ReturnRefund => {
                self.return_route == ReturnRoute::DirectToSupplier
                    && status == SalesReturnCaseStatus::PendingProcurement
            },
            ResolutionMode::Reship => matches!(
                status,
                SalesReturnCaseStatus::PendingProcurement
                    | SalesReturnCaseStatus::PendingWarehouseAcceptance
                    | SalesReturnCaseStatus::Processing
            ),
        };
        if !can_return || self.credit_posted_at.is_some() || self.credit_posted_amount.is_some() {
            return Err(Error::from(crate::error::messages::returns::HANDLE_PROCUREMENT_DISALLOWED));
        }
        self.procurement_return_reason = Some(normalize_required_text(
            reason.into(),
            crate::error::messages::returns::PROCUREMENT_REASON_REQUIRED,
            REASON_MAX_LEN,
            crate::error::messages::returns::PROCUREMENT_REASON_TOO_LONG,
        )?);
        self.stable.status = SalesReturnCaseStatus::Rejected;
        self.stable.touch(actor);
        Ok(())
    }

    /// 记录同一事务内的红字过账凭据。零额确认只记录凭据，调用方无需写财务分录。
    pub fn record_credit_posting(&mut self, amount: Amount, posted_at: Instant) -> Result<()> {
        if self.resolution_mode != ResolutionMode::ReturnRefund
            || !matches!(
                self.stable.status(),
                SalesReturnCaseStatus::Processing
                    | SalesReturnCaseStatus::PendingProcurement
                    | SalesReturnCaseStatus::PendingFinance
            )
            || self.credit_posted_at.is_some()
            || self.credit_posted_amount.is_some()
        {
            return Err(Error::from(crate::error::messages::returns::HANDLE_RECORD_DISALLOWED));
        }
        let approved = self
            .credit_amount
            .ok_or_else(|| Error::from(crate::error::messages::returns::HANDLE_APPROVAL_MISSING))?;
        if amount < Amount::zero() || amount > approved {
            return Err(Error::from(crate::error::messages::returns::AMOUNT_APPROVAL_DISALLOWED));
        }
        self.credit_posted_amount = Some(amount);
        self.credit_posted_at = Some(posted_at);
        Ok(())
    }

    /// 保存少收确认依据，调用方须在同一事务核定金额并记录相应过账凭据。
    pub fn record_credit_posting_adjustment(&mut self, reason: Option<String>) -> Result<()> {
        if self.credit_posted_at.is_none() || self.stable.status() != SalesReturnCaseStatus::Processing {
            return Err(Error::from(
                crate::error::messages::returns::RECORD_CREDIT_POSTING_ADJUSTMENT_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        self.credit_posted_adjustment_reason =
            normalize_optional_text(reason, "金额调整说明", ADJUSTMENT_REASON_MAX_LEN)?;
        Ok(())
    }

    /// 按实收入库量核定少收的红字金额，默认金额受审批上限约束。
    pub fn short_receipt_credit_amount(
        &self,
        lines: &[SalesReturnLine],
        amount: Option<Amount>,
        adjustment_reason: Option<&str>,
    ) -> Result<Amount> {
        if !self.has_unposted_warehouse_short_receipt(lines) {
            return Err(Error::from(
                crate::error::messages::returns::SHORT_RECEIPT_CREDIT_AMOUNT_REQUIRES_COMPLETED,
            ));
        }
        let approved = self
            .credit_amount
            .ok_or_else(|| Error::from(crate::error::messages::returns::HANDLE_APPROVAL_MISSING))?;
        if amount.is_some_and(|amount| amount <= Amount::zero() || amount > approved) {
            return Err(Error::from(crate::error::messages::returns::AMOUNT_APPROVAL_MUST_BE_POSITIVE));
        }
        if approved == Amount::zero() {
            return Ok(approved);
        }
        let default = received_credit_amount(lines)?.map(|received| received.min(approved));
        let confirmed = amount
            .or(default)
            .ok_or_else(|| Error::from(crate::error::messages::returns::RETURN_LINE_APPROVAL_MISSING))?;
        if amount.is_some()
            && Some(confirmed) != default
            && adjustment_reason.is_none_or(|reason| reason.trim().is_empty())
        {
            return Err(Error::from(crate::error::messages::returns::AMOUNT_REQUIRED));
        }
        Ok(confirmed)
    }

    /// 判断售后单是否存在已验收、尚未确认红字的少收明细。
    pub fn has_unposted_warehouse_short_receipt(&self, lines: &[SalesReturnLine]) -> bool {
        self.resolution_mode == ResolutionMode::ReturnRefund
            && self.return_route == ReturnRoute::CompanyWarehouse
            && self.stable.status() == SalesReturnCaseStatus::Processing
            && self.credit_posted_at.is_none()
            && self.credit_posted_amount.is_none()
            && lines.iter().all(SalesReturnLine::is_warehouse_inspected)
            && lines.iter().any(|line| !line.is_warehouse_fully_received())
    }

    /// 判断路线与状态是否允许记录留仓处置，关联单据和验收待办需另行校验。
    pub fn can_record_keep_in_warehouse(&self) -> bool {
        self.resolution_mode == ResolutionMode::ReturnRefund
            && self.return_route == ReturnRoute::CompanyWarehouse
            && matches!(
                self.stable.status(),
                SalesReturnCaseStatus::Processing
                    | SalesReturnCaseStatus::PendingProcurement
                    | SalesReturnCaseStatus::PendingFinance
            )
            && self.keep_in_warehouse_confirmed_at.is_none()
    }

    /// 记录仓储验收后留仓自售的处置决定。关联采购退货及仓储待办由调用方同事务核验。
    pub fn confirm_keep_in_warehouse(
        &mut self,
        confirmed_at: Instant,
        confirmed_by: &str,
        note: Option<String>,
    ) -> Result<()> {
        if !self.can_record_keep_in_warehouse() {
            return Err(Error::from(
                crate::error::messages::returns::CONFIRM_KEEP_IN_WAREHOUSE_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        self.keep_in_warehouse_note = normalize_optional_text(note, "留仓备注", REASON_MAX_LEN)?;
        self.keep_in_warehouse_confirmed_at = Some(confirmed_at);
        self.keep_in_warehouse_confirmed_by = Some(confirmed_by.to_owned());
        self.stable.touch(confirmed_by);
        Ok(())
    }
}

fn received_credit_amount(lines: &[SalesReturnLine]) -> Result<Option<Amount>> {
    let mut total = Amount::zero().to_decimal();
    for line in lines {
        let quantity = line
            .received_quantity
            .ok_or_else(|| Error::from(crate::error::messages::returns::RETURN_LINE_MISSING))?
            .to_decimal();
        if quantity.is_zero() {
            continue;
        }
        let Some(unit_price) = line.reference_unit_price_gross else {
            return Ok(None);
        };
        if quantity.is_sign_negative() || unit_price.to_decimal().is_sign_negative() {
            return Err(Error::from(crate::error::messages::returns::RETURN_LINE_DISALLOWED));
        }
        let line_amount = unit_price
            .to_decimal()
            .checked_mul(quantity)
            .ok_or_else(|| Error::from(crate::error::messages::returns::AMOUNT_SCOPE_OUT_OF_RANGE))?;
        total = total
            .checked_add(round_to_cent(line_amount))
            .ok_or_else(|| Error::from(crate::error::messages::returns::AMOUNT_SCOPE_OUT_OF_RANGE))?;
    }
    Amount::try_from(total).map(Some)
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{SalesOrderLineId, SalesReturnCaseId, SalesReturnLineId, WarehouseId};

    use super::super::tests::data;
    use super::*;
    use crate::entity::returns::{QualityResult, SalesReturnLineData};

    fn inspected_line(received: &str, price: &str) -> SalesReturnLine {
        let mut line = SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: None,
                source_fulfillment_line_id: None,
                source_delivery_id: None,
                requested_quantity: "10".parse().unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: "0".parse().unwrap(),
            },
        )
        .unwrap();
        line.record_warehouse_inspection(
            WarehouseId::new("wh-1"),
            received.parse().unwrap(),
            QualityResult::Qualified,
            received.parse().unwrap(),
        )
        .unwrap();
        line.reference_unit_price_gross = Some(price.parse().unwrap());
        line
    }

    #[test]
    fn short_receipt_confirms_from_frozen_prices_and_requires_reason_for_override() {
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new("src-1"), data(), "sales").unwrap();
        case.set_credit_plan(Some("30".parse().unwrap()), Some("审批说明".into())).unwrap();
        case.stable.status = SalesReturnCaseStatus::Processing;
        let lines = [inspected_line("8", "2.25")];
        let default = case.short_receipt_credit_amount(&lines, None, None).unwrap();
        assert_eq!(default, "18".parse().unwrap());

        let override_amount = "17.50".parse().unwrap();
        assert!(case.short_receipt_credit_amount(&lines, Some(override_amount), Some("  ")).is_err());
        assert_eq!(
            case.short_receipt_credit_amount(&lines, Some(override_amount), Some("折损")).unwrap(),
            override_amount
        );
        assert!(case.short_receipt_credit_amount(&lines, Some("0".parse().unwrap()), Some("折损")).is_err());
        assert!(
            case.short_receipt_credit_amount(&lines, Some("30.01".parse().unwrap()), Some("折损")).is_err()
        );

        let now = Instant::from_unix_secs(1_700_000_001);
        case.record_credit_posting(override_amount, now).unwrap();
        case.record_credit_posting_adjustment(Some(" 折损 ".into())).unwrap();
        assert_eq!(case.credit_amount, Some("30".parse().unwrap()));
        assert_eq!(case.amount_adjustment_reason.as_deref(), Some("审批说明"));
        assert_eq!(case.credit_posted_amount, Some(override_amount));
        assert_eq!(case.credit_posted_at, Some(now));
        assert_eq!(case.credit_posted_adjustment_reason.as_deref(), Some("折损"));
        assert!(case.record_credit_posting(default, now).is_err());
        assert!(case.short_receipt_credit_amount(&lines, None, None).is_err());
    }

    #[test]
    fn short_receipt_defaults_are_capped_at_the_approved_amount_including_zero() {
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new("src-1"), data(), "sales").unwrap();
        case.set_credit_plan(Some("10".parse().unwrap()), None).unwrap();
        case.stable.status = SalesReturnCaseStatus::Processing;
        let lines = [inspected_line("8", "2.25")];
        assert_eq!(case.short_receipt_credit_amount(&lines, None, None).unwrap(), "10".parse().unwrap());
        assert_eq!(
            case.short_receipt_credit_amount(&[inspected_line("0", "2.25")], None, None).unwrap(),
            Amount::zero()
        );
        case.set_credit_plan(Some(Amount::zero()), None).unwrap();
        let zero_credit = case.short_receipt_credit_amount(&lines, None, None).unwrap();
        assert_eq!(zero_credit, Amount::zero());
        let now = Instant::from_unix_secs(1_700_000_001);
        case.record_credit_posting(zero_credit, now).unwrap();
        assert_eq!(case.credit_posted_amount, Some(Amount::zero()));
        assert_eq!(case.credit_posted_at, Some(now));
    }

    #[test]
    fn keep_in_warehouse_records_immutable_disposition_after_execution_begins() {
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new("src-1"), data(), "sales").unwrap();
        let now = Instant::from_unix_secs(1_700_000_001);
        assert!(case.confirm_keep_in_warehouse(now, "buyer", None).is_err());
        case.stable.status = SalesReturnCaseStatus::Processing;
        case.confirm_keep_in_warehouse(now, "buyer", Some(" 留仓销售 ".into())).unwrap();
        assert_eq!(case.keep_in_warehouse_confirmed_at, Some(now));
        assert_eq!(case.keep_in_warehouse_confirmed_by.as_deref(), Some("buyer"));
        assert_eq!(case.keep_in_warehouse_note.as_deref(), Some("留仓销售"));
        assert!(case.confirm_keep_in_warehouse(now, "buyer-2", None).is_err());
    }

    #[test]
    fn waive_supplier_recovery_requires_linked_no_physical_pending_procurement() {
        use super::super::SalesReturnCaseData;

        let now = Instant::from_unix_secs(1_700_000_001);
        let po = erp_core::ids::PurchaseOrderId::new("po-1");
        let make_case = |route: ReturnRoute, mode: ResolutionMode, status: SalesReturnCaseStatus| {
            let mut case = SalesReturnCase::new(
                SalesReturnCaseId::new("src-waive"),
                SalesReturnCaseData { return_route: route, resolution_mode: mode, ..data() },
                "sales",
            )
            .unwrap();
            case.stable.status = status;
            case
        };

        let mut unconfirmed = make_case(
            ReturnRoute::NoPhysicalReturn,
            ResolutionMode::ReturnRefund,
            SalesReturnCaseStatus::PendingProcurement,
        );
        assert!(!unconfirmed.can_waive_supplier_recovery());
        assert!(unconfirmed.confirm_waive_supplier_recovery(now, "buyer", None).is_err());

        let mut own_stock = make_case(
            ReturnRoute::NoPhysicalReturn,
            ResolutionMode::ReturnRefund,
            SalesReturnCaseStatus::PendingProcurement,
        );
        own_stock.set_source_purchase_order(None);
        assert!(!own_stock.can_waive_supplier_recovery());
        assert!(own_stock.confirm_waive_supplier_recovery(now, "buyer", None).is_err());

        for (route, mode, status) in [
            (
                ReturnRoute::CompanyWarehouse,
                ResolutionMode::ReturnRefund,
                SalesReturnCaseStatus::PendingProcurement,
            ),
            (
                ReturnRoute::NoPhysicalReturn,
                ResolutionMode::Reship,
                SalesReturnCaseStatus::PendingProcurement,
            ),
            (
                ReturnRoute::NoPhysicalReturn,
                ResolutionMode::ReturnRefund,
                SalesReturnCaseStatus::PendingFinance,
            ),
        ] {
            let mut bad = make_case(route, mode, status);
            bad.set_source_purchase_order(Some(po.clone()));
            assert!(!bad.can_waive_supplier_recovery());
            assert!(bad.confirm_waive_supplier_recovery(now, "buyer", None).is_err());
        }

        let mut valid = make_case(
            ReturnRoute::NoPhysicalReturn,
            ResolutionMode::ReturnRefund,
            SalesReturnCaseStatus::PendingProcurement,
        );
        valid.set_source_purchase_order(Some(po));
        assert!(valid.can_waive_supplier_recovery());
        assert!(valid.confirm_waive_supplier_recovery(now, "buyer", Some("x".repeat(513))).is_err());
        assert!(valid.can_waive_supplier_recovery());
        valid.confirm_waive_supplier_recovery(now, "buyer", Some(" 内部承担 ".into())).unwrap();
        assert!(!valid.can_waive_supplier_recovery());
        assert_eq!(valid.supplier_recovery_waived_at, Some(now));
        assert_eq!(valid.supplier_recovery_waived_by.as_deref(), Some("buyer"));
        assert_eq!(valid.supplier_recovery_waived_note.as_deref(), Some("内部承担"));
        assert!(valid.confirm_waive_supplier_recovery(now, "buyer-2", None).is_err());
    }

    #[test]
    fn return_by_procurement_guards_route_status_credit_posting_and_reason() {
        use super::super::SalesReturnCaseData;

        let make_case = |route: ReturnRoute, mode: ResolutionMode, status: SalesReturnCaseStatus| {
            let mut case = SalesReturnCase::new(
                SalesReturnCaseId::new("src-ret"),
                SalesReturnCaseData { return_route: route, resolution_mode: mode, ..data() },
                "sales",
            )
            .unwrap();
            case.stable.status = status;
            case
        };

        let mut direct = make_case(
            ReturnRoute::DirectToSupplier,
            ResolutionMode::ReturnRefund,
            SalesReturnCaseStatus::PendingProcurement,
        );
        assert!(direct.return_by_procurement("buyer", "   ").is_err());
        assert!(direct.return_by_procurement("buyer", &"r".repeat(513)).is_err());
        direct.return_by_procurement("buyer", " 供应商不同意直退 ").unwrap();
        assert_eq!(direct.stable.status(), SalesReturnCaseStatus::Rejected);
        assert_eq!(direct.procurement_return_reason.as_deref(), Some("供应商不同意直退"));

        for status in [
            SalesReturnCaseStatus::PendingProcurement,
            SalesReturnCaseStatus::PendingWarehouseAcceptance,
            SalesReturnCaseStatus::Processing,
        ] {
            let mut reship = make_case(ReturnRoute::NoPhysicalReturn, ResolutionMode::Reship, status);
            reship.return_by_procurement("buyer", "供应商断货").unwrap();
            assert_eq!(reship.stable.status(), SalesReturnCaseStatus::Rejected);
        }

        for (route, mode, status) in [
            (
                ReturnRoute::CompanyWarehouse,
                ResolutionMode::ReturnRefund,
                SalesReturnCaseStatus::PendingProcurement,
            ),
            (
                ReturnRoute::NoPhysicalReturn,
                ResolutionMode::ReturnRefund,
                SalesReturnCaseStatus::PendingProcurement,
            ),
            (ReturnRoute::DirectToSupplier, ResolutionMode::ReturnRefund, SalesReturnCaseStatus::Processing),
            (ReturnRoute::NoPhysicalReturn, ResolutionMode::Reship, SalesReturnCaseStatus::Draft),
        ] {
            assert!(make_case(route, mode, status).return_by_procurement("buyer", "原因").is_err());
        }

        let mut posted = make_case(
            ReturnRoute::DirectToSupplier,
            ResolutionMode::ReturnRefund,
            SalesReturnCaseStatus::PendingProcurement,
        );
        posted.set_credit_plan(Some("10".parse().unwrap()), None).unwrap();
        posted.record_credit_posting("10".parse().unwrap(), Instant::from_unix_secs(10)).unwrap();
        assert!(posted.return_by_procurement("buyer", "已过账不能退回").is_err());
    }
}

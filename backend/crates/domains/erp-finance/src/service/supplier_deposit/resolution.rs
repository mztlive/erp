//! 人工核验文件由组合层验证；资金结案仍须通过全账户事实与调查写屏障。

use erp_core::common::time::Instant;
use erp_core::money::Amount;
use persistence_core::Executor;

use super::{SupplierDepositService, fingerprint, identity, require_transaction};
use crate::entity::supplier_deposit::{
    DepositReconciliationResolution, DepositReleaseReceipt, DepositReleaseVerification,
    SupplierDepositReconciliation, SupplierDepositReservation, SupplierDepositUsage,
};
use crate::repository::SupplierDepositExt;
use crate::repository::supplier_deposit_query::{ledger_balance_at, usages_for_reservation};
use crate::repository::supplier_deposit_resolution::{
    ensure_account_funds_resolved, ensure_account_risk_covered, ensure_funds_window_covered,
    latest_reservation_funds_time, outstanding_reservations, unresolved_reconciliations,
};
use crate::{Error, Result};

/// 组合层已经核实原执行终态、归属和附件的释放命令。
pub struct VerifiedDepositRelease<'a> {
    pub account: &'a str,
    pub reservation_id: &'a str,
    pub expected_version: u64,
    pub operation_key: &'a str,
    pub verification: DepositReleaseVerification,
    pub last_external_fact_at: Instant,
    pub actor_id: &'a str,
}

impl SupplierDepositService {
    /// 读取原风险释放命令的永久回执，已失效附件不阻断合法原结果查询。
    /// 结果：原命令已成功时返回原占用，否则返回空。
    /// 跨账户或同键不同内容时拒绝。
    ///
    /// 输入约定：原账户、占用、稳定操作、同内容核验依据、认证人及已授权查询执行器。
    pub async fn verified_release_result(
        &self,
        account: &str,
        id: &str,
        operation: &str,
        verification: &DepositReleaseVerification,
        actor: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SupplierDepositReservation>> {
        let reservation = self.reservation(id, executor).await?;
        if reservation.account_id != account {
            return Err(crate::error::messages::supplier_deposit::reservation_account_not_found());
        }
        if let Some(receipt) = reservation.release_receipts.get(&identity(id, operation)?) {
            ensure_release_replay(receipt, verification, actor)?;
            return Ok(Some(reservation));
        }
        Ok(None)
    }

    /// 以完整平衡核对及核验附件结案原差异，最后一项结案才解除账户限制。
    /// 返回保留原差异和不可变结案回执的记录。
    /// 跨账户、陈旧版本、未决资金、来源冲突、资金范围不完整或账面不守恒时拒绝。
    ///
    /// 输入约定：`account`、`id`、`version` 为原账户、差异及所见版本；`resolution` 为服务器核验的命令。
    /// `executor` 为权限、附件、资金及审计共用的事务。
    pub async fn resolve_reconciliation(
        &self,
        account: &str,
        id: &str,
        version: u64,
        resolution: DepositReconciliationResolution,
        executor: &mut dyn Executor,
    ) -> Result<SupplierDepositReconciliation> {
        require_transaction(executor)?;
        let mut record = self.reconciliation(account, id, executor).await?;
        let mut candidate = record.clone();
        if !candidate.resolve(resolution.clone())? {
            return Ok(record);
        }

        ensure_version(record.base.version, version)?;
        let owner = self.resolution_fence(account, &resolution.operation_key, executor).await?;
        let basis = self.reconciliation(account, &resolution.balanced_reconciliation_id, executor).await?;
        record.ensure_resolution_basis(&basis, Instant::now())?;
        self.account(account, executor).await?.ensure_reconciliation_risk_observed(basis.observed_at)?;
        ensure_account_risk_covered(&self.db, account, &basis, executor).await?;
        self.recover_reviewed_funds(account, &resolution, &basis, executor).await?;
        self.ensure_resolution_funds(account, &basis, executor).await?;

        record.resolve(resolution)?;
        self.db.supplier_deposit_reconciliations().update(&mut record, executor).await?;

        let unresolved = unresolved_reconciliations(&self.db, account, executor).await?;
        let mut funds = self.account(account, executor).await?;
        funds.reconciliation_required = !unresolved.is_empty();
        self.db.supplier_deposit_accounts().update(&mut funds, executor).await?;

        self.release_resolution_fence(account, &owner, executor).await?;
        Ok(record)
    }

    /// 依据已经核实的执行终态和文件释放服务器计算的全部未使用尾款。
    /// 返回不可变释放回执；同操作同载荷重放不再次释放。
    /// 原执行未结清、核对早于外部事实、未决资金、版本变化或余额不守恒时拒绝。
    ///
    /// 输入约定：原账户、占用及版本、稳定操作、服务器核验依据、最后外部事实时刻及执行人。
    /// `executor` 包含原执行版本写屏障、资金释放和审计。
    pub async fn release_verified_reservation(
        &self,
        command: VerifiedDepositRelease<'_>,
        executor: &mut dyn Executor,
    ) -> Result<SupplierDepositReservation> {
        let VerifiedDepositRelease {
            account,
            reservation_id: id,
            expected_version: version,
            operation_key: operation,
            verification,
            last_external_fact_at,
            actor_id: actor,
        } = command;
        require_transaction(executor)?;
        let reservation = self.reservation(id, executor).await?;
        if reservation.account_id != account {
            return Err(crate::error::messages::supplier_deposit::reservation_account_not_found());
        }
        let operation_key = identity(id, operation)?;
        if let Some(receipt) = reservation.release_receipts.get(&operation_key) {
            ensure_release_replay(receipt, &verification, actor)?;
            return Ok(reservation);
        }

        ensure_version(reservation.base.version, version)?;
        let owner = self.resolution_fence(account, operation, executor).await?;
        let basis = self.reconciliation(account, &verification.reconciliation_id, executor).await?;
        basis.ensure_resolution_basis(&basis, Instant::now())?;
        self.account(account, executor).await?.ensure_reconciliation_risk_observed(basis.observed_at)?;
        ensure_account_risk_covered(&self.db, account, &basis, executor).await?;
        self.ensure_resolution_funds(account, &basis, executor).await?;

        let usages = usages_for_reservation(&self.db, id, executor).await?;
        let amount = reservation.verified_release_amount(&usages, verification.reason)?;
        let started = i64::try_from(reservation.base.created_at)
            .map_err(|_| crate::error::messages::supplier_deposit::reservation_start_out_of_range())?;
        if basis.covered_from > Instant::try_from_unix_secs(started)? {
            return Err(crate::error::messages::supplier_deposit::reservation_start_blocked());
        }
        self.ensure_release_cutoff(&usages, &basis, last_external_fact_at, executor).await?;

        let reference = format!("risk-verification:{}", fingerprint(&(id, operation, &verification))?);
        let mut result =
            self.release_reservation(id, operation, amount, Some(reference), actor, executor).await?;
        result
            .release_receipts
            .get_mut(&operation_key)
            .ok_or_else(crate::error::messages::supplier_deposit::command_receipt_missing)?
            .verification = Some(verification);
        self.db.supplier_deposit_reservations().update(&mut result, executor).await?;

        self.release_resolution_fence(account, &owner, executor).await?;
        Ok(result)
    }

    async fn ensure_resolution_funds(
        &self,
        account: &str,
        basis: &SupplierDepositReconciliation,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        ensure_account_funds_resolved(&self.db, account, executor).await?;
        ensure_funds_window_covered(&self.db, account, basis.covered_from, basis.covered_until, executor)
            .await?;

        let cutoff = ledger_balance_at(&self.db, account, basis.covered_until, executor).await?;
        let current = ledger_balance_at(&self.db, account, Instant::now(), executor).await?;
        let funds = self.account(account, executor).await?;
        let reservations = outstanding_reservations(&self.db, account, executor).await?;
        let reserved = reservations.iter().try_fold(Amount::zero(), |total, value| {
            let sum = total
                .to_decimal()
                .checked_add(value.remaining()?.to_decimal())
                .ok_or_else(crate::error::messages::supplier_deposit::account_reservation_overflow)?;
            Amount::try_from(sum).map_err(Error::from)
        })?;

        if cutoff != basis.local_balance_at_cutoff
            || current != funds.book_balance
            || reserved != funds.reserved_amount
            || funds.book_balance < Amount::zero()
            || funds.available()? < Amount::zero()
        {
            return Err(crate::error::messages::supplier_deposit::account_changed());
        }
        Ok(())
    }

    async fn reconciliation(
        &self,
        account: &str,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<SupplierDepositReconciliation> {
        self.db
            .supplier_deposit_reconciliations()
            .find_by_id(id, executor)
            .await?
            .filter(|record| record.account_id == account)
            .ok_or_else(crate::error::messages::supplier_deposit::record_account_not_found)
    }

    async fn resolution_fence(
        &self,
        account: &str,
        operation: &str,
        executor: &mut dyn Executor,
    ) -> Result<(String, u64)> {
        let owner = format!("manual-resolution:{}", fingerprint(&(account, operation))?);
        let lease = self
            .claim_funds_lease(account, &owner, Instant::now(), 60, executor)
            .await?
            .ok_or_else(crate::error::messages::supplier_deposit::account_conflict)?;
        Ok((owner, lease.fencing_token))
    }

    async fn release_resolution_fence(
        &self,
        account: &str,
        owner: &(String, u64),
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.release_funds_lease(account, &owner.0, owner.1, Instant::now(), executor).await
    }

    async fn ensure_release_cutoff(
        &self,
        usages: &[SupplierDepositUsage],
        basis: &SupplierDepositReconciliation,
        last_external_fact_at: Instant,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if basis.covered_until < last_external_fact_at {
            return Err(
                crate::error::messages::supplier_deposit::basis_covered_until_last_external_fact_at_blocked(),
            );
        }
        if let Some(latest) = latest_reservation_funds_time(
            &self.db,
            &basis.account_id,
            usages.first().map(|usage| usage.reservation_id.as_str()),
            executor,
        )
        .await?
            && latest > basis.covered_until
        {
            return Err(
                crate::error::messages::supplier_deposit::latest_latest_reservation_funds_time_db_blocked(),
            );
        }
        for usage in usages {
            let entry = self
                .db
                .supplier_deposit_ledger()
                .find_by_id(&usage.ledger_entry_id, executor)
                .await?
                .ok_or_else(crate::error::messages::supplier_deposit::ensure_release_cutoff_not_found)?;
            if entry.account_id != basis.account_id || entry.evidence.occurred_at > basis.covered_until {
                return Err(crate::error::messages::supplier_deposit::entry_account_id_basis_blocked());
            }
        }
        Ok(())
    }
}

fn ensure_version(actual: u64, expected: u64) -> Result<()> {
    if actual != expected {
        return Err(crate::error::messages::supplier_deposit::record_changed());
    }
    Ok(())
}

fn ensure_release_replay(
    receipt: &DepositReleaseReceipt,
    verification: &DepositReleaseVerification,
    actor: &str,
) -> Result<()> {
    let mut expected = verification.clone();
    expected.verified_at =
        receipt.verification.as_ref().map_or(verification.verified_at, |value| value.verified_at);
    if receipt.verification.as_ref() != Some(&expected) || receipt.actor_id != actor {
        return Err(crate::error::messages::supplier_deposit::receipt_verification_as_ref_conflict());
    }
    Ok(())
}

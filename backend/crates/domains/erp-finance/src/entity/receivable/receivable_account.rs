//! `receivable_account` 应收往来子账（数据模型 §6.8）。

use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::common::stable::StableBase;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAccountId, PartyId, ReceivableAccountId, SalesOrderId, SalesOrderRevisionId};
use erp_core::money::Amount;
use erp_core::validation::normalize_optional_text;
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::entity::receivable::SalesBusinessTypeFact as BusinessType;

/// 复核证据引用最大长度。
const EVIDENCE_MAX_LEN: usize = 512;
/// 复核人标识最大长度。
const ACTOR_MAX_LEN: usize = 128;

/// 往来子账收款状态。
///
/// 优先判断超收，再按未收余额与实收总额判断结清状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceivableAccountStatus {
    /// 未结。
    Open,
    /// 部分结清。
    PartiallySettled,
    /// 已结清。
    Settled,
    /// 超收待退。
    OverSettled,
}

impl ReceivableAccountStatus {
    /// 为界面或响应展示提供应收子账结清状态的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::Open => "未结",
            Self::PartiallySettled => "部分结清",
            Self::Settled => "已结清",
            Self::OverSettled => "超收待退",
        }
    }

    /// 将应收子账结清状态转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::PartiallySettled => "partially_settled",
            Self::Settled => "settled",
            Self::OverSettled => "over_settled",
        }
    }
}

/// 历史票款复核状态，仅保留存量应收文档的反序列化兼容。
///
/// 复核功能已退役；新建与变更应收统一使用 `NotApplicable`，不生成复核任务。
/// `OpeningPending` / `Reviewed` / `SyncDeltaPending` 为历史兼容专用：反序列
/// 化仍接受，既有单测锁定其编解码稳定；新建路径见 [`Self::resolve_initial`]，
/// 任何显式携带退役状态的请求一律拒绝。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountReviewStatus {
    /// 不适用（非卡券期初应收）；新建路径唯一合法状态。
    NotApplicable,
    /// 卡券期初待复核（已退役，仅存量解码）。
    OpeningPending,
    /// 已复核（已退役，仅存量解码）。
    Reviewed,
    /// 同步差额待复核（已退役，仅存量解码）。
    SyncDeltaPending,
}

impl AccountReviewStatus {
    /// 按来源销售单业务性质返回新建应收账户的唯一合法初始状态。
    /// 结果：恒返回不适用；历史状态仅用于存量数据解码。
    ///
    /// 输入约定：
    /// - `_business_type`：来源销售单业务性质（各性质结论相同，保留参数仅为调用兼容）
    pub fn initial_for_sales_business_type(_business_type: BusinessType) -> Self {
        Self::NotApplicable
    }

    /// 派生并校验新建应收账户的唯一合法票款复核初始状态。
    ///
    /// 新建入口不接受历史待复核或已复核状态，所有销售性质均不适用复核。
    /// 结果：未携带或携带不适用时返回不适用。
    /// 携带任一已退役状态时返回错误。
    ///
    /// 输入约定：
    /// - `requested`：新建请求可选携带的复核状态
    /// - `_business_type`：来源销售单业务性质（各性质结论相同，保留参数仅为调用兼容）
    pub fn resolve_initial(requested: Option<Self>, _business_type: BusinessType) -> Result<Self> {
        match requested {
            None | Some(Self::NotApplicable) => Ok(Self::NotApplicable),
            Some(_) => Err(Error::from(crate::error::messages::receivable::RECEIVABLE_ACCOUNT_INVALID)),
        }
    }

    /// 为界面或响应展示提供应收子账审核状态的中文名称；机器筛选和存储不使用该名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotApplicable => "不适用",
            Self::OpeningPending => "卡券期初待复核",
            Self::Reviewed => "已复核",
            Self::SyncDeltaPending => "同步差额待复核",
        }
    }

    /// 将应收子账审核状态转成用于持久化和查询的稳定代码，与中文展示文案分开。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotApplicable => "not_applicable",
            Self::OpeningPending => "opening_pending",
            Self::Reviewed => "reviewed",
            Self::SyncDeltaPending => "sync_delta_pending",
        }
    }
}

/// 应收往来子账创建数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceivableAccountData {
    /// 来源销售单。
    pub sales_order_id: SalesOrderId,
    /// 往来子账序号（同一销售单内从 1 递增，客户往来身份变化时以新序号另建子账）。
    pub account_seq: u32,
    /// 企业客户经营归属（不作为资金核销相等键）。
    pub customer_id: CustomerAccountId,
    /// 收款和开票的客户企业主体；独立于销售单的我方结算主体。
    pub counterparty_party_id: PartyId,
    /// 本子账开始适用的销售版本。
    pub source_sales_order_revision_id: SalesOrderRevisionId,
    /// 旧数据兼容字段，不参与当前销售或资金处理。
    pub review_status: AccountReviewStatus,
    /// 最近一次正式复核人。
    pub reviewed_by: Option<String>,
    /// 最近一次正式复核时间。
    pub reviewed_at: Option<Instant>,
    /// 最近一次正式复核证据引用。
    pub review_evidence_reference: Option<String>,
    /// 含税应收总额。
    pub gross_total: Amount,
    /// 已核销含税总额。
    pub settled_total: Amount,
    /// 可开票含税总额。
    pub invoiceable_total: Amount,
    /// 净已开含税总额。
    pub invoiced_total: Amount,
}

/// 应收往来子账更新数据。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ReceivableAccountUpdate {
    /// 复核状态缓存；`None` 表示不修改。
    pub review_status: Option<AccountReviewStatus>,
    /// 最近复核人；`None` 表示不修改，`Some("")` 清除（仅允许配合非已复核状态）。
    pub reviewed_by: Option<String>,
    /// 最近复核时间；复核三件套（人/时间/证据）必须整体设置或整体省略。
    pub reviewed_at: Option<Instant>,
    /// 最近复核证据引用；与 `reviewed_by` 成对出现。
    pub review_evidence_reference: Option<String>,
    /// 变更后的应收含税总额；只允许权威差额事实与它在同一事务内提交。
    pub gross_total: Option<Amount>,
    /// 变更后的可开票含税总额；与 `gross_total` 共同重算开放额度。
    pub invoiceable_total: Option<Amount>,
}

/// 应收往来子账实体（稳定主表，数据模型 §6.8）。
///
/// `sales_order_id + account_seq` 唯一；未收、超收、未开与超开金额均为非负派生汇总。
/// `StableBase` 是 P0 冻结基元且未派生 `PartialEq`，因此本实体手工实现
/// `PartialEq`/`Eq`（全字段语义相等）。
#[derive(Debug, Serialize, Deserialize, Clone, Entity)]
pub struct ReceivableAccount {
    #[serde(flatten)]
    pub base: BaseModel,
    #[serde(flatten)]
    pub stable: StableBase<ReceivableAccountStatus>,
    /// 来源销售单。
    pub sales_order_id: SalesOrderId,
    /// 往来子账序号。
    pub account_seq: u32,
    /// 企业客户经营归属。
    pub customer_id: CustomerAccountId,
    /// 收款和开票往来主体。
    pub counterparty_party_id: PartyId,
    /// 本子账开始适用的销售版本。
    pub source_sales_order_revision_id: SalesOrderRevisionId,
    /// 旧数据兼容字段，不参与当前销售或资金处理。
    pub review_status: AccountReviewStatus,
    /// 最近一次正式复核人。
    pub reviewed_by: Option<String>,
    /// 最近一次正式复核时间。
    pub reviewed_at: Option<Instant>,
    /// 最近一次正式复核证据引用。
    pub review_evidence_reference: Option<String>,
    /// 含税应收总额。
    pub gross_total: Amount,
    /// 已核销含税总额。
    pub settled_total: Amount,
    /// 剩余开放含税余额。
    pub open_total: Amount,
    /// 超收待退款含税余额。
    #[serde(default = "Amount::zero")]
    pub over_settled_total: Amount,
    /// 可开票含税总额。
    pub invoiceable_total: Amount,
    /// 净已开含税总额。
    pub invoiced_total: Amount,
    /// 剩余可开票含税额度。
    pub open_invoiceable_total: Amount,
    /// 超开待红冲含税余额。
    #[serde(default = "Amount::zero")]
    pub over_invoiced_total: Amount,
}

impl PartialEq for ReceivableAccount {
    // 比较两份应收子账是否完全一致，业务字段和持久化元数据都参与比较。
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.stable.status == other.stable.status
            && self.stable.current_revision_id == other.stable.current_revision_id
            && self.stable.created_by == other.stable.created_by
            && self.stable.updated_by == other.stable.updated_by
            && self.sales_order_id == other.sales_order_id
            && self.account_seq == other.account_seq
            && self.customer_id == other.customer_id
            && self.counterparty_party_id == other.counterparty_party_id
            && self.source_sales_order_revision_id == other.source_sales_order_revision_id
            && self.review_status == other.review_status
            && self.reviewed_by == other.reviewed_by
            && self.reviewed_at == other.reviewed_at
            && self.review_evidence_reference == other.review_evidence_reference
            && self.gross_total == other.gross_total
            && self.settled_total == other.settled_total
            && self.open_total == other.open_total
            && self.over_settled_total == other.over_settled_total
            && self.invoiceable_total == other.invoiceable_total
            && self.invoiced_total == other.invoiced_total
            && self.open_invoiceable_total == other.open_invoiceable_total
            && self.over_invoiced_total == other.over_invoiced_total
    }
}

impl Eq for ReceivableAccount {}

impl ReceivableAccount {
    /// 确认销售应收时建立往来子账，从应收、已核销及已开票金额计算开放余额。
    ///
    /// 完成复核三件套（人/时间/证据）的一致性校验、金额非负与上限校验，并派生
    /// `open_total`、`open_invoiceable_total` 与 `status`。
    /// 返回新建的子账实体。
    /// 当子账序号为 0、复核三件套与复核状态不一致、金额为负或已核销/已开票
    /// 超过对应总额时返回错误。
    ///
    /// 输入约定：
    /// - `id`：实体主键（`erp_core::ids::ReceivableAccountId`）
    /// - `created_by`：创建人（账号或系统身份）
    pub fn new(
        id: ReceivableAccountId,
        data: ReceivableAccountData,
        created_by: impl Into<String>,
    ) -> Result<Self> {
        let (reviewed_by, reviewed_at, evidence) = Self::validate_review(
            data.review_status,
            data.reviewed_by,
            data.reviewed_at,
            data.review_evidence_reference,
        )?;
        if data.account_seq == 0 {
            return Err(Error::from(crate::error::messages::receivable::START_REQUIRED));
        }

        validate_non_negative_totals(
            data.gross_total,
            data.settled_total,
            data.invoiceable_total,
            data.invoiced_total,
        )?;
        validate_progress_limits(
            data.gross_total,
            data.settled_total,
            data.invoiceable_total,
            data.invoiced_total,
        )?;
        let open_total = data.gross_total.checked_sub(data.settled_total);
        let over_settled_total = Amount::zero();
        let status = derive_status(open_total, data.settled_total, over_settled_total);

        Ok(Self {
            base: BaseModel::new(id.to_string()),
            stable: StableBase::new(status, created_by),
            sales_order_id: data.sales_order_id,
            account_seq: data.account_seq,
            customer_id: data.customer_id,
            counterparty_party_id: data.counterparty_party_id,
            source_sales_order_revision_id: data.source_sales_order_revision_id,
            review_status: data.review_status,
            reviewed_by,
            reviewed_at,
            review_evidence_reference: evidence,
            gross_total: data.gross_total,
            settled_total: data.settled_total,
            open_total,
            over_settled_total,
            invoiceable_total: data.invoiceable_total,
            invoiced_total: data.invoiced_total,
            open_invoiceable_total: data.invoiceable_total.checked_sub(data.invoiced_total),
            over_invoiced_total: Amount::zero(),
        })
    }

    /// 更新子账复核缓存和财务总额。调增总额可吸收已有超收或超开，调减须满足既有款票上限。
    ///
    /// 复核三件套（人/时间/证据）必须整体设置或整体省略；`reviewed_by` /
    /// `review_evidence_reference` 传入 `Some("")` 表示清除。
    /// 当复核三件套与复核状态不一致或文本超长时返回错误。
    pub fn update(&mut self, update: ReceivableAccountUpdate, updated_by: impl Into<String>) -> Result<()> {
        let review_status = update.review_status.unwrap_or(self.review_status);
        let gross_total = update.gross_total.unwrap_or(self.gross_total);
        let invoiceable_total = update.invoiceable_total.unwrap_or(self.invoiceable_total);
        self.ensure_total_update(gross_total, invoiceable_total)?;

        let (reviewed_by, reviewed_at, evidence) = if update.reviewed_by.is_none()
            && update.reviewed_at.is_none()
            && update.review_evidence_reference.is_none()
        {
            (self.reviewed_by.clone(), self.reviewed_at, self.review_evidence_reference.clone())
        } else {
            Self::validate_review(
                review_status,
                update.reviewed_by,
                update.reviewed_at,
                update.review_evidence_reference,
            )?
        };

        self.review_status = review_status;
        self.gross_total = gross_total;
        self.invoiceable_total = invoiceable_total;
        self.recompute_totals_allowing_over();
        self.reviewed_by = reviewed_by;
        self.reviewed_at = reviewed_at;
        self.review_evidence_reference = evidence;
        self.stable.touch(updated_by);
        Ok(())
    }

    pub(super) fn ensure_total_update(&self, gross_total: Amount, invoiceable_total: Amount) -> Result<()> {
        validate_non_negative_totals(
            gross_total,
            self.settled_total,
            invoiceable_total,
            self.invoiced_total,
        )?;
        if gross_total < self.gross_total && self.settled_total > gross_total {
            let error = if self.settled_total > self.gross_total {
                crate::error::messages::receivable::refund_excess_receipt_required()
            } else {
                crate::error::messages::receivable::gross_below_settled(gross_total, self.settled_total)
            };
            return Err(error);
        }
        if invoiceable_total < self.invoiceable_total && self.invoiced_total > invoiceable_total {
            let error = if self.invoiced_total > self.invoiceable_total {
                crate::error::messages::receivable::reverse_excess_invoice_required()
            } else {
                crate::error::messages::receivable::invoiceable_below_invoiced(
                    invoiceable_total,
                    self.invoiced_total,
                )
            };
            return Err(error);
        }
        Ok(())
    }

    /// 同步款票净额与派生余额。正向增加受对应总额约束，回冲可逐笔减少已有超收或超开余额。
    ///
    /// 输入约定：
    /// - `settled_total`：重算后的已核销含税总额
    /// - `invoiced_total`：重算后的净已开含税总额
    pub fn sync_totals(
        &mut self,
        settled_total: Amount,
        invoiced_total: Amount,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        validate_non_negative_totals(
            self.gross_total,
            settled_total,
            self.invoiceable_total,
            invoiced_total,
        )?;
        validate_progress_limits(
            self.gross_total.max(self.settled_total),
            settled_total,
            self.invoiceable_total.max(self.invoiced_total),
            invoiced_total,
        )?;

        self.settled_total = settled_total;
        self.invoiced_total = invoiced_total;
        self.recompute_totals_allowing_over();
        self.stable.touch(updated_by);
        Ok(())
    }

    /// 按未收、超收均为零的收款状态判断应收是否结清。
    pub fn is_settled(&self) -> bool {
        self.stable.status() == ReceivableAccountStatus::Settled
    }

    /// 冲减退货红字的应收与可开票总额，保留实收、实开金额并重算待退款和红冲余额。
    pub fn apply_sales_return_reduction(
        &mut self,
        reduction_amount: Amount,
        updated_by: impl Into<String>,
    ) -> Result<()> {
        if reduction_amount <= Amount::zero() {
            return Err(Error::from(crate::error::messages::receivable::APPLY_SALES_RETURN_REDUCTION_SALES_RETURN_AMOUNT_MUST_BE_POSITIVE));
        }
        if reduction_amount > self.gross_total || reduction_amount > self.invoiceable_total {
            return Err(Error::from(crate::error::messages::receivable::SALES_RETURN_AMOUNT_EXCEEDED));
        }

        let gross_total = self.gross_total.checked_sub(reduction_amount);
        let invoiceable_total = self.invoiceable_total.checked_sub(reduction_amount);
        validate_non_negative_totals(
            gross_total,
            self.settled_total,
            invoiceable_total,
            self.invoiced_total,
        )?;
        self.gross_total = gross_total;
        self.invoiceable_total = invoiceable_total;
        self.recompute_totals_allowing_over();
        self.stable.touch(updated_by);
        Ok(())
    }

    fn recompute_totals_allowing_over(&mut self) {
        let zero = Amount::zero();
        self.open_total = self.gross_total.checked_sub(self.settled_total).max(zero);
        self.over_settled_total = self.settled_total.checked_sub(self.gross_total).max(zero);
        self.open_invoiceable_total = self.invoiceable_total.checked_sub(self.invoiced_total).max(zero);
        self.over_invoiced_total = self.invoiced_total.checked_sub(self.invoiceable_total).max(zero);
        self.stable.status = derive_status(self.open_total, self.settled_total, self.over_settled_total);
    }

    // 校验复核三件套与复核状态的一致性。
    //
    // 规则（数据模型 §6.8）：`reviewed` 状态必须携带复核人/时间/证据三件套，
    // 非 `reviewed` 状态不得携带；三件套内部必须成对出现。
    // 返回规范化后的复核三件套。
    // 三件套不完整或与复核状态矛盾时返回错误。
    //
    // 输入约定：
    // - `review_status`：复核状态
    // - `reviewed_by`：复核人
    // - `reviewed_at`：复核时间
    // - `evidence`：复核证据引用
    fn validate_review(
        review_status: AccountReviewStatus,
        reviewed_by: Option<String>,
        reviewed_at: Option<Instant>,
        evidence: Option<String>,
    ) -> Result<(Option<String>, Option<Instant>, Option<String>)> {
        let reviewed_by = normalize_optional_text(reviewed_by, "复核人", ACTOR_MAX_LEN)?;
        let evidence = normalize_optional_text(evidence, "复核证据引用", EVIDENCE_MAX_LEN)?;
        let trio_complete =
            reviewed_by.is_some() == reviewed_at.is_some() && reviewed_at.is_some() == evidence.is_some();
        if !trio_complete {
            return Err(Error::from(crate::error::messages::receivable::TIME_REQUIRED));
        }
        match review_status {
            AccountReviewStatus::Reviewed if reviewed_at.is_none() => {
                Err(Error::from(crate::error::messages::receivable::STATUS_TIME_REQUIRED))
            },
            AccountReviewStatus::NotApplicable
            | AccountReviewStatus::OpeningPending
            | AccountReviewStatus::SyncDeltaPending
                if reviewed_at.is_some() =>
            {
                Err(Error::from(crate::error::messages::receivable::STATUS_TIME_DISALLOWED))
            },
            _ => Ok((reviewed_by, reviewed_at, evidence)),
        }
    }
}

fn validate_non_negative_totals(
    gross_total: Amount,
    settled_total: Amount,
    invoiceable_total: Amount,
    invoiced_total: Amount,
) -> Result<()> {
    if gross_total.to_decimal().is_sign_negative()
        || settled_total.to_decimal().is_sign_negative()
        || invoiceable_total.to_decimal().is_sign_negative()
        || invoiced_total.to_decimal().is_sign_negative()
    {
        return Err(Error::from(crate::error::messages::shared::TOTAL_AMOUNT_DISALLOWED));
    }
    Ok(())
}

fn validate_progress_limits(
    settlement_limit: Amount,
    settled_total: Amount,
    invoicing_limit: Amount,
    invoiced_total: Amount,
) -> Result<()> {
    if settled_total > settlement_limit {
        return Err(Error::from(crate::error::messages::receivable::WRITE_OFF_RECEIVABLE_DISALLOWED));
    }
    if invoiced_total > invoicing_limit {
        return Err(Error::from(crate::error::messages::receivable::AMOUNT_INVOICING_DISALLOWED));
    }
    Ok(())
}

fn derive_status(
    open_total: Amount,
    settled_total: Amount,
    over_settled_total: Amount,
) -> ReceivableAccountStatus {
    if over_settled_total > Amount::zero() {
        ReceivableAccountStatus::OverSettled
    } else if open_total.to_decimal().is_zero() {
        ReceivableAccountStatus::Settled
    } else if settled_total.to_decimal().is_zero() {
        ReceivableAccountStatus::Open
    } else {
        ReceivableAccountStatus::PartiallySettled
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::money::Amount;

    use super::*;

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }

    fn data() -> ReceivableAccountData {
        ReceivableAccountData {
            sales_order_id: SalesOrderId::new("so-1"),
            account_seq: 1,
            customer_id: CustomerAccountId::new("cust-1"),
            counterparty_party_id: PartyId::new("party-1"),
            source_sales_order_revision_id: SalesOrderRevisionId::new("so-1-r1"),
            review_status: AccountReviewStatus::NotApplicable,
            reviewed_by: None,
            reviewed_at: None,
            review_evidence_reference: None,
            gross_total: Amount::from_str("1000.00").unwrap(),
            settled_total: Amount::from_str("0.00").unwrap(),
            invoiceable_total: Amount::from_str("1000.00").unwrap(),
            invoiced_total: Amount::from_str("0.00").unwrap(),
        }
    }

    #[test]
    fn new_derives_open_totals_and_status() {
        let account = ReceivableAccount::new(ReceivableAccountId::new("ra-1"), data(), "admin-1").unwrap();

        assert_eq!(account.open_total, Amount::from_str("1000.00").unwrap());
        assert_eq!(account.open_invoiceable_total, Amount::from_str("1000.00").unwrap());
        assert_eq!(account.stable.status(), ReceivableAccountStatus::Open);
        assert_eq!(account.stable.created_by, "admin-1");
        assert_eq!(account.stable.updated_by, "admin-1");
    }

    #[test]
    fn new_rejects_zero_seq_negative_and_over_settled() {
        let zero_seq = ReceivableAccountData { account_seq: 0, ..data() };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-2"), zero_seq, "admin").is_err());

        let negative = ReceivableAccountData { settled_total: Amount::from_str("-1.00").unwrap(), ..data() };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-3"), negative, "admin").is_err());

        let over_settled =
            ReceivableAccountData { settled_total: Amount::from_str("1001.00").unwrap(), ..data() };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-4"), over_settled, "admin").is_err());
    }

    #[test]
    fn new_enforces_review_trio_consistency() {
        let half_pair = ReceivableAccountData {
            review_status: AccountReviewStatus::Reviewed,
            reviewed_by: Some("  reviewer-1 ".to_string()),
            reviewed_at: Some(Instant::from_unix_secs(1_700_000_000)),
            review_evidence_reference: None,
            ..data()
        };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-5"), half_pair, "admin").is_err());

        let reviewed = ReceivableAccountData {
            review_status: AccountReviewStatus::Reviewed,
            reviewed_by: Some(" reviewer-1 ".to_string()),
            reviewed_at: Some(Instant::from_unix_secs(1_700_000_000)),
            review_evidence_reference: Some(" evid-1 ".to_string()),
            ..data()
        };
        let account = ReceivableAccount::new(ReceivableAccountId::new("ra-6"), reviewed, "admin").unwrap();
        assert_eq!(account.reviewed_by.as_deref(), Some("reviewer-1"));
        assert_eq!(account.review_evidence_reference.as_deref(), Some("evid-1"));

        let stale_cache = ReceivableAccountData {
            review_status: AccountReviewStatus::OpeningPending,
            reviewed_by: Some("reviewer-1".to_string()),
            reviewed_at: Some(Instant::from_unix_secs(1_700_000_000)),
            review_evidence_reference: Some("evid-1".to_string()),
            ..data()
        };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-7"), stale_cache, "admin").is_err());
    }

    #[test]
    fn sync_totals_recomputes_balance_and_status() {
        let mut account =
            ReceivableAccount::new(ReceivableAccountId::new("ra-1"), data(), "admin-1").unwrap();

        account
            .sync_totals(Amount::from_str("600.00").unwrap(), Amount::from_str("0.00").unwrap(), "system")
            .unwrap();
        assert_eq!(account.stable.status(), ReceivableAccountStatus::PartiallySettled);
        assert_eq!(account.open_total, Amount::from_str("400.00").unwrap());

        account
            .sync_totals(Amount::from_str("1000.00").unwrap(), Amount::from_str("1000.00").unwrap(), "system")
            .unwrap();
        assert_eq!(account.stable.status(), ReceivableAccountStatus::Settled);
        assert!(account.is_settled());
        assert_eq!(account.open_total, Amount::from_str("0.00").unwrap());
        assert_eq!(account.open_invoiceable_total, Amount::from_str("0.00").unwrap());

        assert!(
            account
                .sync_totals(
                    Amount::from_str("1001.00").unwrap(),
                    Amount::from_str("0.00").unwrap(),
                    "system",
                )
                .is_err()
        );
    }

    #[test]
    fn sales_return_reduction_recomputes_open_and_over_amounts() {
        use ReceivableAccountStatus::{Open, OverSettled, PartiallySettled, Settled};

        for (settled, invoiced, status, open, over_settled, open_invoiceable, over_invoiced) in [
            ("0", "0", Open, "600", "0", "600", "0"),
            ("300", "500", PartiallySettled, "300", "0", "100", "0"),
            ("600", "600", Settled, "0", "0", "0", "0"),
            ("1000", "1000", OverSettled, "0", "400", "0", "400"),
            ("0", "1000", Open, "600", "0", "0", "400"),
        ] {
            let mut account = ReceivableAccount::new(
                ReceivableAccountId::new("ra-return"),
                ReceivableAccountData {
                    settled_total: amount(settled),
                    invoiced_total: amount(invoiced),
                    ..data()
                },
                "sales",
            )
            .unwrap();

            account.apply_sales_return_reduction(amount("400"), "finance").unwrap();

            assert_eq!(account.gross_total, amount("600"));
            assert_eq!(account.invoiceable_total, amount("600"));
            assert_eq!(account.settled_total, amount(settled));
            assert_eq!(account.invoiced_total, amount(invoiced));
            assert_eq!(account.open_total, amount(open));
            assert_eq!(account.over_settled_total, amount(over_settled));
            assert_eq!(account.open_invoiceable_total, amount(open_invoiceable));
            assert_eq!(account.over_invoiced_total, amount(over_invoiced));
            assert_eq!(account.stable.status(), status);
            assert_eq!(account.is_settled(), status == Settled);
        }
    }

    #[test]
    fn sales_return_reduction_checks_both_caps_before_mutating() {
        for (gross, invoiceable) in [("100", "200"), ("200", "100")] {
            let mut account = ReceivableAccount::new(
                ReceivableAccountId::new("ra-return"),
                ReceivableAccountData {
                    gross_total: amount(gross),
                    invoiceable_total: amount(invoiceable),
                    ..data()
                },
                "sales",
            )
            .unwrap();
            let original = account.clone();

            for invalid in ["-1", "0", "100.01"] {
                assert!(account.apply_sales_return_reduction(amount(invalid), "finance").is_err());
                assert_eq!(account, original);
            }
        }
    }

    #[test]
    fn sync_totals_reverses_existing_excess_before_reopening_balances() {
        let mut account = ReceivableAccount::new(
            ReceivableAccountId::new("ra-return"),
            ReceivableAccountData { settled_total: amount("1000"), invoiced_total: amount("1000"), ..data() },
            "sales",
        )
        .unwrap();
        account.apply_sales_return_reduction(amount("400"), "finance").unwrap();

        account.sync_totals(amount("800"), amount("1000"), "finance").unwrap();
        account.sync_totals(amount("800"), amount("700"), "finance").unwrap();
        assert_eq!(account.stable.status(), ReceivableAccountStatus::OverSettled);
        assert_eq!(account.over_settled_total, amount("200"));
        assert_eq!(account.over_invoiced_total, amount("100"));
        assert_eq!(account.open_total, Amount::zero());
        assert_eq!(account.open_invoiceable_total, Amount::zero());
        assert!(account.sync_totals(amount("800.01"), amount("700"), "finance").is_err());
        assert!(account.sync_totals(amount("800"), amount("700.01"), "finance").is_err());

        account.sync_totals(amount("600"), amount("600"), "finance").unwrap();
        assert!(account.is_settled());
        assert_eq!(account.over_settled_total, Amount::zero());
        assert_eq!(account.over_invoiced_total, Amount::zero());
        assert_eq!(account.open_total, Amount::zero());
        assert_eq!(account.open_invoiceable_total, Amount::zero());

        account.sync_totals(amount("590"), amount("550"), "finance").unwrap();
        assert_eq!(account.stable.status(), ReceivableAccountStatus::PartiallySettled);
        assert_eq!(account.open_total, amount("10"));
        assert_eq!(account.open_invoiceable_total, amount("50"));
    }

    #[test]
    fn update_applies_review_cache_fields() {
        let mut account =
            ReceivableAccount::new(ReceivableAccountId::new("ra-1"), data(), "admin-1").unwrap();

        account
            .update(
                ReceivableAccountUpdate {
                    review_status: Some(AccountReviewStatus::Reviewed),
                    reviewed_by: Some(" reviewer-2 ".to_string()),
                    reviewed_at: Some(Instant::from_unix_secs(1_700_000_100)),
                    review_evidence_reference: Some(" evid-2 ".to_string()),
                    gross_total: None,
                    invoiceable_total: None,
                },
                "admin-2",
            )
            .unwrap();
        assert_eq!(account.review_status, AccountReviewStatus::Reviewed);
        assert_eq!(account.reviewed_by.as_deref(), Some("reviewer-2"));
        assert_eq!(account.review_evidence_reference.as_deref(), Some("evid-2"));
        assert_eq!(account.stable.updated_by, "admin-2");
        assert_eq!(account.stable.created_by, "admin-1", "touch 不修改创建人");

        assert!(
            account
                .update(
                    ReceivableAccountUpdate {
                        review_status: Some(AccountReviewStatus::OpeningPending),
                        reviewed_by: Some("reviewer-3".to_string()),
                        reviewed_at: Some(Instant::from_unix_secs(1_700_000_200)),
                        review_evidence_reference: None,
                        gross_total: None,
                        invoiceable_total: None,
                    },
                    "admin-3",
                )
                .is_err()
        );
    }

    #[test]
    fn enums_serialize_with_stable_codes_and_labels() {
        assert_eq!(
            serde_json::to_string(&ReceivableAccountStatus::PartiallySettled).unwrap(),
            "\"partially_settled\""
        );
        assert_eq!(
            serde_json::to_string(&AccountReviewStatus::SyncDeltaPending).unwrap(),
            "\"sync_delta_pending\""
        );
        assert_eq!(ReceivableAccountStatus::Open.label(), "未结");
        assert_eq!(AccountReviewStatus::Reviewed.label(), "已复核");
        assert_eq!(ReceivableAccountStatus::Settled.as_str(), "settled");
        assert_eq!(ReceivableAccountStatus::OverSettled.label(), "超收待退");
        assert_eq!(ReceivableAccountStatus::OverSettled.as_str(), "over_settled");
        assert_eq!(serde_json::to_string(&ReceivableAccountStatus::OverSettled).unwrap(), "\"over_settled\"");
        assert_eq!(AccountReviewStatus::OpeningPending.as_str(), "opening_pending");
    }

    #[test]
    fn initial_review_status_is_derived_from_sales_business_type() {
        assert_eq!(
            AccountReviewStatus::initial_for_sales_business_type(BusinessType::Voucher),
            AccountReviewStatus::NotApplicable
        );
        assert_eq!(
            AccountReviewStatus::initial_for_sales_business_type(BusinessType::GoodsService),
            AccountReviewStatus::NotApplicable
        );
    }

    #[test]
    fn initial_review_status_accepts_derived_or_matching_request() {
        assert_eq!(
            AccountReviewStatus::resolve_initial(None, BusinessType::Voucher).unwrap(),
            AccountReviewStatus::NotApplicable
        );
        assert_eq!(
            AccountReviewStatus::resolve_initial(
                Some(AccountReviewStatus::NotApplicable),
                BusinessType::GoodsService,
            )
            .unwrap(),
            AccountReviewStatus::NotApplicable
        );
    }

    #[test]
    fn initial_review_status_rejects_request_inconsistent_with_business_type() {
        for retired in [
            AccountReviewStatus::OpeningPending,
            AccountReviewStatus::Reviewed,
            AccountReviewStatus::SyncDeltaPending,
        ] {
            for business_type in [BusinessType::Voucher, BusinessType::GoodsService] {
                let error = AccountReviewStatus::resolve_initial(Some(retired), business_type).unwrap_err();
                assert_eq!(error.to_string(), "新建应收账户不再支持票款复核状态");
            }
        }
    }

    #[test]
    fn long_evidence_reference_is_rejected() {
        let long = ReceivableAccountData {
            review_status: AccountReviewStatus::Reviewed,
            reviewed_by: Some("reviewer-1".to_string()),
            reviewed_at: Some(Instant::from_unix_secs(1_700_000_000)),
            review_evidence_reference: Some("e".repeat(513)),
            ..data()
        };
        assert!(ReceivableAccount::new(ReceivableAccountId::new("ra-8"), long, "admin").is_err());
    }
}

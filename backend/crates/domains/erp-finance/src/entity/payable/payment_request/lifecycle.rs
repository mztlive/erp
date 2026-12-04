//! 付款申请状态迁移，所有失败在修改实体之前完成校验。

use std::collections::HashSet;

use entity_core::BaseModel;
use erp_core::money::Amount;
use erp_core::{Error, Result};

use super::types::{positive, required, sum};
use super::{
    PaymentRequestAllocation, PaymentRequestSubmission, PurchasePaymentRequest, PurchasePaymentRequestData,
    PurchasePaymentRequestStatus,
};

impl PurchasePaymentRequest {
    /// 采购人员新填付款申请时创建可编辑草稿，只校验表单、申请人及金额合计，不冻结来源或占用应付。
    /// 返回未冻结来源且不占用应付的草稿。
    /// 表单或申请人无效、总金额溢出时返回错误。
    ///
    /// 输入约定：
    /// - `id`：服务端生成的申请身份。
    /// - `data`：采购填写的表单。
    /// - `actor`：已认证申请人。
    pub fn new(id: String, data: PurchasePaymentRequestData, actor: &str) -> Result<Self> {
        let data = data.normalize()?;
        let total_amount = sum(data.lines.iter().map(|line| line.amount))?;
        Ok(Self {
            request_no: format!("FKSQ-{id}"),
            base: BaseModel::new(id),
            status: PurchasePaymentRequestStatus::Draft,
            supplier_id: data.supplier_id.clone(),
            payer_party_id: String::new(),
            payer_party_name: String::new(),
            payee_account: None,
            deposit_account: None,
            org_unit_id: None,
            created_by: required(actor.to_owned(), "申请人", 128)?,
            data,
            lines: Vec::new(),
            total_amount,
            submission_version: 0,
            approval_subject_version: 0,
            approval_instance_id: None,
            work_item_id: None,
            last_reason: None,
            deposit_reservations: Default::default(),
        })
    }

    /// 保存草稿、撤回件或驳回件的新表单；驳回状态及上一轮冻结材料保留，待重新提交时再替换。
    /// 成功时替换表单；已驳回状态保持，保留先前冻结材料至重新提交。
    /// 审批中或已批准申请不可修改，表单非法时返回错误。
    ///
    /// 输入约定：
    /// - `data`：新表单。
    pub fn update(&mut self, data: PurchasePaymentRequestData) -> Result<()> {
        self.ensure_editable()?;
        let data = data.normalize()?;
        let total = sum(data.lines.iter().map(|line| line.amount))?;

        self.supplier_id = data.supplier_id.clone();
        self.data = data;
        self.total_amount = total;
        if self.status != PurchasePaymentRequestStatus::Rejected {
            self.status = PurchasePaymentRequestStatus::Draft;
        }
        Ok(())
    }

    /// 草稿展示需要核对逐采购来源、付款主体及账户时，保存已证实的依据，但不占用余额、启动审批或递增提交版本。
    /// 成功时替换当前草稿依据，提交版本、审批实例和业务状态保持原值。
    /// 非可编辑状态、金额、来源、主体或账户不一致时返回错误。
    ///
    /// 输入约定：
    /// - `submission`：当前表单逐采购核验后的完整来源依据。
    pub fn set_draft_basis(&mut self, submission: PaymentRequestSubmission) -> Result<()> {
        self.ensure_editable()?;
        validate_submission(self, &submission)?;
        self.total_amount = sum(submission.lines.iter().map(|line| line.requested_amount))?;
        self.assign_basis(submission);
        Ok(())
    }

    /// 申请提交审批时冻结同一事务核验的逐采购来源、主体及账户，递增提交与审批主题版本，并清除旧审批和执行绑定。
    /// 成功时状态变为审批中，批准与执行绑定清空。
    /// 状态、金额、主体、来源、账户不一致或版本溢出时返回错误。
    ///
    /// 输入约定：
    /// - `submission`：同一事务证明的来源、余额、主体和账户快照。
    pub fn submit(&mut self, submission: PaymentRequestSubmission) -> Result<()> {
        self.ensure_editable()?;
        validate_submission(self, &submission)?;
        let version = self
            .submission_version
            .checked_add(1)
            .ok_or_else(|| Error::from(crate::error::messages::payable::PAYMENT_SUBMISSION_INVALID))?;

        self.assign_basis(submission);
        self.submission_version = version;
        self.approval_subject_version = version;
        self.approval_instance_id = None;
        self.work_item_id = None;
        self.last_reason = None;
        self.status = PurchasePaymentRequestStatus::InApproval;
        Ok(())
    }

    /// 审批决定只能作用于仍在审批中的同一提交版本和实例。
    pub fn matches_approval(&self, subject_version: &str, instance_id: &str) -> bool {
        self.status == PurchasePaymentRequestStatus::InApproval
            && self.submission_version.to_string() == subject_version
            && self.approval_instance_id.as_deref() == Some(instance_id)
    }

    /// 最终审批通过时将申请转为待付款；只授予本轮已冻结的逐采购额度，不改变申请金额。
    /// 成功时状态变为待付款，金额不变。
    /// 非审批中状态返回错误。
    pub fn approve(&mut self) -> Result<()> {
        self.ensure_in_approval()?;
        self.status = PurchasePaymentRequestStatus::Approved;
        Ok(())
    }

    /// 本轮审批驳回时记录必填理由并解除执行绑定；调用方同时释放全部未付占用，不自动开始下一轮。
    /// 成功时变为已驳回，并取消执行绑定。
    /// 非审批中或理由无效返回错误。
    ///
    /// 输入约定：
    /// - `reason`：必填驳回理由。
    pub fn reject(&mut self, reason: &str) -> Result<()> {
        self.stop_approval(PurchasePaymentRequestStatus::Rejected, reason)
    }

    /// 撤回正在进行的审批时记录理由并将申请转为已撤回；调用方释放未付占用，重提须另冻一轮依据。
    /// 成功时变为已撤回；重提仍需冻结新版本。
    /// 非审批中或理由无效返回错误。
    ///
    /// 输入约定：
    /// - `reason`：必填撤回理由。
    pub fn withdraw(&mut self, reason: &str) -> Result<()> {
        self.stop_approval(PurchasePaymentRequestStatus::Withdrawn, reason)
    }

    /// 经办人终止已批准的付款授权时，保留净已付款和历史，只关闭未付额度供调用方释放占用。尚有预存款占用时先核实执行结果。
    /// 返回需在同一事务释放的逐应付金额；已付清返回空集合。
    /// 非待付款、部分付款或已付清，或理由无效时返回错误。
    ///
    /// 输入约定：
    /// - `reason`：必填关闭理由。
    pub fn close(&mut self, reason: &str) -> Result<Vec<PaymentRequestAllocation>> {
        if !self.deposit_reservations.is_empty() {
            return Err(Error::from(crate::error::messages::payable::RESERVATION_WRITE_OFF_INVALID));
        }
        if !self.status.can_close() {
            return Err(Error::from(crate::error::messages::payable::CLOSE_REQUIRES_ELIGIBLE_STATE));
        }
        let reason = required(reason.to_owned(), "关闭原因", 2000)?;

        let released = self.remaining_allocations();
        for line in &mut self.lines {
            line.closed_amount = line.closed_amount.checked_add(line.remaining());
        }
        self.status = PurchasePaymentRequestStatus::Closed;
        self.last_reason = Some(reason);
        Ok(released)
    }

    /// 实际付款过账时按原批准采购逐行累计已付金额，禁止用某一采购的余额支付另一采购。
    /// 成功时增加净已付；付清变为已付清，否则为部分付款。
    /// 未批准、重复应付、非正金额或超过逐行未付额度时返回错误。
    ///
    /// 输入约定：
    /// - `allocations`：本次逐应付付款金额。
    pub fn record_payment(&mut self, allocations: &[PaymentRequestAllocation]) -> Result<()> {
        self.require_bank_execution()?;
        self.record_authorized_payment(allocations)
    }

    pub(super) fn record_authorized_payment(
        &mut self,
        allocations: &[PaymentRequestAllocation],
    ) -> Result<()> {
        self.ensure_payable()?;
        self.validate_allocations(allocations, false)?;

        for allocation in allocations {
            let line = self
                .lines
                .iter_mut()
                .find(|line| line.payable_account_id == allocation.payable_account_id)
                .ok_or_else(|| Error::from(crate::error::messages::payable::PAYMENT_PROCUREMENT_INVALID))?;
            line.paid_amount = line.paid_amount.checked_add(allocation.amount);
        }

        self.status = if self.remaining() == Amount::zero() {
            PurchasePaymentRequestStatus::Paid
        } else {
            PurchasePaymentRequestStatus::PartiallyPaid
        };
        Ok(())
    }

    /// 原付款冲正时扣回各采购的净已付；申请已关闭则不恢复原批准授权。
    /// 结果：未关闭申请恢复逐行未付，已关闭申请增加关闭金额。
    /// 状态不含实际付款、重复应付或超过净已付金额时返回错误。
    ///
    /// 输入约定：
    /// - `allocations`：原申请各采购行的本次冲正金额。
    pub fn reverse_payment(&mut self, allocations: &[PaymentRequestAllocation]) -> Result<()> {
        if !matches!(
            self.status,
            PurchasePaymentRequestStatus::Paid
                | PurchasePaymentRequestStatus::PartiallyPaid
                | PurchasePaymentRequestStatus::Closed
        ) {
            return Err(Error::from(crate::error::messages::payable::REVERSE_PAYMENT_PAYMENT_INVALID));
        }
        self.validate_allocations(allocations, true)?;

        for allocation in allocations {
            let line = self
                .lines
                .iter_mut()
                .find(|line| line.payable_account_id == allocation.payable_account_id)
                .ok_or_else(|| Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_INVALID))?;
            line.paid_amount = line.paid_amount.checked_sub(allocation.amount);
            if self.status == PurchasePaymentRequestStatus::Closed {
                line.closed_amount = line.closed_amount.checked_add(allocation.amount);
            }
        }

        if self.status != PurchasePaymentRequestStatus::Closed {
            self.status = if self.paid_amount() == Amount::zero() {
                PurchasePaymentRequestStatus::Approved
            } else {
                PurchasePaymentRequestStatus::PartiallyPaid
            };
        }
        Ok(())
    }

    /// 汇总逐采购净已付款，供展示和状态判断使用，部分冲正按净额反映。
    /// 返回各采购行净已付合计。
    /// 逐行受申请总额约束。
    pub fn paid_amount(&self) -> Amount {
        self.lines.iter().fold(Amount::zero(), |total, line| total.checked_add(line.paid_amount))
    }

    /// 汇总已关闭的逐采购金额，供付款进度判断时区分关闭尾款与实际已付。
    /// 返回各采购行关闭金额合计。
    pub fn closed_amount(&self) -> Amount {
        self.lines.iter().fold(Amount::zero(), |total, line| total.checked_add(line.closed_amount))
    }

    /// 汇总逐采购未支付且未关闭的金额，供判断申请还有多少额度待处理。
    /// 返回各采购行未付合计。
    pub fn remaining(&self) -> Amount {
        self.lines.iter().fold(Amount::zero(), |total, line| total.checked_add(line.remaining()))
    }

    /// 按源应付查询本申请仍占用的未付金额，供余额校验与释放操作定位对应额度。
    /// 结果：审批中、待付款和部分付款返回行未付金额；其余状态为零。
    ///
    /// 输入约定：
    /// - `account_id`：应付身份。
    pub fn reserved_for(&self, account_id: &str) -> Amount {
        if !self.status.occupies() {
            return Amount::zero();
        }
        self.lines
            .iter()
            .find(|line| line.payable_account_id == account_id)
            .map(|line| line.remaining())
            .unwrap_or(Amount::zero())
    }

    /// 列出仍有未付金额的应付来源，供调用方逐来源更新或释放占用。
    /// 返回非零未付采购行，保持提交顺序。
    pub fn remaining_allocations(&self) -> Vec<PaymentRequestAllocation> {
        self.lines
            .iter()
            .filter(|line| line.remaining() > Amount::zero())
            .map(|line| PaymentRequestAllocation {
                payable_account_id: line.payable_account_id.clone(),
                amount: line.remaining(),
            })
            .collect()
    }

    fn ensure_editable(&self) -> Result<()> {
        if !matches!(
            self.status,
            PurchasePaymentRequestStatus::Draft
                | PurchasePaymentRequestStatus::Rejected
                | PurchasePaymentRequestStatus::Withdrawn
        ) {
            return Err(Error::from(crate::error::messages::payable::ENSURE_EDITABLE_REQUIRES_DRAFT));
        }
        Ok(())
    }

    fn assign_basis(&mut self, submission: PaymentRequestSubmission) {
        self.supplier_id = submission.supplier_id;
        self.payer_party_id = submission.payer_party_id;
        self.payer_party_name = submission.payer_party_name;
        self.org_unit_id = submission.org_unit_id;
        self.payee_account = submission.payee_account;
        self.deposit_account = submission.deposit_account;
        self.lines = submission.lines;
    }

    fn ensure_in_approval(&self) -> Result<()> {
        if self.status != PurchasePaymentRequestStatus::InApproval {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_APPROVAL_INVALID));
        }
        Ok(())
    }

    fn ensure_payable(&self) -> Result<()> {
        if !matches!(
            self.status,
            PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
        ) {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_CLOSE_ALREADY_CLOSED));
        }
        Ok(())
    }

    fn stop_approval(&mut self, status: PurchasePaymentRequestStatus, reason: &str) -> Result<()> {
        self.ensure_in_approval()?;
        let reason = required(reason.to_owned(), "处理原因", 2000)?;
        self.status = status;
        self.last_reason = Some(reason);
        self.work_item_id = None;
        Ok(())
    }

    fn validate_allocations(&self, allocations: &[PaymentRequestAllocation], reversing: bool) -> Result<()> {
        if allocations.is_empty() {
            return Err(Error::from(crate::error::messages::payable::PAYMENT_REQUIRED));
        }
        let mut seen = HashSet::new();
        for allocation in allocations {
            positive(allocation.amount)?;
            if !seen.insert(&allocation.payable_account_id) {
                return Err(Error::from(
                    crate::error::messages::payable::VALIDATE_ALLOCATIONS_PROCUREMENT_PAYABLE_DUPLICATE,
                ));
            }

            let line = self
                .lines
                .iter()
                .find(|line| line.payable_account_id == allocation.payable_account_id)
                .ok_or_else(|| {
                    Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_PAYMENT_INVALID)
                })?;
            let limit = if reversing {
                line.paid_amount
            } else {
                self.available_to_execute(&line.payable_account_id)?
            };
            if allocation.amount > limit {
                return Err(Error::from(crate::error::messages::payable::AMOUNT_PURCHASE_REQUEST_EXCEEDED));
            }
        }
        Ok(())
    }
}

fn validate_submission(
    request: &PurchasePaymentRequest,
    submission: &PaymentRequestSubmission,
) -> Result<()> {
    if submission.supplier_id != request.data.supplier_id {
        return Err(Error::from(crate::error::messages::payable::PAYMENT_SUPPLIER_MISMATCH));
    }
    required(submission.payer_party_id.clone(), "我方付款主体", 128)?;
    required(submission.payer_party_name.clone(), "我方付款主体名称", 256)?;
    request.validate_funding_submission(submission)?;

    if submission.lines.len() != request.data.lines.len() {
        return Err(Error::from(crate::error::messages::payable::PROCUREMENT_SCOPE_MISMATCH));
    }
    let mut accounts = HashSet::new();
    for line in &submission.lines {
        validate_submission_line(request, submission, line)?;
        if !accounts.insert(&line.payable_account_id) {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYABLE_DUPLICATE));
        }
    }

    if sum(submission.lines.iter().map(|line| line.requested_amount))? != request.total_amount {
        return Err(Error::from(crate::error::messages::payable::PROCUREMENT_MISMATCH));
    }
    Ok(())
}

fn validate_submission_line(
    request: &PurchasePaymentRequest,
    submission: &PaymentRequestSubmission,
    line: &super::PurchasePaymentRequestLine,
) -> Result<()> {
    let data = request
        .data
        .lines
        .iter()
        .find(|data| data.payable_account_id == line.payable_account_id)
        .ok_or_else(|| {
            Error::from(crate::error::messages::payable::VALIDATE_SUBMISSION_LINE_PROCUREMENT_PAYABLE_INVALID)
        })?;
    if data.amount != line.requested_amount
        || line.paid_amount != Amount::zero()
        || line.closed_amount != Amount::zero()
    {
        return Err(Error::from(crate::error::messages::payable::AMOUNT_PROCUREMENT_MISMATCH));
    }

    required(line.purchase_order_id.clone(), "采购来源", 128)?;
    required(line.purchase_revision_id.clone(), "采购生效版本", 128)?;
    if line.gross_total < Amount::zero()
        || line.settled_total < Amount::zero()
        || line.settled_total > line.gross_total
        || line.gross_total.checked_sub(line.settled_total) != line.open_total
    {
        return Err(Error::from(crate::error::messages::payable::SUBMISSION_PROCUREMENT_MISMATCH));
    }
    if line.open_total < Amount::zero()
        || line.other_reserved_total < Amount::zero()
        || line.requested_amount > line.open_total.checked_sub(line.other_reserved_total)
    {
        return Err(Error::from(crate::error::messages::payable::PAYMENT_PAYABLE_FAILED));
    }

    if line.source_snapshot.sales_sources.is_empty() {
        return Err(Error::from(crate::error::messages::payable::PROCUREMENT_PAYMENT_MISSING));
    }
    for source in &line.source_snapshot.sales_sources {
        required(source.sales_order_id.clone(), "销售来源", 128)?;
        required(source.sales_revision_id.clone(), "销售正式版本", 128)?;
        if source.payer_party_id != submission.payer_party_id {
            return Err(Error::from(crate::error::messages::payable::PROCUREMENT_SOURCE_INVALID));
        }
    }
    Ok(())
}

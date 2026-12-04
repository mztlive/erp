//! 询价任务完成后，费用采购按现有销售来源资格取得最小办理上下文。
use std::sync::Arc;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::money::{Amount, Rate};
use erp_identity::AuthorizationService;
use erp_permissions::{internal as internal_permissions, sales_inquiry as sales_inquiry_permissions};
use erp_read_sales_order::sales_center::expense_source::ExpenseSourceReadService;
use erp_sales::Result as SalesResult;
use erp_sales::entity::sales_inquiry::{InquiryFee, InquiryFeeAllocation, SalesInquiry};
use erp_sales::repository::sales_order::inquiry_source::inquiry_sources;
use erp_sales::service::sales_inquiry::SalesInquiryService;
use erp_sales::service::sales_order::access::SalesAccess;
use erp_supply::inquiry::{InquiryFeeBasis, InquirySupplyService};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::Serialize;

use super::access::SalesInquiryAccess;
use crate::{Error, Result};

/// 已授权采购为一张生效销售选择询价费用时的最小候选。
#[derive(Debug, Serialize)]
pub struct InquiryExpenseCandidate {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub feedback_round: u32,
    pub fee_id: String,
    pub allocation_id: String,
    pub name: String,
    pub tax_rate: Rate,
    pub available_amount: Amount,
    #[serde(skip_serializing)]
    pub valid_until: Instant,
    pub public_note: String,
    pub unavailable_reason: Option<String>,
    pub payee_supplier_id: Option<String>,
    pub payment_term_code: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InquiryExpenseCandidates {
    pub items: Vec<InquiryExpenseCandidate>,
}

/// 复用费用采购来源授权，不恢复已经完成的询价任务。
#[derive(Clone)]
pub struct InquiryExpenseReadService {
    db: Database,
    authorization: Arc<AuthorizationService>,
}

impl InquiryExpenseReadService {
    /// 绑定现有采购来源与当前权限服务。
    ///
    /// `db` 为业务库，`authorization` 为当前权限源。不缓存任务或销售范围的读取器。
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, authorization }
    }

    /// 获取当前销售明确分摊的费用、余额与必要付款依据。
    ///
    /// `sales_id` 为来源销售，`actor` 为具备采购创建及费用转换资格的当前账号。仅含本销售的询价费用；无来源或未明确分摊时返回空集合。
    ///
    /// 当前账号、费用采购来源范围、询价链或期间版本失效时拒绝。
    pub async fn candidates(&self, sales_id: &str, actor: &AuditActor) -> Result<InquiryExpenseCandidates> {
        let service = self.clone();
        let sales_id = sales_id.to_string();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { service.candidate_view(&sales_id, &actor, executor).await })
            })
            .await
    }

    async fn candidate_view(
        &self,
        sales_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<InquiryExpenseCandidates> {
        let access = SalesInquiryAccess::new(self.db.clone(), self.authorization.clone());
        access
            .ensure_procurement_permission(
                actor,
                &sales_inquiry_permissions::COMMANDS_PROCUREMENT_CONVERT_EXPENSES,
                executor,
            )
            .await?;

        let sources = ExpenseSourceReadService::new(self.db.clone(), self.authorization.clone());
        let order = sources.require_order(sales_id, actor, executor).await?;
        let view = self.procurement_candidate_view(sales_id, order.customer_id.as_ref(), executor).await?;
        Ok(view)
    }

    async fn procurement_candidate_view(
        &self,
        sales_id: &str,
        customer_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<InquiryExpenseCandidates> {
        let Some(source) = inquiry_sources(&self.db).find_by_id(sales_id, executor).await? else {
            return Ok(InquiryExpenseCandidates { items: vec![] });
        };
        let inquiry = SalesInquiryService::new(self.db.clone()).require(&source.inquiry_id, executor).await?;
        if !source.consumed
            || source.released
            || inquiry.customer_id != customer_id
            || source.customer_id.as_ref() != customer_id
        {
            return Err(Error::NotFound(
                crate::errors::messages::sales_inquiry::INQUIRY_FEE_SOURCE_NOT_FOUND.into(),
            ));
        }

        let Some(round) = inquiry.acceptances.last().map(|acceptance| acceptance.feedback_round) else {
            return Ok(InquiryExpenseCandidates { items: vec![] });
        };
        let feedback =
            inquiry.feedbacks.iter().find(|feedback| feedback.round == round).ok_or_else(|| {
                Error::Internal(crate::errors::messages::sales_inquiry::INQUIRY_RESULT_MISSING.into())
            })?;
        let bases = InquirySupplyService::new(self.db.clone())
            .fee_bases(&inquiry.base.id, feedback.requirement_version, round, executor)
            .await?;
        let items = build_candidates(&inquiry, sales_id, round, &bases, Instant::now())?;

        let latest = SalesInquiryService::new(self.db.clone()).require(&source.inquiry_id, executor).await?;
        if latest.base.version != inquiry.base.version {
            return Err(Error::ConflictError(
                crate::errors::messages::sales_inquiry::INQUIRY_FEE_CHANGED.into(),
            ));
        }
        Ok(InquiryExpenseCandidates { items })
    }
    /// 按财务附加费用登记资格取得本销售的 ERP 外费用来源。
    ///
    /// `sales_id` 为生效来源销售，`actor` 为具有费用登记和既有销售范围的账号。仅含公开费用身份、金额、税率和办理原因，不含供应商及付款资料。
    ///
    /// 当前账号、费用登记权限、销售范围或来源版本失效时拒绝。
    pub async fn financial_candidates(
        &self,
        sales_id: &str,
        actor: &AuditActor,
    ) -> Result<FinancialInquiryExpenseCandidates> {
        let service = self.clone();
        let sales_id = sales_id.to_string();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { service.financial_candidate_view(&sales_id, &actor, executor).await })
            })
            .await
    }

    async fn financial_candidate_view(
        &self,
        sales_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<FinancialInquiryExpenseCandidates> {
        let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
        let order = access
            .require_object(
                actor,
                &internal_permissions::SALES_ORDER_FINANCIAL_EXPENSE_SOURCE,
                sales_id,
                executor,
            )
            .await?;
        order.ensure_extra_cost_source()?;
        let view = self.financial_candidate_items(sales_id, order.customer_id.as_ref(), executor).await?;
        Ok(view)
    }

    async fn financial_candidate_items(
        &self,
        sales_id: &str,
        customer_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<FinancialInquiryExpenseCandidates> {
        let Some(source) = inquiry_sources(&self.db).find_by_id(sales_id, executor).await? else {
            return Ok(FinancialInquiryExpenseCandidates { items: vec![] });
        };
        let inquiry = SalesInquiryService::new(self.db.clone()).require(&source.inquiry_id, executor).await?;
        if !source.consumed
            || source.released
            || source.customer_id.as_ref() != customer_id
            || inquiry.customer_id != customer_id
        {
            return Err(Error::NotFound(
                crate::errors::messages::sales_inquiry::INQUIRY_FEE_SOURCE_NOT_FOUND.into(),
            ));
        }

        let Some(round) = inquiry.acceptances.last().map(|acceptance| acceptance.feedback_round) else {
            return Ok(FinancialInquiryExpenseCandidates { items: vec![] });
        };
        let items = build_candidates(&inquiry, sales_id, round, &[], Instant::now())?
            .into_iter()
            .map(FinancialInquiryExpenseCandidate::from)
            .collect();

        let latest = SalesInquiryService::new(self.db.clone()).require(&source.inquiry_id, executor).await?;
        if latest.base.version != inquiry.base.version {
            return Err(Error::ConflictError(
                crate::errors::messages::sales_inquiry::INQUIRY_FEE_CHANGED.into(),
            ));
        }
        Ok(FinancialInquiryExpenseCandidates { items })
    }
}

fn build_candidates(
    inquiry: &SalesInquiry,
    sales_id: &str,
    round: u32,
    bases: &[InquiryFeeBasis],
    now: Instant,
) -> Result<Vec<InquiryExpenseCandidate>> {
    let feedback =
        inquiry.feedbacks.iter().find(|feedback| feedback.round == round).ok_or_else(|| {
            Error::Internal(crate::errors::messages::sales_inquiry::INQUIRY_FEE_MISSING.into())
        })?;

    let mut items = Vec::new();
    for allocation in
        inquiry.fee_allocations.iter().filter(|allocation| allocation.sales_order_id == sales_id)
    {
        let Some(fee) = feedback.data.fees.iter().find(|fee| fee.fee_id == allocation.fee_id) else {
            continue;
        };
        let basis = bases.iter().find(|basis| basis.data.fee_id == fee.fee_id);
        items.push(fee_candidate(inquiry, allocation, fee, round, basis, now));
    }
    Ok(items)
}

fn fee_candidate(
    inquiry: &SalesInquiry,
    allocation: &InquiryFeeAllocation,
    fee: &InquiryFee,
    round: u32,
    basis: Option<&InquiryFeeBasis>,
    now: Instant,
) -> InquiryExpenseCandidate {
    let balance = inquiry.fee_available_amount(&fee.fee_id, &allocation.allocation_id, round, now);
    let reason = candidate_reason(&balance);
    InquiryExpenseCandidate {
        inquiry_id: inquiry.base.id.clone(),
        inquiry_no: inquiry.inquiry_no.clone(),
        feedback_round: round,
        fee_id: fee.fee_id.clone(),
        allocation_id: allocation.allocation_id.clone(),
        name: fee.name.clone(),
        tax_rate: fee.tax_rate,
        available_amount: balance.unwrap_or_else(|_| Amount::zero()),
        valid_until: fee.valid_until,
        public_note: fee.public_note.clone(),
        unavailable_reason: reason,
        payee_supplier_id: basis.map(|basis| basis.data.payee_supplier_id.to_string()),
        payment_term_code: basis.map(|basis| basis.data.payment_term_code.clone()),
    }
}

fn candidate_reason(balance: &SalesResult<Amount>) -> Option<String> {
    match balance {
        Err(erp_sales::Error::BusinessLogicError(message)) => Some(message.clone()),
        Err(erp_sales::Error::NotFound(_)) => Some("找不到已确认的询价费用，请刷新后核对询价结果".into()),
        Err(_) => Some("暂时无法确定费用可用金额，请核对报价和销售分摊".into()),
        Ok(amount) if *amount <= Amount::zero() => Some("本费用分摊已无可转额度".into()),
        Ok(_) => None,
    }
}

/// 财务登记费用来源的独立公开字段，不含采购收款对象及付款条款。
#[derive(Debug, Serialize)]
pub struct FinancialInquiryExpenseCandidate {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub feedback_round: u32,
    pub fee_id: String,
    pub allocation_id: String,
    pub name: String,
    pub tax_rate: Rate,
    pub available_amount: Amount,
    #[serde(skip_serializing)]
    pub valid_until: Instant,
    pub public_note: String,
    pub unavailable_reason: Option<String>,
}
impl From<InquiryExpenseCandidate> for FinancialInquiryExpenseCandidate {
    fn from(value: InquiryExpenseCandidate) -> Self {
        Self {
            inquiry_id: value.inquiry_id,
            inquiry_no: value.inquiry_no,
            feedback_round: value.feedback_round,
            fee_id: value.fee_id,
            allocation_id: value.allocation_id,
            name: value.name,
            tax_rate: value.tax_rate,
            available_amount: value.available_amount,
            valid_until: value.valid_until,
            public_note: value.public_note,
            unavailable_reason: value.unavailable_reason,
        }
    }
}
#[derive(Debug, Serialize)]
pub struct FinancialInquiryExpenseCandidates {
    pub items: Vec<FinancialInquiryExpenseCandidate>,
}

#[cfg(test)]
mod tests {
    use erp_sales::Error as SalesError;

    use super::*;
    #[test]
    fn candidate_rejects_used_and_unavailable_balances() {
        assert!(candidate_reason(&Ok("10".parse().unwrap())).is_none());
        assert!(candidate_reason(&Ok(Amount::zero())).is_some());
        assert_eq!(
            candidate_reason(&Err(SalesError::BusinessLogicError("已占用".into()))).as_deref(),
            Some("已占用")
        );
        assert_eq!(
            candidate_reason(&Err(SalesError::ValidationError("费用余额计算溢出".into()))).as_deref(),
            Some("暂时无法确定费用可用金额，请核对报价和销售分摊")
        );
    }
    #[test]
    fn financial_response_does_not_serialize_internal_payment_basis() {
        let value = InquiryExpenseCandidate {
            inquiry_id: "i".into(),
            inquiry_no: "IQ01".into(),
            feedback_round: 1,
            fee_id: "f".into(),
            allocation_id: "a".into(),
            name: "运费".into(),
            tax_rate: "0.06".parse().unwrap(),
            available_amount: "10.00".parse().unwrap(),
            valid_until: Instant::from_unix_secs(100),
            public_note: String::new(),
            unavailable_reason: None,
            payee_supplier_id: Some("internal-supplier".into()),
            payment_term_code: Some("internal-payment".into()),
        };

        let response = serde_json::to_value(FinancialInquiryExpenseCandidate::from(value)).unwrap();
        assert!(response.get("payee_supplier_id").is_none());
        assert!(response.get("payment_term_code").is_none());
        assert_eq!(response["available_amount"], "10.00");
    }
}

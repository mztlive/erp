//! 完整来源资格先于分页与整单金额，当前事实与冻结依据分别返回。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use application_core::{AuditActor, PageView};
use erp_core::common::time::BusinessDate;
use erp_core::ids::{PayableAccountId, SalesOrderId};
use erp_finance::dto::payable::payment_request::PurchasePaymentRequestQuery;
use erp_finance::entity::payable::{PurchasePaymentRequest, PurchasePaymentRequestStatus};
use erp_finance::repository::prelude::*;
use erp_finance::repository::supplier_deposit_query::eligible_accounts;
use erp_finance::repository::{PayableExt, PurchasePaymentRequestExt};
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_party::repository::prelude::*;
use erp_party::{PartyBankAccountView, PartyExt};
use erp_permissions::purchase_payment_request as payment_permissions;
use erp_procurement::repository::{PurchaseOrderExt, PurchaseOrderRepositoryExt};
use erp_sales::repository::{SalesOrderExt, SalesOrderRepositoryExt};
use erp_supplier::SupplierExt;
use erp_workflow::dto::work_item::WorkItemAllowedAction;
use erp_workflow::ports::work_item_authorization::{AuthorizedTaskFact, WorkItemAuthorizationReadPort};
use erp_workflow::service::approval::document_runtime::load_document_runtime_for_instance;
use erp_workflow::{DocumentType, WorkItemExt, WorkItemStatus, WorkItemType};
use persistence_core::{Executor, Transactional};

use super::list::PaymentRequestList;
use super::previews::frozen_previews;
use super::{
    PaymentRequestCurrentLine, PaymentRequestDepositAccountCandidate, PurchasePaymentRequestReadService,
    PurchasePaymentRequestView,
};
use crate::finance::dto::{DocumentApprovalHistoryPageView, DocumentApprovalView};
use crate::{Error, Result};

impl PurchasePaymentRequestReadService {
    /// 依据全部采购来源过滤后分页，列表和总数共用同一读取事务。
    ///
    /// # 参数
    /// * `actor` / `query` - 当前账号与申请筛选。
    ///
    /// # 返回
    /// 返回整单申请分页，无部分来源泄漏。
    ///
    /// # 错误
    /// 动作拒绝、超过候选上限或读取失败时拒绝。
    pub async fn list(
        &self,
        actor: &AuditActor,
        query: &PurchasePaymentRequestQuery,
    ) -> Result<PageView<PurchasePaymentRequestView>> {
        let this = self.clone();
        let actor = actor.clone();
        let query = query.clone().normalize()?;
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.list_snapshot(&actor, &query, executor).await })
            })
            .await
    }

    /// 处理采购付款申请时，逐采购来源证明普通详情资格，不以申请人字段或供应商访问替代来源范围。
    ///
    /// # 参数
    /// * `actor` / `id` - 当前账号与申请身份。
    ///
    /// # 返回
    /// 返回完整冻结依据和当前余额进度。
    ///
    /// # 错误
    /// 任一来源不可读或申请不存在时均返回 NotFound。
    pub async fn detail(&self, actor: &AuditActor, id: &str) -> Result<PurchasePaymentRequestView> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.detail_read(&actor, &id, executor).await })
            })
            .await
    }

    // 处理采购付款申请时，先取得详情资格再读取申请；动作检查后重新生成最终交付凭证。
    async fn detail_read(
        &self,
        actor: &AuditActor,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<PurchasePaymentRequestView> {
        let scope = self.source_scope(actor, &payment_permissions::DETAIL, executor).await?;
        let request = self.load(id, executor).await?;
        if !self.readable(&request, &scope, executor).await? {
            return Err(crate::errors::payment_request_not_visible());
        }

        let allowed_actions = self.allowed_actions(actor, &request, executor).await?;
        let scope = self.source_scope(actor, &payment_permissions::DETAIL, executor).await?;
        if !self.readable(&request, &scope, executor).await? {
            return Err(crate::errors::payment_request_not_visible());
        }

        let mut view = self.view(request, allowed_actions, executor).await?;
        view.review_lines = Some(self.review_lines(&view.request, executor).await?);
        view.sales_summaries = Some(self.sales_summaries(&view.request, executor).await?);
        view.payee_bank_meta = self.payee_bank_meta(&view.request, executor).await?;
        let (bank_accounts, deposit_accounts) =
            self.supplier_funding_accounts(&view.request, executor).await?;
        view.supplier_bank_accounts = Some(bank_accounts);
        view.supplier_deposit_accounts = Some(deposit_accounts);

        scope.deliver(executor).await?;
        Ok(view)
    }

    /// 处理采购付款申请时，当前审批人和执行人只凭专用任务资格读取本申请必要资料。
    ///
    /// # 参数
    /// * `actor` / `task_id` / `auth` - 当前身份、正式任务与工作流授权器。
    ///
    /// # 返回
    /// 返回同形状整单上下文，不要求全局销售、采购、合同或文件权限。
    ///
    /// # 错误
    /// 任务不匹配、失效、来源版本变化或责任资格改变时拒绝。
    pub async fn task_context(
        &self,
        actor: &AuditActor,
        task_id: &str,
        auth: Arc<dyn WorkItemAuthorizationReadPort>,
    ) -> Result<PurchasePaymentRequestView> {
        let this = self.clone();
        let id = task_id.to_owned();
        let actor_for_tx = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (expected, access) = auth.authorize(&id, &actor_for_tx, executor).await?;
                    let request = this.task_request(&actor_for_tx, &id, &expected, executor).await?;

                    let mut view = this.view(request, Vec::new(), executor).await?;
                    view.review_lines = Some(this.review_lines(&view.request, executor).await?);
                    view.sales_summaries = Some(this.sales_summaries(&view.request, executor).await?);
                    view.payee_bank_meta = this.payee_bank_meta(&view.request, executor).await?;
                    if expected.work_item_type == WorkItemType::SupplierPaymentExecution
                        && expected.allowed_actions.contains(&WorkItemAllowedAction::Process)
                        && view.current_lines.iter().all(|line| !line.source_changed)
                    {
                        view.allowed_actions.push("PAY".into());
                    }

                    this.rbac.validate(&access, executor).await?;
                    Ok::<_, Error>(view)
                })
            })
            .await
    }

    async fn list_snapshot(
        &self,
        actor: &AuditActor,
        query: &PurchasePaymentRequestQuery,
        executor: &mut dyn Executor,
    ) -> Result<PageView<PurchasePaymentRequestView>> {
        let scope = self.source_scope(actor, &payment_permissions::LIST, executor).await?;
        let candidates = self
            .db
            .purchase_payment_requests()
            .scope_candidates(query, scope.root_access()?, executor)
            .await?;
        if candidates.len() > 10_000 {
            return Err(crate::errors::payment_request_query_limit());
        }

        let rows = self.filter_readable(candidates, &scope, executor).await?;

        let mut applicant_ids: Vec<_> = rows.iter().map(|row| row.created_by.clone()).collect();
        applicant_ids.sort();
        applicant_ids.dedup();
        let names = self.db.accounts().names_by_ids(&applicant_ids, executor).await?;
        let page = PaymentRequestList::page(rows, &names, query)?;

        let mut items = Vec::with_capacity(page.items.len());
        for row in page.items {
            let created_by_name = names.get(&row.created_by).cloned();
            items.push(self.view_with_creator_name(row, Vec::new(), created_by_name, executor).await?);
        }

        scope.deliver(executor).await?;
        Ok(PageView { items, total: page.total, page: page.page, page_size: page.page_size })
    }

    pub(super) async fn load(&self, id: &str, executor: &mut dyn Executor) -> Result<PurchasePaymentRequest> {
        self.db
            .purchase_payment_requests()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::payment_request_not_visible)
    }

    pub(super) async fn task_request(
        &self,
        actor: &AuditActor,
        task_id: &str,
        fact: &AuthorizedTaskFact,
        executor: &mut dyn Executor,
    ) -> Result<PurchasePaymentRequest> {
        if fact.business_object_type != "purchase_payment_request"
            || !matches!(
                fact.work_item_type,
                WorkItemType::DocumentApproval | WorkItemType::SupplierPaymentExecution
            )
        {
            return Err(crate::errors::payment_request_not_visible());
        }
        if !task_material_actionable(fact) {
            return Err(crate::errors::payment_task_reader_not_responsible());
        }

        let task = self
            .db
            .work_items()
            .find_by_id(task_id, executor)
            .await?
            .ok_or_else(crate::errors::payment_request_not_visible)?;
        let request = self.load(&fact.business_object_id, executor).await?;
        if task.status != WorkItemStatus::Open
            || task.work_item_type != fact.work_item_type
            || task.owner_user_id.as_deref() != Some(actor.id())
            || task.business_object_id != request.base.id
            || task.business_object_type != fact.business_object_type
            || task.subject_version != fact.subject_version
            || task.subject_version != request.submission_version.to_string()
            || (fact.work_item_type == WorkItemType::DocumentApproval
                && request.status != PurchasePaymentRequestStatus::InApproval)
            || (fact.work_item_type == WorkItemType::SupplierPaymentExecution
                && (request.work_item_id.as_deref() != Some(task_id)
                    || !matches!(
                        request.status,
                        PurchasePaymentRequestStatus::Approved | PurchasePaymentRequestStatus::PartiallyPaid
                    )))
        {
            return Err(crate::errors::payment_request_task_submission_mismatch());
        }
        Ok(request)
    }

    async fn view(
        &self,
        request: PurchasePaymentRequest,
        allowed_actions: Vec<String>,
        executor: &mut dyn Executor,
    ) -> Result<PurchasePaymentRequestView> {
        let created_by_name = self
            .db
            .accounts()
            .names_by_ids(std::slice::from_ref(&request.created_by), executor)
            .await?
            .remove(&request.created_by);
        self.view_with_creator_name(request, allowed_actions, created_by_name, executor).await
    }

    async fn view_with_creator_name(
        &self,
        request: PurchasePaymentRequest,
        allowed_actions: Vec<String>,
        created_by_name: Option<String>,
        executor: &mut dyn Executor,
    ) -> Result<PurchasePaymentRequestView> {
        let (purchases, sales) = frozen_previews(&request.lines, &request.payer_party_id)?;
        let supplier_name = request
            .lines
            .first()
            .and_then(|line| line.source_snapshot.purchase_preview.get("supplier_name"))
            .and_then(|value| value.as_str())
            .unwrap_or(&request.supplier_id)
            .to_string();

        let current_lines = self.current_lines(&request, executor).await?;
        let approval = self.approval(&request, &allowed_actions, executor).await?;
        let attachments = self.attachments(&request, executor).await?;
        let payments = self.payments(&request, executor).await?;
        let credit_uses =
            erp_finance::repository::supplier_credit::uses_by_request(&self.db, &request.base.id, executor)
                .await?;

        Ok(PurchasePaymentRequestView {
            request,
            supplier_name,
            created_by_name,
            purchase_previews: purchases,
            sales_previews: sales,
            current_lines,
            approval,
            allowed_actions,
            attachments,
            payments,
            credit_uses,
            review_lines: None,
            sales_summaries: None,
            payee_bank_meta: None,
            supplier_bank_accounts: None,
            supplier_deposit_accounts: None,
        })
    }

    // 独立读取供应商实时脱敏账户与预存款候选，不依赖来源采购单是否仍存在可申请余额。
    async fn supplier_funding_accounts(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<(Vec<PartyBankAccountView>, Vec<PaymentRequestDepositAccountCandidate>)> {
        let bank_accounts =
            match self.db.supplier_accounts().find_by_id(&request.supplier_id, executor).await? {
                Some(supplier) => self
                    .db
                    .party_bank_accounts()
                    .list_current_on(&supplier.party_id, BusinessDate::today(), executor)
                    .await?
                    .into_iter()
                    .map(PartyBankAccountView::from)
                    .collect(),
                None => Vec::new(),
            };
        let deposit_accounts =
            eligible_accounts(&self.db, &request.payer_party_id, &request.supplier_id, executor)
                .await?
                .iter()
                .map(PaymentRequestDepositAccountCandidate::from)
                .collect();
        Ok((bank_accounts, deposit_accounts))
    }

    async fn current_lines(
        &self,
        request: &PurchasePaymentRequest,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PaymentRequestCurrentLine>> {
        let bank_changed = self.bank_account_changed(request, executor).await?;
        if request.lines.is_empty() {
            return Ok(Vec::new());
        }

        let mut account_ids = Vec::new();
        let mut seen_accounts = HashSet::new();
        let mut order_ids = Vec::new();
        let mut seen_orders = HashSet::new();
        let mut sales_ids = Vec::new();
        let mut seen_sales = HashSet::new();
        for line in &request.lines {
            if seen_accounts.insert(line.payable_account_id.clone()) {
                account_ids.push(PayableAccountId::new(line.payable_account_id.clone()));
            }
            if seen_orders.insert(line.purchase_order_id.clone()) {
                order_ids.push(line.purchase_order_id.clone());
            }
            for source in &line.source_snapshot.sales_sources {
                if seen_sales.insert(source.sales_order_id.clone()) {
                    sales_ids.push(SalesOrderId::new(source.sales_order_id.clone()));
                }
            }
        }

        let accounts: HashMap<String, _> = self
            .db
            .payable_accounts()
            .find_accounts_by_ids(&account_ids, executor)
            .await?
            .into_iter()
            .map(|account| (account.base.id.clone(), account))
            .collect();
        let orders: HashMap<String, _> = self
            .db
            .purchase_orders()
            .find_by_ids(&order_ids, executor)
            .await?
            .into_iter()
            .map(|order| (order.base.id.clone(), order))
            .collect();
        let sales_orders: HashMap<String, _> = if sales_ids.is_empty() {
            HashMap::new()
        } else {
            self.db
                .sales_orders()
                .find_orders_by_ids(&sales_ids, executor)
                .await?
                .into_iter()
                .map(|order| (order.base.id.clone(), order))
                .collect()
        };

        let mut lines = Vec::with_capacity(request.lines.len());
        for line in &request.lines {
            let account = accounts
                .get(&line.payable_account_id)
                .ok_or_else(crate::errors::payment_source_payable_missing)?;
            let order = orders
                .get(&line.purchase_order_id)
                .ok_or_else(crate::errors::payment_source_purchase_missing)?;

            lines.push(PaymentRequestCurrentLine {
                payable_entries: self.payable_entries(&line.payable_account_id, executor).await?,
                purchase_order_id: line.purchase_order_id.clone(),
                payable_account_id: line.payable_account_id.clone(),
                purchase_revision_id: order.stable.current_revision_id.clone(),
                status: order.stable.status.as_str().into(),
                receiving_progress: order.fulfillment_progress.as_str().into(),
                current_gross_total: account.gross_total,
                current_settled_total: account.settled_total,
                current_open_total: account.open_total,
                current_reserved_total: account.payment_request_reserved_total,
                current_available_total: account
                    .open_total
                    .checked_sub(account.payment_request_reserved_total),
                current_invoiceable_total: account.invoiceable_total,
                current_invoiced_total: account.invoiced_total,
                current_open_invoiceable_total: account.open_invoiceable_total,
                source_changed: bank_changed
                    || self.source_changed(request, line, order, account, &sales_orders, executor).await?,
            });
        }
        Ok(lines)
    }

    async fn approval(
        &self,
        request: &PurchasePaymentRequest,
        allowed_actions: &[String],
        executor: &mut dyn Executor,
    ) -> Result<DocumentApprovalView> {
        let binding = self.request_approval_binding(request, executor).await?;
        let mut view = DocumentApprovalView {
            requirement: "PROCESS_REQUIRED".into(),
            definition: self.approval_definition(binding.as_ref(), executor).await?,
            instance: None,
            recent_history: Vec::new(),
            history_page: DocumentApprovalHistoryPageView::default(),
            allowed_actions: Vec::new(),
        };
        view.allowed_actions = approval_actions(request.status, allowed_actions);

        if let Some(instance_id) = request.approval_instance_id.as_deref() {
            let runtime = load_document_runtime_for_instance(
                &self.db,
                DocumentType::PurchasePaymentRequest,
                &request.base.id,
                binding.as_ref(),
                instance_id,
                request.submission_version,
                executor,
            )
            .await?;
            if !runtime.cancellable {
                view.allowed_actions.retain(|action| action != "CANCEL");
            }
            view.instance = Some(runtime.instance);
            view.recent_history = runtime.history.items.into_iter().map(Into::into).collect();
            view.history_page = DocumentApprovalHistoryPageView {
                next_cursor: runtime.history.next_cursor,
                has_more: runtime.history.has_more,
            };
        } else if request.submission_version != 0 {
            return Err(crate::errors::payment_submission_approval_missing());
        }
        Ok(view)
    }
}

// 投影采购付款申请字段时，审批面板只展示已经通过实际对象授权的申请动作。
fn approval_actions(status: PurchasePaymentRequestStatus, authorized: &[String]) -> Vec<String> {
    let action = match status {
        PurchasePaymentRequestStatus::Draft
        | PurchasePaymentRequestStatus::Rejected
        | PurchasePaymentRequestStatus::Withdrawn
            if authorized.iter().any(|action| action == "SUBMIT") =>
        {
            Some("SUBMIT")
        },
        PurchasePaymentRequestStatus::InApproval if authorized.iter().any(|action| action == "WITHDRAW") => {
            Some("CANCEL")
        },
        _ => None,
    };
    action.into_iter().map(str::to_owned).collect()
}

fn task_material_actionable(fact: &AuthorizedTaskFact) -> bool {
    match fact.work_item_type {
        WorkItemType::DocumentApproval => {
            fact.allowed_actions.contains(&WorkItemAllowedAction::Approve)
                || fact.allowed_actions.contains(&WorkItemAllowedAction::Reject)
        },
        WorkItemType::SupplierPaymentExecution => {
            fact.allowed_actions.contains(&WorkItemAllowedAction::Process)
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_identity::testing::unavailable_authorization;
    use mongodb::Client;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;

    #[tokio::test]
    async fn detail_authorization_failure_stops_before_request_reads() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("payment_request_detail_qualification");
        let service = PurchasePaymentRequestReadService::new(db, unavailable_authorization());
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);
        let result = service.detail_read(&actor, "request", &mut SnapshotExecutor::default()).await;
        assert!(matches!(result, Err(Error::Internal(reason)) if reason == "测试授权设施不可用"));
    }

    #[test]
    fn approval_panel_requires_the_real_authorized_action_as_well_as_state() {
        assert!(approval_actions(PurchasePaymentRequestStatus::Draft, &[]).is_empty());
        assert!(approval_actions(PurchasePaymentRequestStatus::InApproval, &["SUBMIT".into()]).is_empty());
        assert_eq!(approval_actions(PurchasePaymentRequestStatus::Draft, &["SUBMIT".into()]), ["SUBMIT"]);
        assert_eq!(
            approval_actions(PurchasePaymentRequestStatus::InApproval, &["WITHDRAW".into()]),
            ["CANCEL"]
        );
    }

    #[test]
    fn task_materials_require_current_action_and_never_accept_view_or_management_only() {
        let mut fact = AuthorizedTaskFact {
            work_item_type: WorkItemType::DocumentApproval,
            business_object_type: "purchase_payment_request".into(),
            business_object_id: "request".into(),
            subject_version: "1".into(),
            allowed_actions: vec![WorkItemAllowedAction::View, WorkItemAllowedAction::Reassign],
        };
        assert!(!task_material_actionable(&fact));
        fact.allowed_actions.push(WorkItemAllowedAction::Approve);
        assert!(task_material_actionable(&fact));

        fact.work_item_type = WorkItemType::SupplierPaymentExecution;
        assert!(!task_material_actionable(&fact));
        fact.allowed_actions = vec![WorkItemAllowedAction::Process];
        assert!(task_material_actionable(&fact));

        fact.work_item_type = WorkItemType::SalesInvoiceExecution;
        assert!(!task_material_actionable(&fact));
    }
}

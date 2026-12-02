//! 草稿不占用应付金额；保存时仍逐单证明申请资格。
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_finance::dto::payable::payment_request::SavePurchasePaymentRequest;
use persistence_core::Transactional;

use super::*;
use crate::FinancePostingPorts;

impl PurchasePaymentRequestProcess {
    /// 创建当前采购经办人的付款申请草稿。
    ///
    /// `req` 为逐应付来源、金额和付款依据；`actor` 为当前已认证申请人。返回不占用额度的申请草稿。来源无资格、金额或收款账户不合法时返回错误。
    pub async fn create(
        &self,
        req: SavePurchasePaymentRequest,
        actor: &AuditActor,
    ) -> Result<PurchasePaymentRequest> {
        if req.expected_version.is_some() {
            return Err(Error::ValidationError(
                crate::errors::messages::finance_posting::CREATE_REVISION_DISALLOWED.into(),
            ));
        }

        let request = PurchasePaymentRequest::new(id_generator::next_id(), req.data, actor.id())?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let actor = actor.clone();
        db.client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { create_draft(&db, &rbac, request, &actor, executor).await })
            })
            .await
    }

    /// 保存草稿、驳回或撤回后的申请资料。
    ///
    /// `id` 为申请身份；`req` 为当前版本与完整表单；`actor` 为具备操作和完整来源资格的当前经办人。返回新版本申请；草稿不占用额度。
    ///
    /// 操作无权、版本变化、已经批准或来源不合法时拒绝。
    pub async fn update(
        &self,
        id: &str,
        req: SavePurchasePaymentRequest,
        actor: &AuditActor,
    ) -> Result<PurchasePaymentRequest> {
        let version = req.expected_version.ok_or_else(|| {
            Error::ValidationError(crate::errors::messages::finance_posting::REVISION_INVALID.into())
        })?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        db.client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let mut request = load(&db, &id, executor).await?;
                    require_sources(&db, &rbac, &request, &actor, "update", executor).await?;
                    ensure_version(&request, version)?;
                    request.update(req.data)?;

                    let sources = require_sources(&db, &rbac, &request, &actor, "update", executor).await?;
                    let basis = source::prepare_submission(
                        &db,
                        &rbac.authorization,
                        &sources,
                        &request,
                        &actor,
                        false,
                        executor,
                    )
                    .await?;
                    request.set_draft_basis(basis)?;

                    db.purchase_payment_requests().update(&mut request, executor).await?;
                    let audit = actor.resource_log(
                        "purchase_payment_request.update",
                        "purchase_payment_request",
                        id,
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    Ok(request)
                })
            })
            .await
    }
}

pub(super) async fn create_draft(
    db: &Database,
    rbac: &FinancePostingPorts,
    mut request: PurchasePaymentRequest,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<PurchasePaymentRequest> {
    let sources = require_sources(db, rbac, &request, actor, "create", executor).await?;
    let basis =
        source::prepare_submission(db, &rbac.authorization, &sources, &request, actor, false, executor)
            .await?;
    request.set_draft_basis(basis)?;
    for line in &request.lines {
        if line.requested_amount > line.open_total.checked_sub(line.other_reserved_total) {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::PROCUREMENT_CHANGED.into(),
            ));
        }
    }

    db.purchase_payment_requests().create(&request, executor).await?;
    let audit = actor.clone().resource_log(
        "purchase_payment_request.create",
        "purchase_payment_request",
        request.base.id.clone(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(request)
}

//! 付款申请自身动作沿每张真实采购来源授权，部分可见不得交付整单。

use std::collections::{HashMap, HashSet};

use application_core::AuditActor;
use erp_core::ids::PayableAccountId;
use erp_finance::entity::payable::{PayableAccount, PayableSourceType, PurchasePaymentRequest};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_identity::CompiledAccess;
use erp_permissions::Permission as PaymentPermission;
use persistence_core::Executor;

use super::PurchasePaymentRequestReadService;
use crate::Result;
use crate::finance::funds_scope::{FundsAuthorization, SourceQuery};

pub(super) struct PaymentReadScope {
    scope: SourceQuery,
    authorization: FundsAuthorization,
}
impl PaymentReadScope {
    pub(super) fn root_access(&self) -> Result<&CompiledAccess> {
        self.authorization.root_access()
    }
    pub(super) async fn deliver(&self, executor: &mut dyn Executor) -> Result<()> {
        self.authorization.deliver(executor).await
    }
}

impl PurchasePaymentRequestReadService {
    pub(super) async fn source_scope(
        &self,
        actor: &AuditActor,
        permission: &PaymentPermission,
        executor: &mut dyn Executor,
    ) -> Result<PaymentReadScope> {
        let (_, authorization) =
            self.funds_access().resolve_with_purchase(actor, permission, executor).await?;
        let scope = authorization
            .purchase_scope
            .clone()
            .ok_or_else(crate::errors::payment_request_purchase_source_missing)?;
        Ok(PaymentReadScope { scope, authorization })
    }

    pub(super) async fn readable(
        &self,
        request: &PurchasePaymentRequest,
        scope: &PaymentReadScope,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let ids = erp_finance::repository::payable::payment_request::request_source_ids(
            &self.db, request, executor,
        )
        .await?;
        if ids.is_empty() {
            return Ok(false);
        }
        let allowed = scope.scope.ids_in(&self.db, &ids, executor).await?.into_iter().collect::<HashSet<_>>();
        Ok(ids.iter().all(|id| allowed.contains(id)))
    }

    pub(super) async fn filter_readable(
        &self,
        candidates: Vec<PurchasePaymentRequest>,
        scope: &PaymentReadScope,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PurchasePaymentRequest>> {
        let mut fallback_account_ids = Vec::new();
        let mut seen_account_ids = HashSet::new();
        for candidate in &candidates {
            if candidate.lines.is_empty() {
                for line in &candidate.data.lines {
                    if seen_account_ids.insert(line.payable_account_id.clone()) {
                        fallback_account_ids.push(PayableAccountId::new(line.payable_account_id.clone()));
                    }
                }
            }
        }
        let accounts_by_id: HashMap<String, PayableAccount> = if fallback_account_ids.is_empty() {
            HashMap::new()
        } else {
            self.db
                .payable_accounts()
                .find_accounts_by_ids(&fallback_account_ids, executor)
                .await?
                .into_iter()
                .map(|account| (account.base.id.clone(), account))
                .collect()
        };

        let mut candidate_sources = Vec::with_capacity(candidates.len());
        let mut unique_po_ids = Vec::new();
        let mut seen_po_ids = HashSet::new();
        for candidate in candidates {
            let source_ids = if !candidate.lines.is_empty() {
                Some(candidate.lines.iter().map(|line| line.purchase_order_id.clone()).collect::<Vec<_>>())
            } else {
                let mut ids = Vec::with_capacity(candidate.data.lines.len());
                let mut valid = !candidate.data.lines.is_empty();
                for line in &candidate.data.lines {
                    match accounts_by_id.get(&line.payable_account_id) {
                        Some(account) if account.source_type == PayableSourceType::PurchaseOrder => {
                            ids.push(account.source_document_id.clone());
                        },
                        _ => {
                            valid = false;
                            break;
                        },
                    }
                }
                if valid { Some(ids) } else { None }
            };
            if let Some(ids) = &source_ids {
                for id in ids {
                    if seen_po_ids.insert(id.clone()) {
                        unique_po_ids.push(id.clone());
                    }
                }
            }
            candidate_sources.push((candidate, source_ids));
        }

        let mut allowed = HashSet::new();
        for chunk in unique_po_ids.chunks(500) {
            allowed.extend(scope.scope.ids_in(&self.db, chunk, executor).await?);
        }

        Ok(candidate_sources
            .into_iter()
            .filter_map(|(candidate, source_ids)| {
                source_ids
                    .filter(|ids| !ids.is_empty() && ids.iter().all(|id| allowed.contains(id)))
                    .map(|_| candidate)
            })
            .collect())
    }
}

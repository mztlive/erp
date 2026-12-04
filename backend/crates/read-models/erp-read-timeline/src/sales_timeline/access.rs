//! 时间线按关联对象的实际所属领域核验详情资格。
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_finance::repository::{PurchasePaymentRequestExt, PurchasePaymentRequestSnapshotExt};
use erp_identity::AuthorizationService;
use erp_permissions::{purchase_order, sales_order};
use erp_procurement::service::purchase_order::access::PurchaseAccess;
use erp_query_error::{Error, Result};
use erp_returns::repository::ReturnsExt;
use erp_sales::service::sales_order::access::SalesAccess;
use erp_workflow::{DocumentType, WorkflowAuthorizationPort};
use mongodb::Database;
use persistence_core::Executor;

use super::policy::ReadPolicy;
use super::{TimelineAccessPort, TimelineDocument};

pub(super) struct DocumentAccess<A> {
    pub(super) db: Database,
    pub(super) authorization: Arc<AuthorizationService>,
    pub(super) purchase: PurchaseAccess,
    pub(super) approval: A,
}

#[async_trait]
impl<A: WorkflowAuthorizationPort> TimelineAccessPort for DocumentAccess<A> {
    async fn readable(
        &self,
        actor: &AuditActor,
        document: &TimelineDocument,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        match self.read(actor, document, executor).await {
            Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
            result => result,
        }
    }
}

impl<A: WorkflowAuthorizationPort> DocumentAccess<A> {
    async fn read(
        &self,
        actor: &AuditActor,
        document: &TimelineDocument,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let policy = ReadPolicy::for_document(document.kind);
        let permission = policy.permission(document.kind);
        if !self.authorization.has_permission(actor, &permission, executor).await? {
            return Ok(false);
        }
        match policy {
            ReadPolicy::Invoice => {
                let access = self.authorization.query(actor, &permission, executor).await?;
                let readable =
                    super::invoice_access::readable(&self.db, &document.id, &access, executor).await?;
                self.authorization.validate(&access, executor).await?;
                Ok(readable)
            },
            ReadPolicy::PaymentRequest => self.payment_request(actor, &document.id, executor).await,
            ReadPolicy::SalesReturn => self.sales_return(actor, &document.id, executor).await,
            ReadPolicy::PurchaseReturn => self.purchase_return(actor, &document.id, executor).await,
            ReadPolicy::Fulfillment => self.fulfillment(actor, document, executor).await,
            ReadPolicy::ApprovalSource => self
                .approval
                .approval_source_readable(actor, document.kind, &document.id, executor)
                .await
                .map_err(Into::into),
        }
    }

    async fn sales_return(&self, actor: &AuditActor, id: &str, executor: &mut dyn Executor) -> Result<bool> {
        use erp_fulfillment::repository::fulfillment::delivery_warehouse_lookup;
        use erp_permissions::{internal, returns};
        use erp_returns::repository::returns::sales_scope::ReturnDutyScope;
        let has_sales = self.authorization.has_permission(actor, &sales_order::DETAIL, executor).await?;
        let has_purchase =
            self.authorization.has_permission(actor, &purchase_order::DETAIL, executor).await?;
        let mut duty = ReturnDutyScope::default();
        if self
            .authorization
            .has_permission(actor, &returns::SALES_RETURN_SALES_RETURN_CASE_INSPECT, executor)
            .await?
            && self
                .authorization
                .has_permission(actor, &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES, executor)
                .await?
        {
            let access = self
                .authorization
                .query(actor, &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES, executor)
                .await?;
            duty.authorized_warehouse_ids =
                erp_warehouse::repository::authorized_warehouse_ids(&self.db, &access, executor).await?;
            self.authorization.validate(&access, executor).await?;
        }
        duty.assigned_case_ids = erp_workflow::repository::work_item::assigned_sales_return_case_ids(
            &self.db,
            actor.id(),
            executor,
        )
        .await?;
        if has_sales {
            let (context, scope) = SalesAccess::new(self.db.clone(), self.authorization.clone())
                .resolve(actor, &sales_order::DETAIL, executor)
                .await?;
            scope.ensure_current(executor)?;
            let visible = ReturnDutyScope::default()
                .contains_case(
                    &self.db,
                    id,
                    Some(scope.return_source_lookup()),
                    None,
                    delivery_warehouse_lookup(),
                    executor,
                )
                .await?;
            context.validate(executor).await?;
            if visible {
                return Ok(true);
            }
        }
        if has_purchase {
            let (_, scope) = self.purchase.resolve(actor, &purchase_order::DETAIL, executor).await?;
            scope.ensure_current(executor)?;
            let visible = duty
                .contains_case(
                    &self.db,
                    id,
                    None,
                    Some(scope.return_source_lookup()),
                    delivery_warehouse_lookup(),
                    executor,
                )
                .await?;
            scope.validate(executor).await?;
            return Ok(visible);
        }
        if duty.is_empty() {
            return Ok(false);
        }
        duty.contains_case(&self.db, id, None, None, delivery_warehouse_lookup(), executor).await
    }

    async fn purchase_return(
        &self,
        actor: &AuditActor,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let Some(order) = self.db.purchase_return_orders().find_by_id(id, executor).await? else {
            return Ok(false);
        };
        // 与退货详情一致，使用真实来源采购单重新检查 detail 范围。
        self.purchase
            .require_object(actor, &purchase_order::DETAIL, order.purchase_order_id.as_ref(), executor)
            .await?;
        Ok(true)
    }

    async fn payment_request(
        &self,
        actor: &AuditActor,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let Some(request) = self.db.purchase_payment_requests().find_by_id(id, executor).await? else {
            return Ok(false);
        };
        let access = self
            .authorization
            .query(actor, &erp_permissions::purchase_payment_request::DETAIL, executor)
            .await?;
        use erp_procurement::repository::PurchaseOrderExt;
        access
            .source_id_stages(
                &erp_identity::entity::authorization::RelationKey::parse("purchase_source")?,
                "purchase_order",
                Database::PURCHASE_ORDERS,
            )
            .map_err(|_| Error::ValidationError("付款申请缺少采购来源".into()))?;
        if !self.payment_sources_visible(&request, &access, executor).await? {
            return Ok(false);
        }
        for snapshot in self.db.purchase_payment_request_snapshots().find_for_request(id, executor).await? {
            if !self.payment_sources_visible(&snapshot.request, &access, executor).await? {
                return Ok(false);
            }
        }
        self.authorization.validate(&access, executor).await?;
        Ok(true)
    }

    async fn payment_sources_visible(
        &self,
        request: &erp_finance::entity::payable::PurchasePaymentRequest,
        access: &erp_identity::CompiledAccess,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        use erp_finance::repository::payable::payment_request::request_source_ids;
        let ids = request_source_ids(&self.db, request, executor).await?;
        if ids.is_empty() {
            return Ok(false);
        }
        let allowed: std::collections::HashSet<_> =
            erp_procurement::repository::purchase_order::funds_scope::versions(
                &self.db, access, &ids, executor,
            )
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect();
        Ok(ids.iter().all(|id| allowed.contains(id)))
    }

    async fn fulfillment(
        &self,
        actor: &AuditActor,
        document: &TimelineDocument,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if document.kind == DocumentType::PurchaseReceipt {
            let Some(id) = &document.purchase_order_id else {
                return Ok(false);
            };
            self.purchase.require_object(actor, &purchase_order::DETAIL, id, executor).await?;
        } else {
            let Some(id) = &document.sales_order_id else {
                return Ok(false);
            };
            SalesAccess::new(self.db.clone(), self.authorization.clone())
                .require_object(actor, &sales_order::DETAIL, id, executor)
                .await?;
        }
        Ok(true)
    }
}

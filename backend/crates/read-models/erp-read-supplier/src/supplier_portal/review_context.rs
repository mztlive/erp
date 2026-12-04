//! 内部新品核对的明确商品和既有供给候选，不把订货码相似性当作匹配决定。

use application_core::AuditActor;
use erp_catalog::CatalogExt;
use erp_catalog::portal::{
    CatalogPortalExt, CatalogPortalService, CategoryMappingSuggestion, DraftStatus, DuplicateCandidate,
};
use erp_identity::{PortalActor, PortalIdentityService};
use erp_supplier::SupplierExt;
use erp_supplier::portal::CooperationRepository;
use erp_supply::SupplierOfferingExt;
use erp_supply::dto::supplier_offering::SupplierOfferingTermsWrite;
use erp_supply::entity::supplier_offering::{SupplierOffering, SupplierOfferingRevision};
use erp_supply::portal::{PortalOfferingService, PortalSupplyExt};
use erp_supply::repository::supplier_offering::active::existing_offerings;
use persistence_core::{Executor, Transactional};
use serde::Serialize;
use serde_json::{Value, json};

use super::repository::review_context::pending_applications;
use super::{PortalApplicationView, SupplierPortalReadService};
use crate::{Result, errors};

/// 本供应商精确订货码下可读的供给身份，审核人仍须明确选择并冻结版本。
#[derive(Debug, Serialize)]
pub struct ExistingOfferingReviewCandidate {
    pub row_id: String,
    pub offering_id: String,
    pub expected_offering_version: u64,
    pub expected_revision_no: u32,
    pub sku_id: String,
    pub supplier_sku_code: String,
    pub name: String,
}

/// 申请授权与商品、供给对象范围共同限制的内部核对上下文。
#[derive(Debug, Serialize)]
pub struct PortalNewProductReviewContext {
    pub duplicates: Vec<DuplicateCandidate>,
    pub existing_offerings: Vec<ExistingOfferingReviewCandidate>,
    pub category_mapping_suggestion: Option<CategoryMappingSuggestion>,
}

impl SupplierPortalReadService {
    /// 处理门户新品审核核对时，读取本供给已提交待采购确认的条款与停供申请。
    ///
    /// # 参数
    /// `actor` 为门户身份，`offering_id` 为精确供给，`executor` 为同一读取执行器。
    ///
    /// # 返回
    /// 只含本供应商该供给的待确认允许列表，至多100项。
    ///
    /// # 错误
    /// 账号、绑定或供应商失效，供给越界，结果超限或持久化错误时拒绝。
    pub async fn pending_offering_applications(
        &self,
        actor: &PortalActor,
        offering_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<PortalApplicationView>> {
        let current = PortalIdentityService::new(self.db.clone())
            .validate_session(
                &actor.account_id,
                &actor.account,
                actor.account_version,
                actor.binding_version,
                executor,
            )
            .await?;
        if current.supplier_id != actor.supplier_id {
            return Err(errors::authentication_expired());
        }
        self.portal_supplier(&current, executor).await?;
        PortalOfferingService::new(self.db.clone())
            .require_owned_offering(&current.supplier_id, &current.audit_actor(), offering_id, executor)
            .await?;
        pending_applications(&self.db, &current.supplier_id, offering_id, executor)
            .await?
            .iter()
            .map(PortalApplicationView::from_offering)
            .collect()
    }

    // 处理门户新品审核核对时，读取原冻结目标当前正式事实，供内部审核逐字段比较。
    //
    // 调用参数：
    // `request_id` 为精确申请，`actor` 为内部账号，`executor` 为本次读取执行器。
    //
    // 供给返回当前正式条款和版本，合作返回当前正式付款条件；新品和首次报价为空。
    //
    // 申请或供给不可见、目标归属异常、正式版本缺失或持久化错误时拒绝。
    pub(super) async fn current_application_facts(
        &self,
        request_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        review_snapshot(executor)?;
        let authorization = self.internal_authorization()?;
        if !authorization.request_readable(actor, request_id, executor).await? {
            return Err(errors::supplier_application_not_accessible());
        }

        if let Some(app) = self.db.portal_applications().find_by_id(request_id, executor).await? {
            let frozen =
                app.submissions.last().map(|submission| &submission.snapshot).unwrap_or(&app.snapshot);
            let Some((id, expected_version, expected_revision_no)) = frozen.target() else {
                return Ok(Value::Null);
            };
            if !authorization.offering_readable(actor, id, executor).await? {
                return Err(errors::supplier_application_not_accessible());
            }

            let mut facts = self.current_offering_facts(&app.supplier_id, id, executor).await?;
            facts["expected_offering_version"] = json!(expected_version);
            facts["expected_revision_no"] = json!(expected_revision_no);
            return Ok(facts);
        }
        if let Some(app) = CooperationRepository::new(&self.db).find_any(request_id, executor).await? {
            return self.current_cooperation_facts(&app.supplier_id, executor).await;
        }
        if self.db.new_product_drafts().find_by_id(request_id, executor).await?.is_some() {
            return Ok(Value::Null);
        }
        Err(errors::supplier_application_not_accessible())
    }

    /// 装配门户新品审核核对时，读取新品的公司重复候选和精确既有供给引用。
    ///
    /// # 参数
    /// `request_id` 为精确申请，`q` 为可选搜索，`actor` 为内部账号；
    /// `catalog` 必须装配正式商品范围授权；入口负责覆盖全部读取的快照事务。
    ///
    /// # 返回
    /// 返回可维护商品候选及本供应商、原订货码下可读的供给版本。
    ///
    /// # 错误
    /// 申请不可见、授权未装配、候选资料非法或数据库错误时拒绝。
    pub async fn new_product_review_context(
        &self,
        request_id: &str,
        q: Option<&str>,
        actor: &AuditActor,
        catalog: &CatalogPortalService,
    ) -> Result<PortalNewProductReviewContext> {
        let service = self.clone();
        let catalog = catalog.clone();
        let request_id = request_id.to_owned();
        let q = q.map(str::to_owned);
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service
                        .read_new_product_context(&request_id, q.as_deref(), &actor, &catalog, executor)
                        .await
                })
            })
            .await
    }

    // 读取门户新品审核核对时，查重及所有申请、供给和分类补齐均加入公开入口的原快照。
    async fn read_new_product_context(
        &self,
        request_id: &str,
        q: Option<&str>,
        actor: &AuditActor,
        catalog: &CatalogPortalService,
        executor: &mut dyn Executor,
    ) -> Result<PortalNewProductReviewContext> {
        review_snapshot(executor)?;
        let existing_offerings =
            self.existing_offering_review_candidates(request_id, actor, executor).await?;
        let duplicates = match q.map(str::trim).filter(|query| !query.is_empty()) {
            Some(query) => catalog.duplicate_candidates(query, actor, executor).await?,
            None => Vec::new(),
        };

        let draft = self
            .db
            .new_product_drafts()
            .find_by_id(request_id, executor)
            .await?
            .ok_or_else(errors::supplier_application_not_accessible)?;
        let input = draft.frozen_input.as_ref().unwrap_or(&draft.draft);
        let category_mapping_suggestion = if input.category.raw_name.trim().is_empty() {
            None
        } else {
            catalog
                .category_mapping_suggestion(
                    &draft.supplier_id,
                    &input.category.raw_name,
                    input.product_kind,
                    executor,
                )
                .await?
        };
        Ok(PortalNewProductReviewContext { duplicates, existing_offerings, category_mapping_suggestion })
    }

    // 准备门户新品审核核对候选时，为已授权新品详情提供明确的既有供给版本，不猜测其他订货码。
    //
    // 调用参数：
    // `request_id` 为新品申请，`actor` 为内部账号，`executor` 为本次执行器。
    //
    // 返回当前待确认原稿每行的精确同供应商、同订货码候选；其他状态为空。
    //
    // 失败边界：
    // 非内部身份或未装配授权时返回 `Forbidden`。申请不存在或越权时返回 `NotFound`。
    // 供给当前版本缺失、归属异常或 SKU 资料缺失时返回 `ConflictError`。
    // 待确认原稿关联损坏或仓储读取失败时返回对应错误。
    pub(super) async fn existing_offering_review_candidates(
        &self,
        request_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ExistingOfferingReviewCandidate>> {
        review_snapshot(executor)?;
        let authorization = self.internal_authorization()?;
        if !authorization.request_readable(actor, request_id, executor).await? {
            return Err(errors::supplier_application_not_accessible());
        }

        let draft = self
            .db
            .new_product_drafts()
            .find_by_id(request_id, executor)
            .await?
            .ok_or_else(errors::supplier_application_not_accessible)?;
        if draft.status != DraftStatus::Pending {
            return Ok(Vec::new());
        }

        let mut result = Vec::new();
        for row in &draft.submitted()?.skus {
            let candidates =
                existing_offerings(&self.db, &draft.supplier_id, row.ordering_code.trim(), executor).await?;
            for offering in candidates {
                if authorization.offering_readable(actor, &offering.base.id, executor).await? {
                    result.push(self.existing_candidate(&row.row_id, offering, executor).await?);
                }
            }
        }
        Ok(result)
    }

    async fn existing_candidate(
        &self,
        row_id: &str,
        offering: SupplierOffering,
        executor: &mut dyn Executor,
    ) -> Result<ExistingOfferingReviewCandidate> {
        let revision_id = offering
            .stable
            .current_revision_id
            .as_ref()
            .ok_or_else(errors::existing_offering_revision_missing)?;
        let revision = self
            .db
            .supplier_offering_revisions()
            .find_by_id(revision_id.as_ref(), executor)
            .await?
            .ok_or_else(errors::existing_offering_revision_missing)?;
        if revision.supplier_offering_id.as_ref() != offering.base.id {
            return Err(errors::existing_offering_revision_owner_mismatch());
        }

        let sku = self
            .db
            .skus()
            .find_by_id(offering.sku_id.as_ref(), executor)
            .await?
            .ok_or_else(errors::existing_offering_sku_missing)?;
        let sku_revision = self
            .db
            .catalog()
            .current_sku_revision(&sku, executor)
            .await?
            .ok_or_else(errors::existing_offering_sku_facts_missing)?;

        Ok(ExistingOfferingReviewCandidate {
            row_id: row_id.into(),
            offering_id: offering.base.id,
            expected_offering_version: offering.base.version,
            expected_revision_no: revision.revision.revision_no,
            sku_id: offering.sku_id.to_string(),
            supplier_sku_code: offering.supplier_sku_code,
            name: sku_revision.name,
        })
    }

    async fn current_offering_facts(
        &self,
        supplier_id: &str,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        let offering = self
            .db
            .supplier_offerings()
            .find_by_id(id, executor)
            .await?
            .filter(|offering| offering.supplier_id.as_ref() == supplier_id)
            .ok_or_else(errors::supplier_application_not_accessible)?;
        let pointer = offering
            .stable
            .current_revision_id
            .as_ref()
            .ok_or_else(errors::current_offering_revision_missing)?;
        let revision = self
            .db
            .supplier_offering_revisions()
            .find_by_id(pointer.as_ref(), executor)
            .await?
            .ok_or_else(errors::current_offering_revision_missing)?;
        if revision.supplier_offering_id.as_ref() != offering.base.id {
            return Err(errors::current_offering_revision_owner_mismatch());
        }
        Ok(json!({"offering_id":offering.base.id,"version":offering.base.version,
            "revision_id":revision.base.id,"revision_no":revision.revision.revision_no,
            "status":offering.stable.status,"terms":formal_terms(&revision)}))
    }

    async fn current_cooperation_facts(
        &self,
        supplier_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Value> {
        let supplier = self
            .db
            .supplier_accounts()
            .find_by_id(supplier_id, executor)
            .await?
            .ok_or_else(errors::supplier_application_not_accessible)?;
        let pointer = supplier
            .current_commercial_profile_revision_id
            .as_ref()
            .ok_or_else(errors::current_cooperation_revision_missing)?;
        let profile = self
            .db
            .supplier_commercial_profile_revisions()
            .find_by_id(pointer.as_ref(), executor)
            .await?
            .ok_or_else(errors::current_cooperation_revision_missing)?;
        if profile.supplier_id.as_ref() != supplier_id {
            return Err(errors::current_cooperation_revision_owner_mismatch());
        }
        Ok(json!({"supplier_version":supplier.base.version,"current_profile_id":profile.base.id,
            "profile_revision_no":profile.revision.revision_no,"settlement_mode":profile.settlement_mode,
            "reconciliation_cycle":profile.reconciliation_cycle,"payment_term":profile.effective_payment_term_code()}))
    }
}

fn formal_terms(revision: &SupplierOfferingRevision) -> SupplierOfferingTermsWrite {
    SupplierOfferingTermsWrite {
        dropship_supply_price_gross: revision.dropship_supply_price_gross.to_string(),
        bulk_supply_price_gross: revision.bulk_supply_price_gross.map(|value| value.to_string()),
        input_tax_rate: revision.input_tax_rate.to_string(),
        bulk_minimum_order_quantity: revision.bulk_minimum_order_quantity.map(|value| value.to_string()),
        product_capabilities: revision.product_capabilities.clone(),
        valid_from: revision.valid_from.to_string(),
        valid_to: revision.valid_to.map(|date| date.to_string()),
    }
}

// 处理门户新品审核核对时，原稿、当前事实与核对候选必须来自同一可核验快照。
fn review_snapshot(executor: &mut dyn Executor) -> Result<()> {
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(errors::supplier_portal_management_unavailable());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use erp_catalog::{CatalogAccess, CatalogService, EmptyFileAssetFacts, FailClosedAuditPort};
    use erp_identity::testing::unavailable_authorization;
    use persistence_core::testing::SnapshotExecutor;
    use persistence_core::{NoTransaction, ReadExecutor};

    use super::*;
    use crate::Error;
    use crate::supplier_portal::testing::{Outcome, service};

    fn catalog(service: &SupplierPortalReadService) -> CatalogPortalService {
        let db = service.db.clone();
        let access = CatalogAccess::new(db.clone(), unavailable_authorization());
        CatalogPortalService::new(
            db.clone(),
            CatalogService::new(db, Arc::new(FailClosedAuditPort), Arc::new(EmptyFileAssetFacts), access),
        )
    }

    #[tokio::test]
    async fn review_context_steps_keep_original_snapshot_and_authorization_denials_before_data_reads() {
        let (service, authorization, actor) = service(Outcome::Denied).await;
        let catalog = catalog(&service);
        let mut executor = SnapshotExecutor::default();
        let expected = &mut executor as *mut SnapshotExecutor as usize;
        assert!(matches!(
            service.current_application_facts("request", &actor, &mut executor).await,
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            service.existing_offering_review_candidates("request", &actor, &mut executor).await,
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            service.read_new_product_context("request", Some("query"), &actor, &catalog, &mut executor).await,
            Err(Error::NotFound(_))
        ));

        assert_eq!(
            *authorization.calls.lock().unwrap(),
            vec![
                ("request", "request".into(), expected),
                ("request", "request".into(), expected),
                ("request", "request".into(), expected),
            ]
        );
    }

    #[tokio::test]
    async fn review_context_refuses_non_snapshot_before_request_and_duplicate_reads() {
        let (service, authorization, actor) = service(Outcome::Allowed).await;
        let catalog = catalog(&service);
        for executor in [&mut NoTransaction as &mut dyn Executor, &mut ReadExecutor::default()] {
            assert!(matches!(
                service.current_application_facts("request", &actor, executor).await,
                Err(Error::ValidationError(_))
            ));
            assert!(matches!(
                service.existing_offering_review_candidates("request", &actor, executor).await,
                Err(Error::ValidationError(_))
            ));
            assert!(matches!(
                service.read_new_product_context("request", Some("query"), &actor, &catalog, executor).await,
                Err(Error::ValidationError(_))
            ));
        }
        assert!(authorization.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn review_context_does_not_turn_changed_authorization_into_missing_application() {
        let (service, _, actor) = service(Outcome::Failed).await;
        let catalog = catalog(&service);
        let result = service
            .read_new_product_context("request", None, &actor, &catalog, &mut SnapshotExecutor::default())
            .await;
        assert!(
            matches!(result, Err(Error::ConflictError(message)) if message.starts_with("DATA_SCOPE_CHANGED"))
        );
    }
}

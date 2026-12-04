use application_core::AuditActor;
use erp_audit::PreparedBusinessAudit;
use erp_audit::execution::persist_prepared;
use erp_identity::AccessTarget;
use erp_permissions::catalog;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::CatalogService;
use super::support::ensure_version;
use crate::dto::{
    MoveProductCategoryRequest, PageView, ProductCategoryListParams, ProductCategoryView, SortDir,
    UpdateProductCategoryRequest,
};
use crate::entity::catalog::ProductCategoryId;
use crate::entity::catalog::product_category::ProductCategoryUpdate;
#[cfg(test)]
use crate::error::Error;
use crate::error::Result;
use crate::repository::prelude::*;
use crate::repository::{CatalogExt, CategoryParentChainFact, ProductCategoryFilter};

impl CatalogService {
    // ---------- 商品分类（树形字典） ----------

    /// 分页查询商品分类列表。
    ///
    /// 失败情形如下：
    /// * `ValidationError` - 分页参数非法或排序字段不在白名单
    /// * `RepositoryError` - 数据库查询失败
    ///
    /// 返回契约形状的分页视图（`items`/`total`/`page`/`page_size`）。
    ///
    /// `params` 为查询参数（`category_code`/`name`/`parent_category_id`/`status` 扁平筛选）。
    pub async fn product_category_list(
        &self,
        actor: &AuditActor,
        params: &ProductCategoryListParams,
    ) -> Result<PageView<ProductCategoryView>> {
        let service = self.clone();
        let actor = actor.clone();
        let params = params.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { service.product_category_list_snapshot(&actor, &params, executor).await },
                )
            })
            .await
    }

    // 分页查询商品分类，沿用公开入口提供的授权快照完成查询。
    async fn product_category_list_snapshot(
        &self,
        actor: &AuditActor,
        params: &ProductCategoryListParams,
        executor: &mut dyn Executor,
    ) -> Result<PageView<ProductCategoryView>> {
        self.data_scope
            .authorization
            .require(actor, &catalog::PRODUCT_CATEGORY_LIST, AccessTarget::Operation, executor)
            .await?;

        params.validate()?;
        let query = params.normalized()?;
        let filter = ProductCategoryFilter {
            q: query.q,
            category_code: query.category_code,
            name: query.name,
            parent_category_id: query.parent_category_id,
            status: query.status,
            page: query.paging.page,
            page_size: query.paging.page_size,
            sort_by: Some(query.paging.sort_by.to_string()),
            sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
        };

        let page = self.db.product_categories().search_product_categories(&filter, executor).await?;
        let items = page.items.into_iter().map(ProductCategoryView::from).collect();
        Ok(PageView { items, total: page.total, page: filter.page, page_size: filter.page_size })
    }

    /// 更新商品分类（乐观锁语义；名称、类型、状态与可选父级变更原子提交）。
    ///
    /// 失败情形如下：
    /// * `NotFound` - 分类不存在
    /// * `ConflictError` - 期望版本与当前版本不一致
    ///
    /// `req` 为更新请求（含期望版本）。
    pub async fn product_category_update(
        &self,
        id: &str,
        req: UpdateProductCategoryRequest,
        actor: &AuditActor,
    ) -> Result<ProductCategoryView> {
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { service.product_category_update_stage(&id, req, &actor, executor).await },
                )
            })
            .await
    }

    // 更新商品分类，在原事务内完成授权、关联事实核对和写入与审计。
    async fn product_category_update_stage(
        &self,
        id: &str,
        req: UpdateProductCategoryRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<ProductCategoryView> {
        self.data_scope
            .authorization
            .require(actor, &catalog::PRODUCT_CATEGORY_UPDATE, AccessTarget::Operation, executor)
            .await?;

        req.validate()?;
        let mut category = self.load_category(id, executor).await?;
        ensure_version(category.base.version, req.version)?;
        if let Some(parent_change) = &req.parent_change {
            self.ensure_parent_chain_ok(
                &category.base.id,
                parent_change.parent_category_id.as_ref(),
                executor,
            )
            .await?;
        }

        category.update(
            ProductCategoryUpdate { name: req.name, product_kind: req.product_kind, status: req.status },
            actor.id(),
        )?;
        if let Some(parent_change) = req.parent_change {
            category.set_parent(parent_change.parent_category_id, actor.id())?;
        }

        let audit = PreparedBusinessAudit::resource(
            actor.clone(),
            "product_category.update",
            "product_category",
            category.base.id.clone(),
        )?;
        self.db.product_categories().update(&mut category, executor).await?;
        persist_prepared(&self.db, &audit, executor).await?;
        Ok(category.into())
    }

    /// 移动商品分类到新父分类（树形维护；成环检测在服务层完成）。
    ///
    /// 沿新父分类的祖先链上溯，命中本节点即拒绝；`None` 表示提升为根分类。
    ///
    /// 失败情形如下：
    /// * `NotFound` - 分类或新父分类不存在
    /// * `ConflictError` - 期望版本与当前版本不一致
    /// * `BusinessLogicError` - 移动将形成环
    ///
    /// `req` 为移动请求（含期望版本与新父分类）。
    pub async fn product_category_move(
        &self,
        id: &str,
        req: MoveProductCategoryRequest,
        actor: &AuditActor,
    ) -> Result<ProductCategoryView> {
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.product_category_move_stage(&id, req, &actor, executor).await })
            })
            .await
    }

    // 移动商品分类，在原事务内完成授权、关联事实核对和写入与审计。
    async fn product_category_move_stage(
        &self,
        id: &str,
        req: MoveProductCategoryRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<ProductCategoryView> {
        self.data_scope
            .authorization
            .require(actor, &catalog::PRODUCT_CATEGORY_UPDATE, AccessTarget::Operation, executor)
            .await?;

        req.validate()?;
        let mut category = self.load_category(id, executor).await?;
        ensure_version(category.base.version, req.version)?;
        self.ensure_parent_chain_ok(&category.base.id, req.parent_category_id.as_ref(), executor).await?;

        category.set_parent(req.parent_category_id, actor.id())?;
        let audit = PreparedBusinessAudit::resource(
            actor.clone(),
            "product_category.move",
            "product_category",
            category.base.id.clone(),
        )?;
        self.db.product_categories().update(&mut category, executor).await?;
        persist_prepared(&self.db, &audit, executor).await?;
        Ok(category.into())
    }

    /// 删除商品分类（软删除，乐观锁语义）。
    ///
    /// 存在子分类时拒绝删除（数据模型 §6.3：树形维护页不允许留下孤儿子树）。
    ///
    /// 失败情形如下：
    /// * `NotFound` - 分类不存在
    /// * `BusinessLogicError` - 分类下存在子分类
    /// * `ConflictError` - 并发修改（CAS 冲突）
    pub async fn product_category_delete(&self, id: &str, actor: &AuditActor) -> Result<()> {
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.product_category_delete_stage(&id, &actor, executor).await })
            })
            .await
    }

    // 删除商品分类，在原事务内完成授权、关联事实核对和写入与审计。
    async fn product_category_delete_stage(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.data_scope
            .authorization
            .require(actor, &catalog::PRODUCT_CATEGORY_DELETE, AccessTarget::Operation, executor)
            .await?;

        let mut category = self.load_category(id, executor).await?;
        let has_children = self.db.product_categories().has_children(id, executor).await?;
        if has_children {
            return Err(crate::error::messages::catalog::delete_disallowed());
        }

        let audit = PreparedBusinessAudit::resource(
            actor.clone(),
            "product_category.delete",
            "product_category",
            category.base.id.clone(),
        )?;
        self.db.product_categories().soft_delete(&mut category, executor).await?;
        persist_prepared(&self.db, &audit, executor).await?;
        Ok(())
    }

    // ---------- 商品品牌 ----------
    /// 新建或移动分类前，在原读取或写事务内检查新父分类的完整祖先链；`None` 表示根分类。
    /// 仓储一次返回链路事实；父级缺失、命中当前节点、成环或超过查询深度均拒绝。
    pub async fn ensure_parent_chain_ok(
        &self,
        id: &str,
        parent_id: Option<&ProductCategoryId>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if parent_id.is_some_and(|parent| parent.as_ref() == id) {
            return Err(crate::error::messages::catalog::parent_id_is_some_and_parent_blocked());
        }
        let fact = self.db.product_categories().parent_chain(parent_id, executor).await?;
        interpret_parent_chain(id, &fact)
    }
}

// 把祖先链持久化事实适配为分类树业务错误。
//
// 根节点或合法多级链返回 `Ok(())`。命中自身或成环返回 `BusinessLogicError`；父节点缺失返回 `NotFound`；过深截断失败关闭。
//
// `fact` 为 Repository 返回的 ID/父 ID、缺失、成环与截断事实。
fn interpret_parent_chain(self_id: &str, fact: &CategoryParentChainFact) -> Result<()> {
    if fact.start_parent_id.is_none() {
        return Ok(());
    }
    if fact.hits_id(self_id) || fact.cycle_detected {
        return Err(crate::error::messages::catalog::parent_id_is_some_and_parent_blocked());
    }
    if fact.missing_parent_id.is_some() {
        return Err(crate::error::messages::catalog::fact_missing_parent_id_not_found());
    }
    if fact.truncated {
        return Err(crate::error::messages::catalog::product_blocked());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(
        start_parent_id: Option<&str>,
        missing_parent_id: Option<&str>,
        cycle_detected: bool,
        truncated: bool,
    ) -> CategoryParentChainFact {
        CategoryParentChainFact::from_projection(
            start_parent_id.map(ToString::to_string),
            missing_parent_id.map(ToString::to_string),
            cycle_detected,
            truncated,
        )
    }

    // 根节点与正常多级链通过；缺失、命中自身、成环和截断失败关闭。
    #[test]
    fn interpret_parent_chain_covers_root_valid_missing_and_cycles() {
        assert!(interpret_parent_chain("child", &CategoryParentChainFact::root()).is_ok());
        assert!(interpret_parent_chain("child", &fact(Some("parent"), None, false, false)).is_ok());

        let missing = interpret_parent_chain("child", &fact(Some("ghost"), Some("ghost"), false, false));
        assert!(matches!(missing, Err(Error::NotFound(_))));

        let direct = interpret_parent_chain("child", &fact(Some("child"), None, false, false));
        assert!(matches!(direct, Err(Error::BusinessLogicError(_))));

        let ancestor_hit = fact(Some("parent"), None, false, false)
            .with_link("parent".to_string(), Some("child".to_string()))
            .with_link("child".to_string(), None);
        assert!(matches!(interpret_parent_chain("child", &ancestor_hit), Err(Error::BusinessLogicError(_))));

        let indirect = interpret_parent_chain("child", &fact(Some("parent"), None, true, false));
        assert!(matches!(indirect, Err(Error::BusinessLogicError(_))));

        let truncated = interpret_parent_chain("child", &fact(Some("parent"), None, false, true));
        assert!(matches!(truncated, Err(Error::BusinessLogicError(_))));
    }
}

#[cfg(test)]
mod authorization_tests {
    use persistence_core::testing::SnapshotExecutor;
    use serde_json::json;

    use super::super::testing::{actor, denied, service};

    #[tokio::test]
    async fn writes_authorize_before_existing_records_versions_or_related_facts() {
        let service = service().await;
        let actor = actor();
        let mut executor = SnapshotExecutor::default();
        for version in [1, 999] {
            denied(
                service
                    .product_category_update_stage(
                        "missing",
                        serde_json::from_value(json!({"version":version})).unwrap(),
                        &actor,
                        &mut executor,
                    )
                    .await,
            );
            denied(
                service
                    .product_category_move_stage(
                        "missing",
                        serde_json::from_value(
                            json!({"version":version,"parent_category_id":"missing-parent"}),
                        )
                        .unwrap(),
                        &actor,
                        &mut executor,
                    )
                    .await,
            );
            denied(service.product_category_delete_stage("missing", &actor, &mut executor).await);
        }
    }
}

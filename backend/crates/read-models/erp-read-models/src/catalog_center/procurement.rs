//! 商品列表采购负责人筛选：规则解析，不落主档。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use erp_catalog::CatalogExt;
use erp_catalog::entity::catalog::ProductKind;
use erp_catalog::repository::catalog::procurement_facts::{
    ProcurementProductFact, ProcurementRevisionFact, ProcurementSkuFact,
};
use erp_catalog::repository::prelude::*;
use erp_core::ids::{ProductCategoryId, SkuId};
use erp_procurement::entity::facts::ProductKind as ProcurementProductKind;
use erp_procurement::entity::procurement_responsibility::{
    ProcurementResponsibilityContext, ProcurementResponsibilityRuleSet,
};
use erp_procurement::repository::ProcurementResponsibilityExt;
use erp_procurement::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

const AUTHORIZED_ID_LIMIT: usize = 10_000;

mod category_chain;

use category_chain::CategoryChainCache;

/// 在授权商品集合内按采购规则解析负责人。
#[async_trait]
pub trait ProductProcurementOwners: Send + Sync {
    /// 应用商品采购负责人筛选时，给出采购负责人落在请求集合内的商品 ID。
    ///
    /// # 参数
    /// * `authorized_ids` - 已授权商品；`None` 表示公司范围需先列举
    /// * `owner_user_ids` - 请求的采购负责人
    /// * `executor` - 与授权相同的执行器
    ///
    /// # 返回
    /// 返回命中的商品 ID。
    ///
    /// # 错误
    /// 授权集合超限时整体拒绝；缺规则的商品不命中。
    async fn matching_product_ids(
        &self,
        authorized_ids: Option<&[String]>,
        owner_user_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>>;
}

/// 生产实现：只读加载现行采购责任规则并批量 resolve。
pub struct MongoProductProcurementOwners {
    db: Database,
}

impl MongoProductProcurementOwners {
    /// 装配商品采购负责人筛选时，绑定采购规则与商品集合。
    ///
    /// # 返回
    /// 返回未执行 I/O 的解析器。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 将商品采购负责人筛选的规则解析器包装为可注入的共享端口。
    ///
    /// # 返回
    /// 返回商品列表可注入的采购负责人解析器。
    pub fn shared(db: Database) -> Arc<dyn ProductProcurementOwners> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl ProductProcurementOwners for MongoProductProcurementOwners {
    async fn matching_product_ids(
        &self,
        authorized_ids: Option<&[String]>,
        owner_user_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        let wanted: HashSet<&str> = owner_user_ids.iter().map(String::as_str).collect();
        let listed_ids;
        let product_ids = match authorized_ids {
            Some(ids) => ids,
            None => {
                listed_ids = self.db.products().list_ids(executor).await?;
                listed_ids.as_slice()
            },
        };
        ensure_authorized_count(product_ids.len())?;
        if product_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rules = self
            .db
            .procurement_responsibility_rules()
            .list_active_procurement_responsibility_rules(executor)
            .await?;
        let products = load_products(&self.db, product_ids, executor).await?;
        let skus = self.db.catalog().procurement_product_skus(product_ids, executor).await?;
        let rule_set = ProcurementResponsibilityRuleSet::new(&rules);
        let mut matcher = SkuProcurementOwners::from_products(&self.db, products, executor).await?;

        let mut matched = HashSet::new();
        for sku in &skus {
            if let Some(id) = matcher.matching_product_id(sku, &rule_set, &wanted).await {
                matched.insert(id.to_owned());
            }
        }
        Ok(matched.into_iter().collect())
    }
}

/// 内存桩：测试维护人与采购负责人分列。
#[derive(Default)]
pub struct MapProductProcurementOwners {
    /// 商品 ID 到采购负责人。
    pub owners: HashMap<String, String>,
}

#[async_trait]
impl ProductProcurementOwners for MapProductProcurementOwners {
    async fn matching_product_ids(
        &self,
        authorized_ids: Option<&[String]>,
        owner_user_ids: &[String],
        _executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        let wanted: HashSet<&str> = owner_user_ids.iter().map(String::as_str).collect();
        Ok(self
            .owners
            .iter()
            .filter(|(product_id, owner)| {
                wanted.contains(owner.as_str())
                    && authorized_ids.is_none_or(|ids| ids.iter().any(|id| id == *product_id))
            })
            .map(|(id, _)| id.clone())
            .collect())
    }
}

/// 商品与供给查询共用的采购负责人候选数量上限。
pub fn ensure_authorized_count(count: usize) -> Result<()> {
    if count > AUTHORIZED_ID_LIMIT {
        return Err(Error::purchase_owner_filter_limit());
    }
    Ok(())
}

/// 同一次授权查询内供商品和供给列表复用的 SKU 负责人匹配器。
pub struct SkuProcurementOwners<'a> {
    products: HashMap<String, ProcurementProductFact>,
    revisions: HashMap<String, ProcurementRevisionFact>,
    categories: CategoryChainCache<'a>,
    executor: &'a mut dyn Executor,
}

impl<'a> SkuProcurementOwners<'a> {
    /// 沿当前执行器批量预读商品、当前修订及分类。未缓存的分类按 SKU 读取。
    pub async fn load(
        db: &'a Database,
        product_ids: &[String],
        executor: &'a mut dyn Executor,
    ) -> Result<Self> {
        let products = load_products(db, product_ids, executor).await?;
        Self::from_products(db, products, executor).await
    }

    async fn from_products(
        db: &'a Database,
        products: HashMap<String, ProcurementProductFact>,
        executor: &'a mut dyn Executor,
    ) -> Result<Self> {
        let revisions = load_revisions(db, &products, executor).await?;
        let mut categories = CategoryChainCache::new(db);
        let _ = categories.prefetch(revisions.values().map(|row| row.category_id.as_str()), executor).await;
        Ok(Self { products, revisions, categories, executor })
    }

    /// 按当前 SKU 的分类链匹配负责人，关联缺失或单个分类链读取失败时跳过当前 SKU。
    pub async fn matching_product_id(
        &mut self,
        sku: &ProcurementSkuFact,
        rule_set: &ProcurementResponsibilityRuleSet<'_>,
        wanted: &HashSet<&str>,
    ) -> Option<&str> {
        let product = self.products.get(sku.product_id.as_str())?;
        let revision = self.revisions.get(product.current_revision_id.as_deref()?)?;
        let chain = self.categories.ids(&revision.category_id, self.executor).await.ok()?;
        matches_procurement_owner(product.product_kind, &sku.id, chain, rule_set, wanted)
            .then_some(product.id.as_str())
    }
}

// 读取商品采购负责人筛选时，批量读取商品类型和当前修订指针，不装载商品完整实体。
async fn load_products(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, ProcurementProductFact>> {
    let products = db.catalog().procurement_products(ids, executor).await?;
    Ok(products.into_iter().map(|product| (product.id.clone(), product)).collect())
}

// 读取商品采购负责人筛选时，仅读取稳定商品当前指针所引用修订的分类，不读取历史修订和全文。
async fn load_revisions(
    db: &Database,
    products: &HashMap<String, ProcurementProductFact>,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, ProcurementRevisionFact>> {
    let ids = products.values().filter_map(|product| product.current_revision_id.clone()).collect::<Vec<_>>();
    let revisions = db.catalog().procurement_revisions(&ids, executor).await?;
    Ok(revisions.into_iter().map(|revision| (revision.id.clone(), revision)).collect())
}

// 应用商品采购负责人筛选时，以现行规则判定单个 SKU 的负责人是否命中，分类顺序由读取链保持。
//
// 调用参数：
// * `kind` - 商品类型
// * `sku_id` - SKU 身份
// * `chain` - 从当前分类到根的链，含读取时缺失的末节点
// * `rule_set` - 本次请求读取的采购责任规则
// * `wanted` - 请求的负责人集合
//
// 返回负责人是否命中；无规则或上下文非法时返回 `false`。
//
// 失败边界：
// 无；不改变列表对非法关联的跳过策略。
fn matches_procurement_owner(
    kind: ProductKind,
    sku_id: &str,
    chain: Vec<ProductCategoryId>,
    rule_set: &ProcurementResponsibilityRuleSet<'_>,
    wanted: &HashSet<&str>,
) -> bool {
    let Ok(context) = ProcurementResponsibilityContext::new(SkuId::new(sku_id), chain, map_kind(kind)) else {
        return false;
    };
    rule_set
        .resolve(&context)
        .is_ok_and(|rule| rule.owner_user_ids.iter().any(|owner| wanted.contains(owner.as_str())))
}

// 生成商品采购负责人筛选视图时，穷尽映射商品类型，保留采购责任规则原来的类型选择器。
fn map_kind(kind: ProductKind) -> ProcurementProductKind {
    match kind {
        ProductKind::Physical => ProcurementProductKind::Physical,
        ProductKind::Virtual => ProcurementProductKind::Virtual,
        ProductKind::OfflineService => ProcurementProductKind::OfflineService,
        ProductKind::Voucher => ProcurementProductKind::Voucher,
    }
}

#[cfg(test)]
mod tests {
    use erp_core::ids::ProcurementResponsibilityRuleId;
    use erp_procurement::entity::procurement_responsibility::{
        EnableStatus, ProcurementResponsibilityRule, ProcurementResponsibilityRuleData,
        ProcurementResponsibilityRuleType,
    };

    use super::*;

    #[test]
    fn authorized_count_preserves_limit_and_validation_message() {
        for count in [0, 10_000] {
            assert!(ensure_authorized_count(count).is_ok());
        }
        for count in [10_001, usize::MAX] {
            assert!(matches!(
                ensure_authorized_count(count),
                Err(Error::ValidationError(message))
                    if message == "采购负责人筛选超过上限，请收窄组织或维护人条件"
            ));
        }
    }

    // 处理商品采购负责人筛选时，创建用于实际负责人匹配的现行规则。
    fn rule(
        id: &str,
        rule_type: ProcurementResponsibilityRuleType,
        sku: Option<&str>,
        category: Option<&str>,
        kind: Option<ProcurementProductKind>,
        owner: &str,
    ) -> ProcurementResponsibilityRule {
        ProcurementResponsibilityRule::new(
            ProcurementResponsibilityRuleId::new(id),
            ProcurementResponsibilityRuleData {
                rule_type,
                sku_id: sku.map(SkuId::new),
                category_id: category.map(ProductCategoryId::new),
                product_kind: kind,
                owner_user_ids: vec![owner.to_string()],
                strategy: Default::default(),
                status: EnableStatus::Active,
            },
            "admin",
        )
        .unwrap()
    }

    // 处理商品采购负责人筛选时，生成当前分类与祖先分类顺序。
    fn chain() -> Vec<ProductCategoryId> {
        ["leaf", "parent"].map(ProductCategoryId::new).to_vec()
    }

    #[test]
    // 应用商品采购负责人筛选时，商品类型均保持对应的采购类型规则，防止跨类型命中。
    fn procurement_owner_matching_preserves_product_kind_mapping() {
        for (kind, procurement_kind) in [
            (ProductKind::Physical, ProcurementProductKind::Physical),
            (ProductKind::Virtual, ProcurementProductKind::Virtual),
            (ProductKind::OfflineService, ProcurementProductKind::OfflineService),
            (ProductKind::Voucher, ProcurementProductKind::Voucher),
        ] {
            let rules = [rule(
                "kind",
                ProcurementResponsibilityRuleType::ProductKind,
                None,
                None,
                Some(procurement_kind),
                "owner",
            )];
            let rule_set = ProcurementResponsibilityRuleSet::new(&rules);
            assert!(matches_procurement_owner(kind, "sku", chain(), &rule_set, &HashSet::from(["owner"])));
            assert!(!matches_procurement_owner(kind, "sku", chain(), &rule_set, &HashSet::from(["other"])));
        }
    }

    #[test]
    // 应用商品采购负责人筛选时，继续按 SKU、当前分类、父分类、类型、默认负责人优先级匹配。
    fn procurement_owner_matching_preserves_rule_priority_and_nearest_category() {
        let rules = [
            rule(
                "default",
                ProcurementResponsibilityRuleType::DefaultDispatcher,
                None,
                None,
                None,
                "default-owner",
            ),
            rule(
                "kind",
                ProcurementResponsibilityRuleType::ProductKind,
                None,
                None,
                Some(ProcurementProductKind::Physical),
                "kind-owner",
            ),
            rule(
                "parent",
                ProcurementResponsibilityRuleType::Category,
                None,
                Some("parent"),
                None,
                "parent-owner",
            ),
            rule("leaf", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "leaf-owner"),
            rule("sku", ProcurementResponsibilityRuleType::Sku, Some("sku"), None, None, "sku-owner"),
        ];

        for (length, expected_owner) in [
            (5, "sku-owner"),
            (4, "leaf-owner"),
            (3, "parent-owner"),
            (2, "kind-owner"),
            (1, "default-owner"),
        ] {
            let rule_set = ProcurementResponsibilityRuleSet::new(&rules[..length]);
            assert!(matches_procurement_owner(
                ProductKind::Physical,
                "sku",
                chain(),
                &rule_set,
                &HashSet::from([expected_owner])
            ));
        }

        let rule_set = ProcurementResponsibilityRuleSet::new(&rules[..4]);
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            chain(),
            &rule_set,
            &HashSet::from(["parent-owner"])
        ));
    }

    #[test]
    // 应用商品采购负责人筛选时，缺失规则、同层歧义和非法上下文仍跳过，不扩大负责人匹配范围。
    fn procurement_owner_matching_skips_missing_ambiguous_or_invalid_rules() {
        let wanted = HashSet::from(["owner"]);
        let empty = ProcurementResponsibilityRuleSet::new(&[]);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", chain(), &empty, &wanted));

        let rules = [
            rule("first", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "owner"),
            rule("second", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "owner"),
        ];
        let ambiguous = ProcurementResponsibilityRuleSet::new(&rules);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", chain(), &ambiguous, &wanted));

        let single = ProcurementResponsibilityRuleSet::new(&rules[..1]);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", Vec::new(), &single, &wanted));
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            ["leaf", "leaf"].map(ProductCategoryId::new).to_vec(),
            &single,
            &wanted
        ));
    }
    #[test]
    fn owner_filter_matches_all_pool_members_and_ignores_inquiry_pool() {
        let mut sku = rule("sku", ProcurementResponsibilityRuleType::Sku, Some("sku"), None, None, "buyer-a");
        sku.owner_user_ids.push("buyer-b".into());
        let inquiry =
            rule("inquiry", ProcurementResponsibilityRuleType::Inquiry, None, None, None, "inquiry-buyer");
        let rules = [sku, inquiry];
        let set = ProcurementResponsibilityRuleSet::new(&rules);

        for owner in ["buyer-a", "buyer-b"] {
            assert!(matches_procurement_owner(
                ProductKind::Physical,
                "sku",
                chain(),
                &set,
                &HashSet::from([owner])
            ));
        }
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            chain(),
            &set,
            &HashSet::from(["inquiry-buyer"])
        ));
    }
}

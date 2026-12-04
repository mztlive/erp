//! 商品列表采购负责人筛选：规则解析，不落主档。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use erp_catalog::CatalogExt;
use erp_catalog::repository::catalog::sku_categories::SkuCategoryReader;
use erp_catalog::repository::prelude::*;
use erp_procurement::entity::procurement_responsibility::{
    ProcurementResponsibilityRuleSet, ensure_authorized_count, matches_procurement_owner,
};
use erp_procurement::repository::ProcurementResponsibilityExt;
use erp_procurement::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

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
        let skus = self.db.catalog().procurement_product_skus(product_ids, executor).await?;
        let rule_set = ProcurementResponsibilityRuleSet::new(&rules);
        let mut matcher = SkuCategoryReader::load(&self.db, product_ids, executor).await?;

        let mut matched = HashSet::new();
        for sku in &skus {
            if let Some((kind, chain)) = matcher.category(sku).await
                && matches_procurement_owner(kind, &sku.id, chain, &rule_set, &wanted)
            {
                matched.insert(sku.product_id.clone());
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

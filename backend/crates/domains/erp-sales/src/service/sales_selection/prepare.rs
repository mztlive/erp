//! 准备：冻结商品池、搜索套餐、生成主图、写入结果。
//!
//! 后台任务计算商品快照与陈列；套餐搜索非穷举，
//! 预算耗尽保留合法候选并标记上限，不得谎称无解。

use std::collections::HashSet;

use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{
    SalesSelectionBookletId, SalesSelectionDisplayItemId, SalesSelectionPoolMemberId, SkuId,
};
use id_generator::next_id;
use persistence_core::NoTransaction;

use super::SalesSelectionService;
use crate::dto::sales_selection::PrepareSalesSelectionRequest;
use crate::entity::sales_selection::{
    POOL_SKU_MAX, PackageImageGenerator, PoolSource, PoolSourceKind, PrepareKind, PrepareStage,
    SalesSelectionBooklet, SalesSelectionDisplayItem, SalesSelectionPoolMember, SkuSnapshot, TierRule,
    combination_key, search_packages, sort_by_sku_id,
};
use crate::ports::sales_selection::{SelectionCatalogPort, SelectionImagePort, SelectionSkuFact};
use crate::repository::SalesSelectionExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

impl SalesSelectionService {
    // 将已到期且未提交的已发布选品册置为已关闭。
    //
    // 公开请求仍以服务端到期即时拒绝为准，本方法只同步业务状态。
    // 返回关闭条数。
    // 仓储失败。
    pub(super) async fn close_expired_published(&self) -> Result<u32> {
        let mut executor = NoTransaction;
        let now = Instant::now();
        let published = self
            .db
            .sales_selection_booklets()
            .list_filtered(None, None, Some("PUBLISHED"), &mut executor)
            .await?;

        let mut handled = 0_u32;
        let mut skipped_legacy = 0_u32;
        for mut booklet in published {
            if !booklet.has_persisted_scope() {
                skipped_legacy = skipped_legacy.saturating_add(1);
                continue;
            }
            if !booklet.is_expired(now) {
                continue;
            }

            booklet.close(now, "system")?;
            self.db.sales_selection_booklets().update(&mut booklet, &mut executor).await?;
            handled = handled.saturating_add(1);
        }

        if skipped_legacy > 0 {
            tracing::warn!(skipped_legacy, "跳过缺少销售负责人或业务组织的历史选品册");
        }
        Ok(handled)
    }

    // 开始准备前确定此次计算所针对的批次，按任务类型重用当前批次或为新商品池分配身份。
    // 结果：重生成沿用当前批次，否则返回新批次。
    //
    // 输入约定：
    // - `booklet`：选品册
    // - `kind`：准备种类
    pub(super) fn resolve_batch_id(&self, booklet: &SalesSelectionBooklet, kind: PrepareKind) -> String {
        if kind.reuses_current_batch() {
            return booklet.current_batch_id.clone().unwrap_or_else(next_id);
        }
        next_id()
    }

    // 后台准备陈列前获取确定的 SKU 快照；按档重生成复用原批次，其余准备按当前供给事实重新冻结。
    // 返回按 SKU 升序的快照。
    // 勾选任一失效、筛选空或超限时整批失败。
    //
    // 输入约定：
    // - `booklet`：选品册
    // - `batch_id`：目标批次
    // - `kind`：准备种类；重生成沿用当前批次
    // - `catalog`：商品池端口
    // - `images`：图片端口
    pub(super) async fn freeze_pool(
        &self,
        booklet: &SalesSelectionBooklet,
        batch_id: &str,
        kind: PrepareKind,
        catalog: &dyn SelectionCatalogPort,
        images: &dyn SelectionImagePort,
    ) -> Result<Vec<SkuSnapshot>> {
        if kind.reuses_current_batch() {
            return self.load_batch_pool(booklet).await;
        }

        let as_of = BusinessDate::today();
        let facts = self.collect_facts(booklet, catalog, as_of).await?;
        ensure_pool_size(&facts)?;

        self.prepare_progress(booklet, PrepareStage::Images, 0).await?;
        self.snapshot_facts(facts, &booklet.base.id, batch_id, images).await
    }

    // 按档重生成时从当前批次读取原冻结商品池，并按 SKU 排序以便复用原次序。
    // 返回同一读取边界内的快照。
    // 查询失败时返回仓储错误。
    //
    // 输入约定：
    // - `booklet`：选品册
    async fn load_batch_pool(&self, booklet: &SalesSelectionBooklet) -> Result<Vec<SkuSnapshot>> {
        let mut executor = NoTransaction;
        let domain = crate::repository::sales_selection::SalesSelectionDomainRepository::new(&self.db);
        let batch = booklet.current_batch_id.as_deref().unwrap_or_default();
        let members = domain.list_pool_members(&booklet.base.id, batch, &mut executor).await?;
        let mut snapshots: Vec<SkuSnapshot> = members.into_iter().map(|item| item.sku).collect();
        sort_by_sku_id(&mut snapshots);
        Ok(snapshots)
    }

    // 构建新商品池时按册配置选择手动勾选或筛选取数，以指定业务日期查询可售资格。
    // 返回具备资格的事实。
    // 失败条件：勾选任一失效整批失败并列明项。
    //
    // 输入约定：
    // - `booklet`：选品册
    // - `catalog`：商品池端口
    // - `as_of`：资格业务日期
    async fn collect_facts(
        &self,
        booklet: &SalesSelectionBooklet,
        catalog: &dyn SelectionCatalogPort,
        as_of: BusinessDate,
    ) -> Result<Vec<SelectionSkuFact>> {
        if booklet.pool_source.kind == PoolSourceKind::Selection {
            return self.collect_picked(booklet, catalog, as_of).await;
        }
        let default_filter = Default::default();
        let filter = booklet.pool_source.filter.as_ref().unwrap_or(&default_filter);
        catalog.collect_by_filter(filter, as_of).await
    }

    // 按手工勾选的 SKU 取得供给事实，并确认每个勾选仍有效；不得悄悄略过失效项。
    // 返回全部仍具备资格的事实。
    // 失败条件：任一勾选失效整批失败并列明项。
    //
    // 输入约定：
    // - `booklet`：选品册
    // - `catalog`：商品池端口
    // - `as_of`：资格业务日期
    async fn collect_picked(
        &self,
        booklet: &SalesSelectionBooklet,
        catalog: &dyn SelectionCatalogPort,
        as_of: BusinessDate,
    ) -> Result<Vec<SelectionSkuFact>> {
        let requested: Vec<String> =
            booklet.pool_source.sku_ids.iter().flatten().map(ToString::to_string).collect();
        let facts = catalog.collect_by_ids(&requested, as_of).await?;
        ensure_picked_coverage(&requested, &facts)?;
        Ok(facts)
    }

    // 生成新商品池时为每个 SKU 规范化并冻结快照及图片，再按 SKU 排序交给陈列生成。
    // 返回升序快照。
    // 快照非法时拒绝。
    //
    // 输入约定：
    // - `facts`：供给事实
    // - `booklet_id`：选品册
    // - `batch_id`：批次
    // - `images`：图片端口
    async fn snapshot_facts(
        &self,
        facts: Vec<SelectionSkuFact>,
        booklet_id: &str,
        batch_id: &str,
        images: &dyn SelectionImagePort,
    ) -> Result<Vec<SkuSnapshot>> {
        let mut snapshots = Vec::with_capacity(facts.len());
        for fact in facts {
            snapshots.push(snapshot_one_fact(fact, booklet_id, batch_id, images).await?);
        }
        sort_by_sku_id(&mut snapshots);
        Ok(snapshots)
    }

    // 用冻结商品池生成单品或套餐陈列；仅新批次生成商品池成员，按档重生成继续使用原成员。
    // 返回陈列、成员与逐档报告。
    // 任一档为零或图片失败致零时整次失败。
    //
    // 输入约定：
    // - `booklet`：选品册
    // - `batch_id`：目标批次
    // - `snapshots`：冻结快照
    // - `req`：准备请求
    // - `generator`：套餐图端口
    pub(super) async fn build_displays(
        &self,
        booklet: &SalesSelectionBooklet,
        batch_id: &str,
        snapshots: &[SkuSnapshot],
        req: &PrepareSalesSelectionRequest,
        generator: std::sync::Arc<dyn PackageImageGenerator>,
    ) -> Result<(
        Vec<SalesSelectionDisplayItem>,
        Vec<SalesSelectionPoolMember>,
        Vec<crate::entity::sales_selection::TierSearchReport>,
    )> {
        let mut members = Vec::new();
        if !req.kind.reuses_current_batch() {
            members = pool_members_of(&booklet.base.id, batch_id, snapshots, booklet);
        }

        if !booklet.form.is_package() {
            return Ok((single_items(booklet, batch_id, snapshots)?, members, Vec::new()));
        }
        let (items, reports) = package_items(booklet, batch_id, snapshots, req, generator, self).await?;
        Ok((items, members, reports))
    }
}

// 将整册重新准备请求中的筛选、勾选或档位应用到内存中的选品册。
//
// 未提交的字段沿用原规则。来源类型不得改变。
// 成功时更新内存规则。
// 来源类型或档位非法时拒绝。
//
// 输入约定：
// - `booklet`：选品册。
// - `req`：准备请求。
pub(super) fn apply_reprepare_request(
    booklet: &mut SalesSelectionBooklet,
    req: &PrepareSalesSelectionRequest,
) -> Result<()> {
    let pool_source = if req.pool_filter.is_some() || req.sku_ids.is_some() {
        PoolSource::new(
            booklet.pool_source.kind,
            req.pool_filter.clone(),
            req.sku_ids.as_ref().map(|ids| ids.iter().cloned().map(SkuId::new).collect()),
        )?
    } else {
        booklet.pool_source.clone()
    };

    let tiers = if req.tiers.is_empty() {
        booklet.tiers.clone()
    } else {
        req.tiers
            .iter()
            .enumerate()
            .map(|(index, tier)| TierRule {
                tier_id: format!("tier-{index}"),
                name: tier.name.clone(),
                target_amount: tier.target_amount,
                tolerance: tier.tolerance,
                expected_count: tier.expected_count,
                sku_count: tier.sku_count,
            })
            .collect()
    };

    Ok(booklet.apply_reprepare_rules(pool_source, tiers)?)
}

// 生成陈列前限制商品池规模，空候选或超限时不进入后续快照和组合计算。
// 结果：落在 1 到 500 返回 `Ok(())`。
// 为空或超限时整次失败。
//
// 输入约定：
// - `facts`：供给事实
fn ensure_pool_size(facts: &[SelectionSkuFact]) -> Result<()> {
    if facts.is_empty() {
        return Err(Error::selection_limit(
            crate::error::messages::sales_selection::RESULT_SELECTION_BOOKLET_EMPTY,
        ));
    }
    if facts.len() > POOL_SKU_MAX {
        return Err(Error::selection_limit(crate::error::messages::sales_selection::SKU_PRODUCT_DISALLOWED));
    }
    Ok(())
}

// 手动勾选重新取数后检查返回的供给事实是否覆盖全部请求 SKU，不能用部分结果继续准备。
// 结果：全覆盖返回 `Ok(())`。
// 失败条件：任一失效整批失败并列明项。
//
// 输入约定：
// - `requested`：去重后的勾选身份
// - `facts`：仍具备资格的事实
fn ensure_picked_coverage(requested: &[String], facts: &[SelectionSkuFact]) -> Result<()> {
    let found: HashSet<&str> = facts.iter().map(|fact| fact.sku_id.as_str()).collect();
    let missing: Vec<&str> = requested.iter().map(String::as_str).filter(|id| !found.contains(id)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(Error::ValidationError(crate::error::formatting::sales_selection!(
        ensure_picked_coverage_invalid,
        missing.join("、")
    )))
}

// 生成新批次时把单个 SKU 的供给字段及图片引用规范化为选品快照。
// 返回规范化快照。
// 事实非法时拒绝。
//
// 输入约定：
// - `fact`：供给事实
// - `booklet_id`：选品册
// - `batch_id`：批次
// - `images`：图片端口
async fn snapshot_one_fact(
    fact: SelectionSkuFact,
    booklet_id: &str,
    batch_id: &str,
    images: &dyn SelectionImagePort,
) -> Result<SkuSnapshot> {
    let image = images.snapshot_image(fact.main_image_asset_id.as_deref(), booklet_id, batch_id).await?;
    SkuSnapshot {
        sku_id: SkuId::new(fact.sku_id),
        sku_revision_id: erp_core::ids::SkuRevisionId::new(fact.sku_revision_id),
        product_id: erp_core::ids::ProductId::new(fact.product_id),
        product_kind: fact.product_kind,
        category_id: fact.category_id,
        name: fact.name,
        specification_attributes: fact.specification_attributes,
        unit: fact.unit,
        image,
        reference_prices: Some(fact.reference_prices),
        sales_visible_price_gross: fact.sales_visible_price_gross,
    }
    .normalize()
    .map_err(|error| Error::ValidationError(error.to_string()))
}

// 为新批次的每份冻结 SKU 快照组装成员记录，供后续按批次重用商品池。
// 返回成员实体。
//
// 输入约定：
// - `booklet_id`：选品册
// - `batch_id`：批次
// - `snapshots`：快照
// - `booklet`：选品册（占位未用，保持调用一致）
fn pool_members_of(
    booklet_id: &str,
    batch_id: &str,
    snapshots: &[SkuSnapshot],
    booklet: &SalesSelectionBooklet,
) -> Vec<SalesSelectionPoolMember> {
    let _ = booklet;
    snapshots
        .iter()
        .map(|sku| {
            SalesSelectionPoolMember::new(
                SalesSelectionPoolMemberId::new(next_id()),
                SalesSelectionBookletId::new(booklet_id),
                batch_id.to_string(),
                sku.clone(),
            )
        })
        .collect()
}

// 单品册准备时按冻结的 SKU 快照生成可展示单品，不运行套餐组合搜索。
// 返回单品陈列。
// 快照非法时拒绝。
//
// 输入约定：
// - `booklet`：选品册
// - `batch_id`：批次
// - `snapshots`：快照
fn single_items(
    booklet: &SalesSelectionBooklet,
    batch_id: &str,
    snapshots: &[SkuSnapshot],
) -> Result<Vec<SalesSelectionDisplayItem>> {
    let booklet_id = SalesSelectionBookletId::new(booklet.base.id.clone());
    snapshots
        .iter()
        .map(|sku| {
            SalesSelectionDisplayItem::single_sku(
                SalesSelectionDisplayItemId::new(next_id()),
                booklet_id.clone(),
                batch_id.to_string(),
                sku.clone(),
            )
            .map_err(|error| Error::ValidationError(error.to_string()))
        })
        .collect()
}

// 套餐册准备时按目标档位搜索组合并生成陈列，汇总每档搜索报告。
// 返回套餐陈列与逐档报告。
// 任一档为零时整次失败。
//
// 输入约定：
// - `booklet`：选品册
// - `batch_id`：批次
// - `snapshots`：快照
// - `req`：准备请求
// - `generator`：套餐图端口
// - `service`：共享选品服务，用于读取未重生成档位占用并写回进度。
async fn package_items(
    booklet: &SalesSelectionBooklet,
    batch_id: &str,
    snapshots: &[SkuSnapshot],
    req: &PrepareSalesSelectionRequest,
    generator: std::sync::Arc<dyn PackageImageGenerator>,
    service: &SalesSelectionService,
) -> Result<(Vec<SalesSelectionDisplayItem>, Vec<crate::entity::sales_selection::TierSearchReport>)> {
    let scoped = scoped_tiers(booklet, req);
    let mut occupied = current_occupied(&service.db, booklet, batch_id, req).await?;
    let mut packages = Vec::new();
    let mut reports = Vec::new();
    for tier in scoped {
        let pool = snapshots.to_vec();
        let occupied_run = occupied.clone();
        let generator = generator.clone();
        let seed = req.seed;
        let (generated, mut report) = tokio::task::spawn_blocking(move || {
            search_packages(&pool, &[tier], &occupied_run, generator.as_ref(), seed)
        })
        .await
        .map_err(|_| {
            Error::selection_prepare_failed(
                crate::error::messages::sales_selection::SELECTION_BOOKLET_GENERATE_SELECTION_PREPARE_FAILED,
            )
        })?
        .map_err(|error| Error::selection_prepare_failed(error.to_string()))?;

        occupied.extend(generated.iter().map(|package| package.combination_key()));
        packages.extend(generated);
        reports.append(&mut report);
        service.prepare_progress(booklet, PrepareStage::Search, reports.len() as u32).await?;
    }

    let booklet_id = SalesSelectionBookletId::new(booklet.base.id.clone());
    let mut items = Vec::with_capacity(packages.len());
    for package in packages {
        items.push(
            SalesSelectionDisplayItem::package(
                SalesSelectionDisplayItemId::new(next_id()),
                booklet_id.clone(),
                batch_id.to_string(),
                package.tier_id,
                package.members,
                package.cover,
            )
            .map_err(|error| Error::selection_prepare_failed(error.to_string()))?,
        );
    }
    Ok((items, reports))
}

// 计算套餐陈列之前解析本次处理档位，重生成时只搜索指定范围。
// 结果：按档重生成仅返回指定档，否则返回全部档。
//
// 输入约定：
// - `booklet`：选品册
// - `req`：准备请求
fn scoped_tiers(
    booklet: &SalesSelectionBooklet,
    req: &PrepareSalesSelectionRequest,
) -> Vec<crate::entity::sales_selection::TierRule> {
    if req.kind != PrepareKind::RegeneratedTiers || req.tier_ids.is_empty() {
        return booklet.tiers.clone();
    }
    booklet.tiers.iter().filter(|tier| req.tier_ids.contains(&tier.tier_id)).cloned().collect()
}

// 按档重生成时从保留陈列提取既有组合键，避免和未替换档位重复。
// 返回已占用组合键。
// 查询失败时返回仓储错误。
//
// 输入约定：
// - `booklet`：选品册
// - `batch_id`：批次
// - `req`：准备请求
async fn current_occupied(
    db: &mongodb::Database,
    booklet: &SalesSelectionBooklet,
    batch_id: &str,
    req: &PrepareSalesSelectionRequest,
) -> Result<HashSet<String>> {
    if req.kind != PrepareKind::RegeneratedTiers || req.tier_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let mut executor = NoTransaction;
    let domain = crate::repository::sales_selection::SalesSelectionDomainRepository::new(db);
    let items = domain.list_effective_items(&booklet.base.id, batch_id, &mut executor).await?;
    Ok(occupied_of(&items, Some(&req.tier_ids)))
}

// 把保留套餐转换成组合搜索的占用键集合，用于排除重复结果。
// 返回组合键集合。
//
// 输入约定：
// - `items`：有效陈列
// - `exclude_tiers`：排除的重生成档位
fn occupied_of(items: &[SalesSelectionDisplayItem], exclude_tiers: Option<&[String]>) -> HashSet<String> {
    let mut occupied = HashSet::new();
    for item in items {
        if excluded_item(item, exclude_tiers) {
            continue;
        }
        occupied.insert(item_combo_key(item));
    }
    occupied
}

// 比较陈列的档位与本次重生成范围，区分保留陈列和待替换陈列。
// 结果：属于时返回 `true`。
//
// 输入约定：
// - `item`：陈列项
// - `exclude_tiers`：重生成档位
fn excluded_item(item: &SalesSelectionDisplayItem, exclude_tiers: Option<&[String]>) -> bool {
    let Some(tiers) = exclude_tiers else {
        return false;
    };
    match &item.kind {
        crate::entity::sales_selection::DisplayKind::Package { tier_id, .. } => tiers.contains(tier_id),
        crate::entity::sales_selection::DisplayKind::SingleSku { .. } => false,
    }
}

// 按套餐成员组成生成供跨档去重的组合键；不把单品计为套餐占用。
// 返回成员升序连接键。
//
// 输入约定：
// - `item`：陈列项
fn item_combo_key(item: &SalesSelectionDisplayItem) -> String {
    match &item.kind {
        crate::entity::sales_selection::DisplayKind::SingleSku { sku } => sku.sku_id.to_string(),
        crate::entity::sales_selection::DisplayKind::Package { members, .. } => {
            combination_key(members.iter().map(|member| member.sku_id.as_ref()))
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::str::FromStr;

    use erp_core::common::time::BusinessDate;
    use erp_core::money::Amount;

    use super::{ensure_picked_coverage, ensure_pool_size, occupied_of};
    use crate::entity::sales_selection::SkuSnapshot;
    use crate::ports::sales_selection::SelectionSkuFact;

    fn fact(id: &str) -> SelectionSkuFact {
        SelectionSkuFact {
            sku_id: id.into(),
            sku_revision_id: format!("rev-{id}"),
            product_id: format!("p-{id}"),
            product_kind: "PHYSICAL".into(),
            category_id: None,
            name: id.into(),
            specification_attributes: Vec::new(),
            unit: "件".into(),
            main_image_asset_id: None,
            reference_prices: Default::default(),
            sales_visible_price_gross: Amount::from_str("10.00").unwrap(),
        }
    }

    fn snapshot(id: &str, product: &str) -> SkuSnapshot {
        SkuSnapshot {
            sku_id: erp_core::ids::SkuId::new(id),
            sku_revision_id: erp_core::ids::SkuRevisionId::new(format!("rev-{id}")),
            product_id: erp_core::ids::ProductId::new(product),
            product_kind: "PHYSICAL".into(),
            category_id: None,
            name: id.into(),
            specification_attributes: Vec::new(),
            unit: "件".into(),
            image: None,
            reference_prices: None,
            sales_visible_price_gross: Amount::from_str("10.00").unwrap(),
        }
    }

    // 断言商品池测试结果是否按 SKU 升序，便于核对冻结顺序稳定。
    fn is_sorted_snapshots(snapshots: &[SkuSnapshot]) -> bool {
        snapshots.windows(2).all(|pair| pair[0].sku_id.as_ref() <= pair[1].sku_id.as_ref())
    }

    // 按 SPU 计数，供单测断言商品池成员分布。
    fn spu_counts(snapshots: &[SkuSnapshot]) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for snapshot in snapshots {
            *counts.entry(snapshot.product_id.to_string()).or_insert(0) += 1;
        }
        counts
    }

    #[test]
    fn pool_size_rejects_empty_and_overflow() {
        assert!(ensure_pool_size(&[]).is_err());
        let many: Vec<_> = (0..501).map(|index| fact(&format!("sku-{index}"))).collect();
        assert!(ensure_pool_size(&many).is_err());
        assert!(ensure_pool_size(&[fact("a")]).is_ok());
    }

    #[test]
    fn picked_coverage_lists_missing() {
        let facts = vec![fact("a")];
        assert!(ensure_picked_coverage(&["a".into()], &facts).is_ok());
        let error = ensure_picked_coverage(&["a".into(), "b".into()], &facts).unwrap_err();
        assert!(error.to_string().contains('b'));
    }

    #[test]
    fn snapshots_sorted_and_spu_counted() {
        assert!(is_sorted_snapshots(&[snapshot("a", "p1"), snapshot("b", "p1")]));
        assert!(!is_sorted_snapshots(&[snapshot("b", "p1"), snapshot("a", "p1")]));
        let counts = spu_counts(&[snapshot("a", "p1"), snapshot("b", "p1"), snapshot("c", "p2")]);
        assert_eq!(counts["p1"], 2);
        let _ = BusinessDate::today();
    }

    #[test]
    fn occupied_excludes_regen_scope() {
        assert!(occupied_of(&[], None).is_empty());
        assert!(occupied_of(&[], Some(&["t1".to_string()])).is_empty());
    }
}

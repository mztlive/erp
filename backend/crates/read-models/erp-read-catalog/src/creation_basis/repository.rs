//! 采购创建依据批量事实加载（PROC-R08）。
//!
//! 一次批量返回任务涉及 SKU 的 ACTIVE 供给、供给当前商业条款修订、实时可供
//! 投影、供应商角色、当前商务资料修订与当前法定名称。合格性筛选（条款有效期、
//! AVAILABLE、零库存、每供应商稳定选一条）、任务归属、RBAC 与事务内重算由
//! Service 基于本事实解释执行；本模块只做持久化读取，查询次数与任务数、销售
//! 行数及供给数无关，不得出现逐行 N+1。

use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{SkuId, SupplierAccountId, SupplierOfferingId};
use erp_procurement::entity::purchase_order::{CreationBasisFacts, OfferingDeliveryFact};
use erp_supplier::SupplierExt;
use erp_supplier::repository::prelude::*;
use erp_supply::entity::supplier_offering::{OfferingStatus, SupplierOffering, resolve_offering_delivery};
use erp_supply::repository::SupplierOfferingExt;
use erp_supply::repository::prelude::*;
use mongodb::Database;
use mongodb::bson::doc;
use persistence_core::{Executor, Result};

use crate::offering_facts::{
    availability_fact, offering_delivery_fact, offering_fact, offering_revision_fact,
    supplier_commercial_fact, supplier_role_fact,
};

/// 读取采购创建依据时，批量加载采购创建依据计算所需的最小持久化事实。
///
/// # 参数
/// * `sku_ids` - 任务责任范围内仍有剩余量的销售目标行 SKU 集合
/// * `executor` - 数据访问执行器，由 Service 决定事务边界；事务内重验必须复用调用方 executor
///
/// # 返回
/// 返回 ACTIVE 供给、当前修订、可供投影、供应商结算事实与法定名称；SKU 集合
/// 为空时返回空事实集合。
///
/// # 错误
/// MongoDB 查询或反序列化失败时返回错误；供给修订、可供投影或供应商关联缺失
/// 时以缺键形式表达，由 Service 按合格性语义解释。
///
/// # 约束
/// 查询次数与输入规模无关：供给、修订、可供投影、供应商、商务资料修订与法定
/// 名称各一次批量读取，不得出现逐行 N+1。供给只读取 ACTIVE 且未删除行，并按
/// SKU、供应商与供给 ID 稳定排序，保证每供应商稳定选一条的语义与逐 SKU 查询
/// 完全一致。
pub async fn load_creation_basis_facts(
    db: &Database,
    sku_ids: &[SkuId],
    executor: &mut dyn Executor,
) -> Result<CreationBasisFacts> {
    let sku_ids = unique_sku_ids(sku_ids);
    if sku_ids.is_empty() {
        return Ok(CreationBasisFacts::default());
    }

    let offerings = db
        .supplier_offerings()
        .find_many_sorted(
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "sku_id": { "$in": sku_ids.iter().map(ToString::to_string).collect::<Vec<_>>() },
                "status": OfferingStatus::Active.as_str(),
            },
            doc! { "sku_id": 1, "supplier_id": 1, "id": 1 },
            executor,
        )
        .await?;
    let revision_ids = offerings
        .iter()
        .filter_map(|offering| offering.stable.current_revision_id.clone())
        .collect::<Vec<_>>();
    let revisions = db.supplier_offering_revisions().list_by_ids(&revision_ids, executor).await?;
    let offering_ids = offerings
        .iter()
        .map(|offering| SupplierOfferingId::new(offering.base.id.clone()))
        .collect::<Vec<_>>();
    let availabilities =
        db.supplier_offering_availabilities().find_by_offering_ids(&offering_ids, executor).await?;

    let supplier_ids = unique_supplier_ids(&offerings);
    let suppliers = db.supplier_accounts().find_accounts_by_ids(&supplier_ids, executor).await?;
    let profile_revision_ids = suppliers
        .iter()
        .filter_map(|supplier| supplier.current_commercial_profile_revision_id.clone())
        .map(|id| id.to_string())
        .collect::<Vec<_>>();
    let commercial_profiles =
        db.supplier().list_commercial_profiles_by_ids(&profile_revision_ids, executor).await?;
    let supplier_names =
        crate::supplier_names::current_legal_names_by_account_ids(db, &supplier_ids, executor).await?;

    let deliveries = delivery_facts(db, &offerings, &supplier_ids, executor).await?;

    Ok(CreationBasisFacts {
        source_inquiry_id: None,
        deliveries,
        revisions: revisions
            .into_iter()
            .map(|revision| (revision.base.id.clone(), offering_revision_fact(revision)))
            .collect(),
        availabilities: availabilities
            .into_iter()
            .map(|availability| {
                (availability.supplier_offering_id.to_string(), availability_fact(availability))
            })
            .collect(),
        suppliers: suppliers
            .into_iter()
            .map(|supplier| (supplier.base.id.clone(), supplier_role_fact(supplier)))
            .collect(),
        commercial_profiles: commercial_profiles
            .into_iter()
            .map(|revision| (revision.base.id.clone(), supplier_commercial_fact(revision)))
            .collect(),
        supplier_names,
        offerings: offerings.into_iter().map(offering_fact).collect(),
    })
}

// 处理采购创建依据时，解析供给当前生效的配送政策，供应商模板一次批量读取。
//
// 调用参数：
// * `offerings` - 本批 ACTIVE 供给
// * `supplier_ids` - 本批供给涉及的供应商
//
// 以供给主键索引的配送事实。
async fn delivery_facts(
    db: &Database,
    offerings: &[SupplierOffering],
    supplier_ids: &[SupplierAccountId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, OfferingDeliveryFact>> {
    let templates = db.supplier_delivery_templates().list_by_suppliers(supplier_ids, executor).await?;
    Ok(offerings
        .iter()
        .map(|offering| {
            (
                offering.base.id.clone(),
                offering_delivery_fact(resolve_offering_delivery(offering, &templates)),
            )
        })
        .collect())
}

// 定位采购创建依据关联时，去重 SKU 集合且保持首次出现顺序。
//
// 调用参数：
// * `sku_ids` - 原始 SKU 集合，允许重复
//
// 返回无重复且顺序稳定的 SKU 集合。
//
// 调用约束：
// 去重只用于缩小 `$in` 范围，不改变任何业务语义。
fn unique_sku_ids(sku_ids: &[SkuId]) -> Vec<SkuId> {
    application_core::dedup_ordered(sku_ids.iter().cloned())
}

// 定位采购创建依据关联时，提取供给涉及的供应商集合且保持首次出现顺序。
//
// 调用参数：
// * `offerings` - 已按供应商稳定排序的供给
//
// 返回无重复的供应商主键集合。
//
// 调用约束：
// 供应商集合只用于批量读取结算事实，不承担任何业务过滤。
fn unique_supplier_ids(
    offerings: &[erp_supply::entity::supplier_offering::SupplierOffering],
) -> Vec<SupplierAccountId> {
    application_core::dedup_ordered(offerings.iter().map(|offering| offering.supplier_id.clone()))
}

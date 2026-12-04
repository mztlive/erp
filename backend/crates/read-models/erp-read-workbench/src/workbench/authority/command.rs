//! 其余领域的工作项授权对象事实。

use std::collections::{HashMap, HashSet};

use erp_import::LegacyImportExt;
use erp_supply::repository::prelude::*;
use erp_supply::repository::{SupplierFulfillmentExt, SupplierOfferingExt};
use erp_workflow::entity::work_item::WorkItemSubjectVersions;
use persistence_core::Executor;

use super::{ObjectFact, ObjectFactMap, ObjectKind};
use crate::Result;

pub(in crate::workbench) const SYSTEM_OBJECT_OWNER: &str = "__system__";

/// 定位工作项授权事实关联时，从事实键集合中收集指定对象种类的 ID。
///
/// # 参数
/// * `keys` - 对象种类与 ID。
/// * `kind` - 要收集的对象种类。
///
/// # 返回
/// 返回该种类的全部 ID。
pub fn object_ids(keys: &HashSet<(ObjectKind, String)>, kind: ObjectKind) -> Vec<String> {
    keys.iter().filter(|(candidate, _)| *candidate == kind).map(|(_, id)| id.clone()).collect()
}

impl super::WorkItemFactsReader {
    // 为工作项授权事实取数时，读取仍有效的旧数据导入批次事实；创建人固定为系统对象。
    //
    // 调用参数：
    // * `keys` - 本批对象键；没有导入批次键时不读取。
    // * `facts` - 输出事实表。
    //
    // 成功时写入读到的批次，标题使用批次号。
    pub(in crate::workbench) async fn load_legacy_import_batch_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut ObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = object_ids(keys, ObjectKind::LegacyImportBatch);
        if ids.is_empty() {
            return Ok(());
        }
        for batch in self.db.legacy_import_batches().list_active_by_ids(&ids, executor).await? {
            facts.insert(
                (ObjectKind::LegacyImportBatch, batch.base.id.clone()),
                ObjectFact::new(
                    batch.base.id.clone(),
                    format!("旧数据导入批次 {}", batch.batch_no),
                    SYSTEM_OBJECT_OWNER,
                ),
            );
        }
        Ok(())
    }

    // 为工作项授权事实取数时，读取供应商履约订单事实，并冻结乐观锁版本。
    //
    // 调用参数：
    // * `keys` - 本批对象键；没有履约订单键时不读取。
    // * `facts` - 输出事实表。
    //
    // 成功时写入订单号标题、系统创建人，以及当前 `base.version` 约束。
    //
    // 仓储读取失败，或版本约束无法构造时返回错误。
    pub(in crate::workbench) async fn load_supplier_fulfillment_order_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut ObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = object_ids(keys, ObjectKind::SupplierFulfillmentOrder);
        if ids.is_empty() {
            return Ok(());
        }
        for order in self.db.supplier_fulfillment_orders().list_active_by_ids(&ids, executor).await? {
            facts.insert(
                (ObjectKind::SupplierFulfillmentOrder, order.base.id.clone()),
                ObjectFact {
                    responsibility_scope_ids: None,
                    order_scope_source: None,
                    root_document_id: order.base.id.clone(),
                    label: format!("供应商履约订单 {}", order.fulfillment_order_no),
                    created_by: SYSTEM_OBJECT_OWNER.to_string(),
                    subject_versions: WorkItemSubjectVersions::constrained(vec![
                        order.base.version.to_string(),
                    ])?,
                    counterparty_ids: vec![order.supplier_id.to_string()],
                    counterparty_label: None,
                    impact_summary: None,
                    subject_briefs: HashMap::new(),
                },
            );
        }
        Ok(())
    }

    // 为工作项授权事实取数时，读取已停止的供应商供给事实；供给与可供状态都未停止时不写入。
    //
    // 调用参数：
    // * `keys` - 本批对象键；没有供给键时不读取。
    // * `facts` - 输出事实表。
    //
    // 供给状态为 `Stopped` 时写入 `offering:` 版本；可供状态为 `Stopped` 时写入 `availability:` 版本。两者都未停止则跳过该供给。
    //
    // 仓储读取失败，或版本约束无法构造时返回错误。
    pub(in crate::workbench) async fn load_supplier_offering_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut ObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = object_ids(keys, ObjectKind::SupplierOffering);
        if ids.is_empty() {
            return Ok(());
        }

        let offerings = self.db.supplier_offerings().list_active_by_ids(&ids, executor).await?;
        let offering_ids = offerings
            .iter()
            .map(|offering| erp_core::ids::SupplierOfferingId::new(offering.base.id.clone()))
            .collect::<Vec<_>>();
        let availabilities = self
            .db
            .supplier_offering_availabilities()
            .find_by_offering_ids(&offering_ids, executor)
            .await?
            .into_iter()
            .map(|availability| (availability.supplier_offering_id.to_string(), availability))
            .collect::<HashMap<_, _>>();

        for offering in offerings {
            let availability = availabilities.get(&offering.base.id);
            let subject_versions = offering.stopped_versions(availability);
            if subject_versions.is_empty() {
                continue;
            }

            facts.insert(
                (ObjectKind::SupplierOffering, offering.base.id.clone()),
                ObjectFact {
                    responsibility_scope_ids: None,
                    order_scope_source: None,
                    root_document_id: offering.base.id.clone(),
                    label: format!("供应商供给 {}", offering.supplier_sku_code),
                    created_by: offering.stable.created_by,
                    subject_versions: WorkItemSubjectVersions::constrained(subject_versions)?,
                    counterparty_ids: vec![offering.supplier_id.to_string()],
                    counterparty_label: None,
                    impact_summary: None,
                    subject_briefs: HashMap::new(),
                },
            );
        }
        Ok(())
    }
}

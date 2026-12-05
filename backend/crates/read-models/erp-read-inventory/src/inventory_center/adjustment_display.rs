use std::collections::{BTreeSet, HashMap};
use std::iter;

use persistence_core::Executor;

use super::InventoryLedgerReadService;
use super::facts::{SkuFact, SkuRevisionFact};
use erp_inventory::Result;
use erp_inventory::dto::{StockAdjustmentLineView, StockAdjustmentView};

impl InventoryLedgerReadService {
    /// 批量补齐已授权调整单表头引用的当前人员姓名。
    /// 缺失或不可读姓名保持为空。
    /// `adjustments` 为已完成对象授权的当前页或详情表头；此方法不授予读取权限；`executor` 为调用方读取快照。
    /// 人员事实端口未接线或查询失败时返回对应错误。
    pub(super) async fn enrich_adjustment_people_names(
        &self,
        adjustments: &mut [StockAdjustmentView],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = adjustments
            .iter()
            .flat_map(|adjustment| {
                iter::once(&adjustment.prepared_by)
                    .chain(adjustment.submitted_by.as_ref())
                    .chain(adjustment.current_assignee.as_ref())
            })
            .filter(|id| !id.trim().is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let names = if ids.is_empty() {
            HashMap::new()
        } else {
            self.people_facts.names_by_ids(&ids, executor).await?
        };

        for adjustment in adjustments {
            apply_names(adjustment, &names);
        }
        Ok(())
    }

    /// 批量补齐已授权调整单明细引用的当前 SKU 编码及修订名称。
    /// 缺失关联或不可读编码、名称保持为空。
    /// `lines` 为已完成所属调整单授权的明细；此方法不授予读取权限；`executor` 为调用方读取快照。
    /// 商品事实端口未接线或查询失败时返回对应错误。
    pub(super) async fn enrich_adjustment_line_names(
        &self,
        lines: &mut [StockAdjustmentLineView],
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = lines
            .iter()
            .map(|line| &line.sku_id)
            .filter(|id| !id.trim().is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let skus = if ids.is_empty() {
            HashMap::new()
        } else {
            self.catalog_facts.skus_by_ids(&ids, executor).await?
        };

        let revision_ids = skus
            .values()
            .filter_map(|sku| sku.current_revision_id.as_ref())
            .filter(|id| !id.trim().is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let revisions = if revision_ids.is_empty() {
            HashMap::new()
        } else {
            self.catalog_facts.sku_revisions_by_ids(&revision_ids, executor).await?
        };

        for line in lines {
            apply_sku_names(line, &skus, &revisions);
        }
        Ok(())
    }
}

// 用当前人员事实补齐可读姓名，禁止用人员标识补位。
// 缺失、空白或与人员标识相同的姓名保持为空。
// `names` 按人员标识索引的当前姓名。
fn apply_names(view: &mut StockAdjustmentView, names: &HashMap<String, String>) {
    view.prepared_by_name = readable_name(names.get(&view.prepared_by), &view.prepared_by);
    view.submitted_by_name = view.submitted_by.as_ref().and_then(|id| readable_name(names.get(id), id));
    view.current_assignee_name =
        view.current_assignee.as_ref().and_then(|id| readable_name(names.get(id), id));
}

// 按当前 SKU 身份及其准确修订补齐业务编码与名称。
// 缺失、空白或与 SKU 标识相同的编码、名称保持为空。
// `skus` 按 SKU 标识索引的身份事实；`revisions` 按修订标识索引的当前展示事实。
fn apply_sku_names(
    view: &mut StockAdjustmentLineView,
    skus: &HashMap<String, SkuFact>,
    revisions: &HashMap<String, SkuRevisionFact>,
) {
    let sku = skus.get(&view.sku_id);
    view.sku_code = readable_name(sku.map(|sku| &sku.sku_no), &view.sku_id);
    view.sku_name = sku
        .and_then(|sku| sku.current_revision_id.as_ref())
        .and_then(|id| revisions.get(id))
        .and_then(|revision| readable_name(Some(&revision.name), &view.sku_id));
}

fn readable_name(value: Option<&String>, id: &str) -> Option<String> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    value.map(|value| value.trim()).filter(|value| !value.is_empty() && *value != id).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::money::Quantity;
    use erp_inventory::{AdjustmentReasonType, MovementDirection, StockAdjustmentState};

    use super::*;

    fn adjustment_view_for_names() -> StockAdjustmentView {
        StockAdjustmentView {
            id: "adjustment-1".into(),
            adjustment_no: "ADJ-1".into(),
            warehouse_id: "warehouse-1".into(),
            reason_type: AdjustmentReasonType::StockGain,
            status: StockAdjustmentState::Draft,
            prepared_by: "operator-1".into(),
            prepared_by_name: None,
            submitted_by: Some("applicant-1".into()),
            submitted_by_name: None,
            current_assignee: Some("handler-1".into()),
            current_assignee_name: None,
            reviewed_by: None,
            finance_reviewed_by: None,
            note: None,
            occurred_at: None,
            version: "1".into(),
            created_at: 1,
        }
    }

    fn adjustment_line_for_names() -> StockAdjustmentLineView {
        StockAdjustmentLineView {
            id: "line-1".into(),
            sku_id: "sku-1".into(),
            sku_code: None,
            sku_name: None,
            quantity: Quantity::from_str("1").unwrap(),
            direction: MovementDirection::Increase,
        }
    }

    #[test]
    fn adjustment_names_resolve_each_exact_person_id_and_preserve_ids() {
        let mut view = adjustment_view_for_names();
        apply_names(
            &mut view,
            &HashMap::from([
                ("operator-1".into(), "  赵卫东  ".into()),
                ("applicant-1".into(), "林晓燕".into()),
                ("handler-1".into(), "王慧敏".into()),
            ]),
        );
        assert_eq!(view.prepared_by_name.as_deref(), Some("赵卫东"));
        assert_eq!(view.submitted_by_name.as_deref(), Some("林晓燕"));
        assert_eq!(view.current_assignee_name.as_deref(), Some("王慧敏"));

        assert_eq!(view.prepared_by, "operator-1");
        assert_eq!(view.submitted_by.as_deref(), Some("applicant-1"));
        assert_eq!(view.current_assignee.as_deref(), Some("handler-1"));
    }

    #[test]
    fn adjustment_names_keep_missing_blank_and_internal_ids_empty() {
        let mut view = adjustment_view_for_names();
        apply_names(
            &mut view,
            &HashMap::from([
                ("operator-1".into(), " \t ".into()),
                ("applicant-1".into(), " applicant-1 ".into()),
            ]),
        );
        assert!(view.prepared_by_name.is_none());
        assert!(view.submitted_by_name.is_none());
        assert!(view.current_assignee_name.is_none());

        view.prepared_by = " ".into();
        view.submitted_by = None;
        view.current_assignee = Some(String::new());
        apply_names(
            &mut view,
            &HashMap::from([(" ".into(), "错误的经办人".into()), (String::new(), "错误的审批人".into())]),
        );
        assert!(view.prepared_by_name.is_none());
        assert!(view.submitted_by_name.is_none());
        assert!(view.current_assignee_name.is_none());
    }

    #[test]
    fn adjustment_names_clear_stale_names_when_associations_are_missing() {
        let mut view = adjustment_view_for_names();
        view.prepared_by_name = Some("旧经办人".into());
        view.submitted_by_name = Some("旧申请人".into());
        view.current_assignee_name = Some("旧审批人".into());
        apply_names(&mut view, &HashMap::new());
        assert!(view.prepared_by_name.is_none());
        assert!(view.submitted_by_name.is_none());
        assert!(view.current_assignee_name.is_none());
    }

    #[test]
    fn adjustment_sku_names_use_the_referenced_current_revision() {
        let mut line = adjustment_line_for_names();
        let skus = HashMap::from([(
            "sku-1".into(),
            SkuFact {
                id: "sku-1".into(),
                sku_no: " SKU-001 ".into(),
                current_revision_id: Some("revision-1".into()),
            },
        )]);
        let revisions = HashMap::from([
            (
                "revision-1".into(),
                SkuRevisionFact { id: "revision-1".into(), name: " 礼品卡 ".into(), specification: None },
            ),
            (
                "revision-other".into(),
                SkuRevisionFact {
                    id: "revision-other".into(), name: "其他商品".into(), specification: None
                },
            ),
        ]);

        apply_sku_names(&mut line, &skus, &revisions);
        assert_eq!(line.sku_code.as_deref(), Some("SKU-001"));
        assert_eq!(line.sku_name.as_deref(), Some("礼品卡"));
        assert_eq!(line.sku_id, "sku-1");

        apply_sku_names(&mut line, &skus, &HashMap::new());
        assert_eq!(line.sku_code.as_deref(), Some("SKU-001"));
        assert!(line.sku_name.is_none());

        apply_sku_names(&mut line, &HashMap::new(), &revisions);
        assert!(line.sku_code.is_none());
        assert!(line.sku_name.is_none());
    }

    #[test]
    fn adjustment_sku_names_keep_blank_and_internal_ids_empty() {
        for value in [" \t ", " sku-1 "] {
            let mut line = adjustment_line_for_names();
            let skus = HashMap::from([(
                "sku-1".into(),
                SkuFact {
                    id: "sku-1".into(),
                    sku_no: value.into(),
                    current_revision_id: Some("revision-1".into()),
                },
            )]);
            let revisions = HashMap::from([(
                "revision-1".into(),
                SkuRevisionFact { id: "revision-1".into(), name: value.into(), specification: None },
            )]);
            apply_sku_names(&mut line, &skus, &revisions);
            assert!(line.sku_code.is_none());
            assert!(line.sku_name.is_none());
        }
    }

    #[test]
    fn adjustment_sku_codes_preserve_long_numeric_and_uuid_shaped_business_codes() {
        for code in ["123456789012345678901234", "550e8400-e29b-41d4-a716-446655440000"] {
            let mut line = adjustment_line_for_names();
            let skus = HashMap::from([(
                "sku-1".into(),
                SkuFact { id: "sku-1".into(), sku_no: code.into(), current_revision_id: None },
            )]);
            apply_sku_names(&mut line, &skus, &HashMap::new());
            assert_eq!(line.sku_code.as_deref(), Some(code));
            assert!(line.sku_name.is_none());
        }
    }
}

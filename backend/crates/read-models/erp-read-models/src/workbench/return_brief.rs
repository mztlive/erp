//! 销售售后处理单与采购退货单审批任务的事项简报装载。

use std::collections::{HashMap, HashSet};

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{
    CustomerAccountId, PurchaseOrderRevisionId, PurchaseReturnOrderId, SalesOrderRevisionId,
    SalesReturnCaseId, SupplierAccountId,
};
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;
use erp_party::PartyExt;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::entity::returns::SalesReturnCase;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supplier::SupplierExt;
use erp_supplier::repository::prelude::*;
use mongodb::bson::doc;
use persistence_core::{Executor, Repository, aggregate};
use serde::Deserialize;

use super::authority::returns::{purchase_return_order_fact, sales_return_case_fact};
use super::brief::{
    BRIEF_LINE_LIMIT, BriefLine, BriefSection, ObjectBriefSource, format_quantity, join_list_summary,
    non_empty, push_document_section, push_section,
};
use super::presentation::format_yuan;
use super::{ObjectKind, WorkbenchFactsReader, WorkbenchObjectFact, WorkbenchObjectFactMap, object_ids};
use crate::errors::Result;
use crate::fulfillment_center::purchase_source::{PurchaseSourceSummary, load_purchase_source_summaries};

impl WorkbenchFactsReader<'_> {
    pub(super) async fn load_sales_return_case_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut WorkbenchObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = object_ids(keys, ObjectKind::SalesReturnCase);
        if ids.is_empty() {
            return Ok(());
        }
        let cases = Repository::list_active_by_ids(&self.db.sales_return_cases(), &ids, executor).await?;
        if cases.is_empty() {
            return Ok(());
        }

        let so_ids = cases.iter().map(|c| c.sales_order_id.to_string()).collect::<Vec<_>>();
        let orders: HashMap<String, _> = self
            .facts_reader()
            .read_sales_orders(&so_ids, executor)
            .await?
            .into_iter()
            .map(|o| (o.base.id.clone(), o))
            .collect();

        let customer_ids: Vec<CustomerAccountId> = orders.values().map(|o| o.customer_id.clone()).collect();
        let customers = self.db.customer_accounts().find_accounts_by_ids(&customer_ids, executor).await?;
        let party_ids = customers.iter().map(|c| c.party_id.clone()).collect::<Vec<_>>();
        let party_names = self.db.party().current_legal_names_by_party_ids(&party_ids, executor).await?;
        let customer_names: HashMap<String, String> = customers
            .into_iter()
            .filter_map(|c| party_names.get(c.party_id.as_ref()).cloned().map(|n| (c.base.id, n)))
            .collect();

        let rev_ids: Vec<SalesOrderRevisionId> = orders
            .values()
            .filter_map(|o| o.stable.current_revision_id.clone().map(SalesOrderRevisionId::new))
            .collect();
        let mut line_labels: HashMap<String, (String, Option<String>)> = HashMap::new();
        for rev_id in rev_ids {
            for rl in self.db.sales_order_revision_lines().list_lines_by_revision(&rev_id, executor).await? {
                line_labels
                    .insert(rl.sales_order_line_id.to_string(), (rl.item_name_snapshot, rl.unit_snapshot));
            }
        }

        let case_ids: Vec<SalesReturnCaseId> =
            cases.iter().map(|c| SalesReturnCaseId::new(c.base.id.clone())).collect();
        let all_lines = self.db.sales_return_lines().find_lines_by_cases(&case_ids, executor).await?;
        let mut lines_by_case: HashMap<String, Vec<_>> = HashMap::new();
        for line in all_lines {
            lines_by_case.entry(line.sales_return_case_id.to_string()).or_default().push(line);
        }

        let po_ids = crate::support::dedup_ordered(
            cases.iter().filter_map(|c| c.source_purchase_order_id().map(ToString::to_string)),
        );
        let purchase_orders: HashMap<String, _> = if po_ids.is_empty() {
            HashMap::new()
        } else {
            self.facts_reader()
                .read_purchase_orders(&po_ids, executor)
                .await?
                .into_iter()
                .map(|o| (o.base.id.clone(), o))
                .collect()
        };
        let po_summaries = load_purchase_source_summaries(self.db, purchase_orders, executor).await?;
        let batch_counts = load_sales_return_batch_counts(self.db, &cases, executor).await?;

        for case in cases {
            let so = orders.get(case.sales_order_id.as_ref());
            let customer_name = so.and_then(|o| customer_names.get(o.customer_id.as_ref())).cloned();
            let mut auth_fact =
                sales_return_case_fact(&case, so.map(|o| o.order_no.as_str()), customer_name.as_deref())?;
            if let Some(o) = so {
                auth_fact.push_counterparty_id(o.customer_id.to_string());
                auth_fact.push_counterparty_id(o.settlement_party_id.to_string());
            }

            let case_lines = lines_by_case.remove(&case.base.id).unwrap_or_default();
            let total_lines = case_lines.len();
            let more_count = total_lines.saturating_sub(BRIEF_LINE_LIMIT) as u32;
            let brief_lines = case_lines
                .iter()
                .take(BRIEF_LINE_LIMIT)
                .map(|line| {
                    let (title, unit) = line_labels
                        .get(line.sales_order_line_id.as_ref())
                        .cloned()
                        .unwrap_or_else(|| ("商品".to_string(), None));
                    BriefLine {
                        title,
                        quantity: Some(format_quantity(&line.requested_quantity, unit.as_deref())),
                        due_label: None,
                    }
                })
                .collect();

            let mut sections = Vec::new();
            let so_id = case.sales_order_id.to_string();
            push_document_section(&mut sections, "来源销售单", so.map(|o| o.order_no.as_str()), Some(&so_id));
            push_section(&mut sections, "处理类型", Some(case.case_type.label()), false);
            push_section(&mut sections, "处置方式", Some(case.resolution_mode.label()), false);
            push_section(&mut sections, "退回路线", Some(case.return_route.label()), false);
            push_section(&mut sections, "原因", non_empty(&case.reason).as_deref(), false);
            push_section(
                &mut sections,
                "金额调整说明",
                case.amount_adjustment_reason.as_deref().and_then(non_empty).as_deref(),
                false,
            );
            append_sales_return_procurement_sections(&mut sections, &case, &po_summaries, &batch_counts);

            let amount_label = case.credit_amount.map(|a| format_yuan(&a));
            let source = ObjectBriefSource {
                customer: customer_name,
                amount_label: amount_label.clone(),
                extra_sections: sections,
                list_summary: join_list_summary([
                    so.map(|o| format!("销售单 {}", o.order_no)),
                    Some(case.case_type.label().to_string()),
                    Some(case.return_route.label().to_string()),
                    amount_label,
                    non_empty(&case.reason),
                ]),
                lines: brief_lines,
                more_count,
                submitter_name: non_empty(&case.stable.created_by),
            };
            let mut fact = WorkbenchObjectFact::from_authority(auth_fact);
            fact.display.brief_source = Some(source);
            fact.display.approval_subject_version =
                (case.approval_subject_version > 0).then_some(case.approval_subject_version);
            facts.insert((ObjectKind::SalesReturnCase, case.base.id.clone()), fact);
        }
        Ok(())
    }

    pub(super) async fn load_purchase_return_order_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut WorkbenchObjectFactMap,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let ids = object_ids(keys, ObjectKind::PurchaseReturnOrder);
        if ids.is_empty() {
            return Ok(());
        }
        let orders =
            Repository::list_active_by_ids(&self.db.purchase_return_orders(), &ids, executor).await?;
        if orders.is_empty() {
            return Ok(());
        }

        let po_ids = orders.iter().map(|o| o.purchase_order_id.to_string()).collect::<Vec<_>>();
        let pos: HashMap<String, _> = self
            .facts_reader()
            .read_purchase_orders(&po_ids, executor)
            .await?
            .into_iter()
            .map(|o| (o.base.id.clone(), o))
            .collect();

        let supplier_ids: Vec<SupplierAccountId> = pos.values().map(|o| o.supplier_id.clone()).collect();
        let suppliers = self.db.supplier_accounts().find_accounts_by_ids(&supplier_ids, executor).await?;
        let party_ids = suppliers.iter().map(|s| s.party_id.clone()).collect::<Vec<_>>();
        let party_names = self.db.party().current_legal_names_by_party_ids(&party_ids, executor).await?;
        let supplier_names: HashMap<String, String> = suppliers
            .into_iter()
            .filter_map(|s| party_names.get(s.party_id.as_ref()).cloned().map(|n| (s.base.id, n)))
            .collect();

        let rev_ids: Vec<PurchaseOrderRevisionId> = pos
            .values()
            .filter_map(|o| o.stable.current_revision_id.clone().map(PurchaseOrderRevisionId::new))
            .collect();
        let mut po_line_labels: HashMap<String, (String, Option<String>)> = HashMap::new();
        for rl in
            self.db.purchase_order_revision_lines().find_lines_by_revision_ids(&rev_ids, executor).await?
        {
            po_line_labels.insert(
                rl.base.id.clone(),
                (rl.product_name_snapshot.unwrap_or_else(|| "商品".to_string()), rl.base_unit_code),
            );
        }

        let order_ids: Vec<PurchaseReturnOrderId> =
            orders.iter().map(|o| PurchaseReturnOrderId::new(o.base.id.clone())).collect();
        let all_lines = self.db.purchase_return_lines().find_lines_by_orders(&order_ids, executor).await?;
        let mut lines_by_order: HashMap<String, Vec<_>> = HashMap::new();
        for line in all_lines {
            lines_by_order.entry(line.purchase_return_order_id.to_string()).or_default().push(line);
        }

        for order in orders {
            let po = pos.get(order.purchase_order_id.as_ref());
            let supplier_name = po.and_then(|o| supplier_names.get(o.supplier_id.as_ref())).cloned();
            let mut auth_fact = purchase_return_order_fact(
                &order,
                po.map(|o| o.purchase_no.as_str()),
                supplier_name.as_deref(),
            )?;
            if let Some(o) = po {
                auth_fact.push_counterparty_id(o.supplier_id.to_string());
            }

            let order_lines = lines_by_order.remove(&order.base.id).unwrap_or_default();
            let total_lines = order_lines.len();
            let more_count = total_lines.saturating_sub(BRIEF_LINE_LIMIT) as u32;
            let brief_lines = order_lines
                .iter()
                .take(BRIEF_LINE_LIMIT)
                .map(|line| {
                    let (title, unit) = po_line_labels
                        .get(line.purchase_order_revision_line_id.as_ref())
                        .cloned()
                        .unwrap_or_else(|| ("商品".to_string(), None));
                    BriefLine {
                        title,
                        quantity: Some(format_quantity(&line.return_quantity, unit.as_deref())),
                        due_label: None,
                    }
                })
                .collect();

            let mut sections = Vec::new();
            let po_id = order.purchase_order_id.to_string();
            push_document_section(
                &mut sections,
                "来源采购单",
                po.map(|o| o.purchase_no.as_str()),
                Some(&po_id),
            );
            push_section(&mut sections, "退货模式", Some(order.return_mode.label()), false);
            push_section(&mut sections, "供应商", supplier_name.as_deref(), false);
            push_section(
                &mut sections,
                "供应商确认",
                order.supplier_confirmation.as_deref().and_then(non_empty).as_deref(),
                false,
            );
            push_section(
                &mut sections,
                "金额调整说明",
                order.amount_adjustment_reason.as_deref().and_then(non_empty).as_deref(),
                false,
            );

            let amount_label = order.debit_amount.map(|a| format_yuan(&a));
            let source = ObjectBriefSource {
                customer: supplier_name,
                amount_label: amount_label.clone(),
                extra_sections: sections,
                list_summary: join_list_summary([
                    po.map(|o| format!("采购单 {}", o.purchase_no)),
                    Some(order.return_mode.label().to_string()),
                    amount_label,
                    order.supplier_confirmation.as_deref().and_then(non_empty),
                ]),
                lines: brief_lines,
                more_count,
                submitter_name: non_empty(&order.stable.created_by),
            };
            let mut fact = WorkbenchObjectFact::from_authority(auth_fact);
            fact.display.brief_source = Some(source);
            fact.display.approval_subject_version =
                (order.approval_subject_version > 0).then_some(order.approval_subject_version);
            facts.insert((ObjectKind::PurchaseReturnOrder, order.base.id.clone()), fact);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct BatchCountRow {
    #[serde(rename = "_id")]
    key: BatchCountKey,
    total: u64,
}

#[derive(Deserialize)]
struct BatchCountKey {
    application_batch_id: String,
    sales_order_id: String,
}

async fn load_sales_return_batch_counts(
    db: &mongodb::Database,
    cases: &[SalesReturnCase],
    executor: &mut dyn Executor,
) -> Result<HashMap<(String, String), u64>> {
    let groups: HashSet<(String, String)> = cases
        .iter()
        .filter_map(|case| {
            case.application_batch_id
                .as_deref()
                .and_then(non_empty)
                .map(|batch_id| (batch_id, case.sales_order_id.to_string()))
        })
        .collect();
    if groups.is_empty() {
        return Ok(HashMap::new());
    }
    let or_filters: Vec<_> = groups
        .into_iter()
        .map(|(batch_id, sales_order_id)| {
            doc! { "application_batch_id": batch_id, "sales_order_id": sales_order_id }
        })
        .collect();
    let rows = aggregate::rows::<BatchCountRow>(
        &db.collection::<BatchCountRow>(<mongodb::Database as ReturnsExt>::SALES_RETURN_CASES),
        vec![
            doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$or": or_filters } },
            doc! {
                "$group": {
                    "_id": {
                        "application_batch_id": "$application_batch_id",
                        "sales_order_id": "$sales_order_id",
                    },
                    "total": { "$sum": 1_i64 },
                }
            },
        ],
        executor,
    )
    .await?;
    Ok(rows.into_iter().map(|row| ((row.key.application_batch_id, row.key.sales_order_id), row.total)).collect())
}

fn append_sales_return_procurement_sections(
    sections: &mut Vec<BriefSection>,
    case: &SalesReturnCase,
    po_summaries: &HashMap<String, PurchaseSourceSummary>,
    batch_counts: &HashMap<(String, String), u64>,
) {
    if let Some(po_id) = case.source_purchase_order_id()
        && let Some(summary) = po_summaries.get(po_id.as_ref())
    {
        push_document_section(
            sections,
            "来源采购单",
            Some(summary.purchase_order_no.as_str()),
            Some(po_id.as_ref()),
        );
        push_section(sections, "供应商", summary.supplier_name.as_deref(), false);
        let owner_label = summary
            .owner_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| summary.owner_user_id.as_deref().map(str::trim).filter(|s| !s.is_empty()));
        push_section(sections, "原采购负责人", owner_label, false);
    }
    if let Some(batch_id) = case.application_batch_id.as_deref().and_then(non_empty) {
        let total =
            batch_counts.get(&(batch_id.clone(), case.sales_order_id.to_string())).copied().unwrap_or(1);
        let label = if total >= 2 { format!("共 {total} 张（批次 {batch_id}）") } else { batch_id };
        push_section(sections, "同批拆分单", Some(&label), false);
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::{PurchaseOrderId, SalesOrderId};
    use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseData};

    use super::*;

    fn sample_case(po_id: Option<&str>, batch_id: Option<&str>) -> SalesReturnCase {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "质量问题".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: Vec::new(),
            },
            "seller",
        )
        .unwrap();
        case.set_source_purchase_order(po_id.map(PurchaseOrderId::new));
        case.application_batch_id = batch_id.map(str::to_owned);
        case
    }

    #[test]
    fn procurement_and_batch_sections_render_expected_labels_and_fallbacks() {
        let case = sample_case(Some("po-1"), Some("SRB-1"));
        let summaries = HashMap::from([(
            "po-1".to_string(),
            PurchaseSourceSummary {
                purchase_order_no: "PO-2026-001".into(),
                supplier_name: Some("华东纸业".into()),
                owner_user_id: Some("buyer-1".into()),
                owner_name: Some("陈国平".into()),
            },
        )]);
        let batch_counts = HashMap::from([(("SRB-1".to_string(), "so-1".to_string()), 3)]);
        let mut sections = Vec::new();
        append_sales_return_procurement_sections(&mut sections, &case, &summaries, &batch_counts);

        assert_eq!(
            sections,
            vec![
                BriefSection {
                    label: "来源采购单".into(),
                    value: "PO-2026-001".into(),
                    numeric: false,
                    object_id: Some("po-1".into()),
                },
                BriefSection {
                    label: "供应商".into(),
                    value: "华东纸业".into(),
                    numeric: false,
                    object_id: None,
                },
                BriefSection {
                    label: "原采购负责人".into(),
                    value: "陈国平".into(),
                    numeric: false,
                    object_id: None,
                },
                BriefSection {
                    label: "同批拆分单".into(),
                    value: "共 3 张（批次 SRB-1）".into(),
                    numeric: false,
                    object_id: None,
                },
            ]
        );
    }

    #[test]
    fn procurement_sections_fall_back_to_owner_user_id_and_single_batch_id() {
        let case = sample_case(Some("po-2"), Some("SRB-SINGLE"));
        let summaries = HashMap::from([(
            "po-2".to_string(),
            PurchaseSourceSummary {
                purchase_order_no: "PO-2026-002".into(),
                supplier_name: None,
                owner_user_id: Some("buyer-fallback".into()),
                owner_name: Some("   ".into()),
            },
        )]);
        let batch_counts = HashMap::from([(("SRB-SINGLE".to_string(), "so-1".to_string()), 1)]);
        let mut sections = Vec::new();
        append_sales_return_procurement_sections(&mut sections, &case, &summaries, &batch_counts);

        assert_eq!(sections.len(), 3);
        assert_eq!(sections[1].label, "原采购负责人");
        assert_eq!(sections[1].value, "buyer-fallback");
        assert_eq!(sections[2].label, "同批拆分单");
        assert_eq!(sections[2].value, "SRB-SINGLE");
    }

    #[test]
    fn own_stock_case_without_batch_adds_no_procurement_or_batch_sections() {
        let case = sample_case(None, None);
        let mut sections = Vec::new();
        append_sales_return_procurement_sections(&mut sections, &case, &HashMap::new(), &HashMap::new());
        assert!(sections.is_empty());
    }
}

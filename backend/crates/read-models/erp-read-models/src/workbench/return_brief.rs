//! 销售售后处理单与采购退货单审批任务的事项简报装载。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{
    CustomerAccountId, PurchaseOrderRevisionId, PurchaseReturnOrderId, SalesOrderRevisionId,
    SalesReturnCaseId, SupplierAccountId,
};
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;
use erp_party::PartyExt;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supplier::SupplierExt;
use erp_supplier::repository::prelude::*;
use persistence_core::{Executor, Repository};

use super::authority::returns::{purchase_return_order_fact, sales_return_case_fact};
use super::brief::{
    BRIEF_LINE_LIMIT, BriefLine, ObjectBriefSource, format_quantity, join_list_summary, non_empty,
    push_document_section, push_section,
};
use super::presentation::format_yuan;
use super::{ObjectKind, WorkbenchFactsReader, WorkbenchObjectFact, WorkbenchObjectFactMap, object_ids};
use crate::errors::Result;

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

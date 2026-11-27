//! 销售售后处理单与采购退货单的工作项授权对象事实。

use std::collections::{HashMap, HashSet};

use erp_returns::entity::returns::{PurchaseReturnOrder, SalesReturnCase};
use erp_returns::repository::ReturnsExt;
use erp_workflow::entity::work_item::WorkItemSubjectVersions;
use erp_workflow::ports::OrderTaskSource;
use persistence_core::{Executor, Repository};

use super::{ObjectFact, ObjectFactMap, ObjectKind, object_ids};
use crate::errors::Result;

impl super::WorkItemFactsReader {
    /// 读取销售售后处理单的权威授权与基础展示事实。
    pub(in crate::workbench) async fn load_sales_return_case_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut ObjectFactMap,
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
            .read_sales_orders(&so_ids, executor)
            .await?
            .into_iter()
            .map(|o| (o.base.id.clone(), o))
            .collect();

        for case in cases {
            let order = orders.get(case.sales_order_id.as_ref());
            let mut fact = sales_return_case_fact(&case, order.map(|o| o.order_no.as_str()), None)?;
            if let Some(order) = order {
                fact.push_counterparty_id(order.customer_id.to_string());
                fact.push_counterparty_id(order.settlement_party_id.to_string());
            }
            facts.insert((ObjectKind::SalesReturnCase, case.base.id.clone()), fact);
        }
        Ok(())
    }

    /// 读取采购退货单的权威授权与基础展示事实。
    pub(in crate::workbench) async fn load_purchase_return_order_facts(
        &self,
        keys: &HashSet<(ObjectKind, String)>,
        facts: &mut ObjectFactMap,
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
            .read_purchase_orders(&po_ids, executor)
            .await?
            .into_iter()
            .map(|o| (o.base.id.clone(), o))
            .collect();

        for order in orders {
            let po = pos.get(order.purchase_order_id.as_ref());
            let mut fact = purchase_return_order_fact(&order, po.map(|o| o.purchase_no.as_str()), None)?;
            if let Some(po) = po {
                fact.push_counterparty_id(po.supplier_id.to_string());
            }
            facts.insert((ObjectKind::PurchaseReturnOrder, order.base.id.clone()), fact);
        }
        Ok(())
    }
}

pub(in crate::workbench) fn sales_return_case_fact(
    case: &SalesReturnCase,
    sales_no: Option<&str>,
    customer_name: Option<&str>,
) -> Result<ObjectFact> {
    let mut fact = ObjectFact::new(
        case.sales_order_id.to_string(),
        format!("售后处理单 {}", case.return_no),
        case.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Sales(case.sales_order_id.to_string()));
    if case.approval_subject_version > 0 {
        fact.subject_versions =
            WorkItemSubjectVersions::constrained(vec![case.approval_subject_version.to_string()])?;
    }
    fact.counterparty_label = customer_name.map(ToOwned::to_owned);
    fact.impact_summary = Some(match sales_no {
        Some(no) => format!("关联销售单 {no} · 审批通过后方可执行退换货或财务退款/红字冲减"),
        None => "审批通过后方可执行退换货或财务退款/红字冲减".to_string(),
    });
    Ok(fact)
}

pub(in crate::workbench) fn purchase_return_order_fact(
    order: &PurchaseReturnOrder,
    purchase_no: Option<&str>,
    supplier_name: Option<&str>,
) -> Result<ObjectFact> {
    let mut fact = ObjectFact::new(
        order.purchase_order_id.to_string(),
        format!("采购退货单 {}", order.purchase_return_no),
        order.stable.created_by.clone(),
    );
    fact.order_scope_source = Some(OrderTaskSource::Purchase(order.purchase_order_id.to_string()));
    if order.approval_subject_version > 0 {
        fact.subject_versions =
            WorkItemSubjectVersions::constrained(vec![order.approval_subject_version.to_string()])?;
    }
    fact.counterparty_label = supplier_name.map(ToOwned::to_owned);
    fact.impact_summary = Some(match purchase_no {
        Some(no) => format!("关联采购单 {no} · 审批通过后方可执行退货出库或扣款结算"),
        None => "审批通过后方可执行退货出库或扣款结算".to_string(),
    });
    Ok(fact)
}

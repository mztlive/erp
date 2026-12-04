//! 采购详情有序读取与纯视图装配；全部事实沿已授权的原快照读取。

use erp_core::ids::PurchaseOrderRevisionLineId;
use erp_procurement::dto::purchase_order::{
    PurchaseChangeSummaryView, PurchaseOrderLineView, PurchaseSalesAllocationView, TotalsView,
};
use erp_procurement::entity::purchase_order::{
    FulfillmentResponsibility, ProgressStatus, PurchaseChangeOrder, PurchaseLineSalesAllocation,
    PurchaseOrder, PurchaseOrderRevisionLine,
};
use erp_procurement::repository::purchase_expense::occurrences_by_orders;
use erp_procurement::service::purchase_order::freight_follow_up::freight_follow_ups;
use erp_returns::entity::returns::SalesReturnCaseStatus;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::sales_order::inquiry_source::inquiry_sources;
use erp_warehouse::repository::WarehouseExt;
use erp_workflow::WorkItemType;
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::document_registry::find_approval_binding;
use mongodb::Database;
use persistence_core::Executor;

use super::source_update::purchase_source_update_view;
use super::{center_content_source, owner_display, payment_progress, sales_no_for, supplier_display};
use crate::purchase_center::PurchaseOrderReadService;
use crate::purchase_center::approval_query::load_document_approval;
use crate::purchase_center::dto::{
    DocumentApprovalView, PurchaseDeliveryJudgementView, PurchaseDeliverySummaryView,
    PurchaseOrderCenterView, PurchaseOrderPayableSummaryView, PurchaseReturnRefundRecordView,
    PurchaseSourceSalesOrderView,
};
use crate::purchase_center::repository::{PurchaseOrderCenterFacts, load_purchase_order_center_facts};
use crate::purchase_center::return_quantities::returned_quantities_by_current_line;
use crate::purchase_center::source_sales::source_sales;
use crate::{Error, OrderLineReturnQuantityView, Result};

/// 当前采购事实中已经按原有校验顺序解析的展示身份。
struct CenterIdentity {
    supplier_name: String,
    sales_order_id: String,
    sales_order_no: String,
    owner_user_id: String,
    owner_name: String,
}

/// 当前内容选择结果；版本优先于提交，缺内容时保持零金额和空行。
struct CenterContent {
    source: String,
    lines: Vec<PurchaseOrderLineView>,
    totals: TotalsView,
}

/// 已读取的分配、变更和财务事实，只执行无 I/O 的映射。
struct CenterRelations {
    payment_progress: ProgressStatus,
    revision_no: Option<u32>,
    allocations: Vec<PurchaseSalesAllocationView>,
    changes: Vec<PurchaseChangeSummaryView>,
    payable_summary: Option<PurchaseOrderPayableSummaryView>,
    return_refund_records: Vec<PurchaseReturnRefundRecordView>,
}

impl PurchaseOrderReadService {
    // 依据原有顺序装配已授权采购对象中心；交付检查由原读取入口执行。
    //
    // 调用参数：
    // * `id` - 调用方已证明本次采购业务入口及对象资格的采购单身份。
    // * `executor` - 当前查询凭证所属的原事务执行器。
    //
    // 返回原采购事实、可选关联销售投影及审批结构。
    //
    // 采购主表缺失、销售编号或责任关系异常、审批关联或仓储读取失败时拒绝。
    pub(super) async fn detail_view(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<PurchaseOrderCenterView> {
        let mut facts = load_purchase_order_center_facts(&self.db, id, executor).await?;
        let order =
            facts.order.take().ok_or_else(erp_procurement::query_errors::purchase_order_not_visible)?;

        let identity = center_identity(&order, &facts)?;
        let mut content = center_content(&facts);
        let line_return_quantities =
            load_line_return_quantities(&self.db, &order, &facts.revision_lines, executor).await?;
        attach_inquiry_number(&self.db, &order, &mut content.lines, executor).await?;
        let occurrences =
            occurrences_by_orders(&self.db, std::slice::from_ref(&order.base.id), executor).await?;
        PurchaseOrderLineView::attach_occurrences(&mut content.lines, &occurrences);

        let source =
            match source_sales(&self.db, &order, &content.lines, self.revision_materials, executor).await {
                Ok(source) => Some(source),
                Err(error) => {
                    tracing::warn!(purchase_order_id = %id, error = %error, "采购关联销售资料暂不可读取");
                    None
                },
            };
        let relations = center_relations(facts);

        let binding =
            match find_approval_binding(&self.db, &order.base.id, executor).await.map_err(Error::from) {
                Ok(binding) => binding,
                Err(Error::NotFound(_)) => None,
                Err(error) => return Err(error),
            };
        let approval =
            load_document_approval(&self.db, &order.base.id, binding.as_ref(), order.stable.status, executor)
                .await?;

        let mut view = center_view(&order, identity, content, source, relations, approval);
        view.line_return_quantities = line_return_quantities;
        view.target_warehouse_name = target_warehouse_name(&self.db, &order, executor).await?;
        view.source_update =
            purchase_source_update_view(&self.db, self.coverage.as_ref(), &order, executor).await?;
        view.pending_direct_return_numbers =
            pending_direct_return_numbers(&self.db, &order, executor).await?;
        view.delivery = delivery_summary(&self.db, &order, executor).await?;

        let (api_executions, fulfillment_quantities) =
            super::fulfillment::fulfillment_views(&self.db, &order, executor).await?;
        view.api_executions = api_executions;
        view.fulfillment_quantities = fulfillment_quantities;
        Ok(view)
    }
}

async fn load_line_return_quantities(
    db: &Database,
    order: &PurchaseOrder,
    current_lines: &[PurchaseOrderRevisionLine],
    executor: &mut dyn Executor,
) -> Result<Vec<OrderLineReturnQuantityView>> {
    if !current_lines.iter().any(|line| line.quantity.is_some()) {
        return Ok(Vec::new());
    }
    let returned = returned_quantities_by_current_line(db, order, current_lines, executor).await?;
    current_lines
        .iter()
        .filter_map(|line| line.quantity.map(|ordered| (line.base.id.as_str(), ordered)))
        .map(|(id, ordered)| {
            let returned = returned.total.get(&PurchaseOrderRevisionLineId::new(id)).copied();
            OrderLineReturnQuantityView::new(id, ordered, returned).map_err(Error::from)
        })
        .collect()
}

async fn pending_direct_return_numbers(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    if order.fulfillment_responsibility != FulfillmentResponsibility::SupplierDirect {
        return Ok(Vec::new());
    }
    let tasks = db.work_items().list_active_by_object("purchase_order", &order.base.id, executor).await?;
    let ids = tasks
        .iter()
        .filter(|task| task.work_item_type == WorkItemType::PurchaseDirectReturn)
        .flat_map(|task| task.links())
        .filter(|link| link.object_type() == "sales_return_case")
        .map(|link| link.object_id().to_owned())
        .collect::<Vec<_>>();
    let mut numbers = db
        .sales_return_cases()
        .list_active_by_ids(&ids, executor)
        .await?
        .into_iter()
        .filter(|case| {
            case.sales_order_id == order.sales_order_id
                && case.stable.status() == SalesReturnCaseStatus::PendingProcurement
        })
        .map(|case| case.return_no)
        .collect::<Vec<_>>();
    numbers.sort_unstable();
    Ok(numbers)
}

async fn attach_inquiry_number(
    db: &Database,
    order: &PurchaseOrder,
    lines: &mut [PurchaseOrderLineView],
    executor: &mut dyn Executor,
) -> Result<()> {
    if !lines.iter().any(|line| line.inquiry_quote_source.is_some()) {
        return Ok(());
    }
    let source = inquiry_sources(db).find_by_id(order.sales_order_id.as_ref(), executor).await?;
    if let Some(source) = source {
        for line in lines {
            if let Some(quote) = &mut line.inquiry_quote_source
                && quote.inquiry_id == source.inquiry_id
            {
                quote.inquiry_no = Some(source.inquiry_no.clone());
            }
        }
    }
    Ok(())
}

// 生成采购中心详情视图时，汇总采购单冻结的配送判定，并标出仍待追加运费的商品。
//
// 调用参数：
// * `order` - 采购单
//
// 选源采购单返回价格依据与逐行判定；费用采购单与历史采购单返回空。
//
// 采购事实读取失败时返回错误。
async fn delivery_summary(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Option<PurchaseDeliverySummaryView>> {
    let Some(price_basis) = order.sourcing_delivery.supply_price_basis else {
        return Ok(None);
    };

    let sales_order_id = order.sales_order_id.to_string();
    let follow_ups = freight_follow_ups(db, std::slice::from_ref(&sales_order_id), executor).await?;
    let pending = follow_ups
        .into_iter()
        .filter(|item| item.purchase_order_id == order.base.id)
        .map(|item| item.sales_order_line_id)
        .collect::<std::collections::HashSet<_>>();

    let lines = order
        .sourcing_delivery
        .delivery_judgements
        .iter()
        .map(|judgement| PurchaseDeliveryJudgementView {
            sales_order_line_id: judgement.sales_order_line_id.to_string(),
            template_name: judgement.template_name.clone(),
            template_revision_no: judgement.template_revision_no,
            freight_extra: judgement.freight_extra,
            freight_pending: pending.contains(judgement.sales_order_line_id.as_ref()),
            waiver: order
                .sourcing_delivery
                .freight_waivers
                .iter()
                .find(|waiver| waiver.sales_order_line_id == judgement.sales_order_line_id)
                .cloned(),
        })
        .collect();
    Ok(Some(PurchaseDeliverySummaryView { price_basis, lines }))
}

// 组装采购中心详情时，保留供应商、销售单号、当前责任人的原校验顺序与默认展示规则。
fn center_identity(order: &PurchaseOrder, facts: &PurchaseOrderCenterFacts) -> Result<CenterIdentity> {
    let supplier_name = supplier_display(order.supplier_id.as_ref(), facts.supplier_name.as_deref());
    let sales_order_id = order.sales_order_id.to_string();
    let sales_order_no = sales_no_for(facts.sales_order_no.as_deref())?;
    let owner_user_id = order.current_owner_user_id()?.to_string();
    let owner_name = owner_display(Some(&owner_user_id), facts.owner_name.as_deref());
    Ok(CenterIdentity { supplier_name, sales_order_id, sales_order_no, owner_user_id, owner_name })
}

// 处理采购中心详情时，当前版本 > 当前提交 > 空内容；沿用取消审批草稿的既有内容来源解释。
fn center_content(facts: &PurchaseOrderCenterFacts) -> CenterContent {
    let source = center_content_source(
        facts.current_revision.is_some(),
        facts.current_submission.as_ref().map(|submission| submission.content_source()),
    );
    let (lines, totals) = if let Some(revision) = &facts.current_revision {
        (
            facts.revision_lines.iter().map(PurchaseOrderLineView::from_revision).collect(),
            TotalsView::from_revision(revision),
        )
    } else if let Some(submission) = &facts.current_submission {
        (
            facts.submission_lines.iter().map(PurchaseOrderLineView::from_submission).collect(),
            TotalsView {
                gross: submission.gross_amount.to_string(),
                net: submission.net_amount.to_string(),
                tax: submission.tax_amount.to_string(),
            },
        )
    } else {
        (Vec::new(), TotalsView { gross: "0.00".into(), net: "0.00".into(), tax: "0.00".into() })
    };
    CenterContent { source, lines, totals }
}

// 处理采购中心详情时，原始事实消费顺序保持分配、变更、版本号及应付汇总。
fn center_relations(facts: PurchaseOrderCenterFacts) -> CenterRelations {
    let payment_progress = payment_progress(facts.payable.as_ref().map(|account| account.status));
    let allocations = allocation_views(facts.allocations);
    let changes = change_views(facts.changes);
    let revision_no = facts.current_revision.as_ref().map(|revision| revision.revision.revision_no);
    let payable_summary = facts.payable.as_ref().map(|account| PurchaseOrderPayableSummaryView {
        payable_account_id: account.id.clone(),
        payable_open_amount: account.open_total,
        paid_allocated_amount: account.settled_total,
        over_settled_total: account.over_settled_total,
        return_refund_available_total: account.return_refund_available_total,
        purchase_invoice_allocated_amount: account.invoiced_total,
        over_invoiced_total: account.over_invoiced_total,
    });
    CenterRelations {
        payment_progress,
        revision_no,
        allocations,
        changes,
        payable_summary,
        return_refund_records: facts.return_refund_records,
    }
}

// 处理采购中心详情时，生效采购销售分配逐字段转换，保留输入次序及所有精确十进制金额。
fn allocation_views(allocations: Vec<PurchaseLineSalesAllocation>) -> Vec<PurchaseSalesAllocationView> {
    allocations
        .into_iter()
        .map(|allocation| PurchaseSalesAllocationView {
            id: allocation.base.id,
            purchase_order_revision_line_id: allocation.purchase_order_revision_line_id.to_string(),
            sales_order_revision_line_id: allocation.sales_order_revision_line_id.to_string(),
            allocated_quantity: allocation.allocated_quantity.to_string(),
            allocated_cost_gross: allocation.allocated_cost_gross.to_string(),
            allocated_cost_net: allocation.allocated_cost_net.to_string(),
        })
        .collect()
}

// 处理采购中心详情时，采购变更摘要逐字段转换，不更改排序或状态映射。
fn change_views(changes: Vec<PurchaseChangeOrder>) -> Vec<PurchaseChangeSummaryView> {
    changes
        .into_iter()
        .map(|change| PurchaseChangeSummaryView {
            change_id: change.base.id.clone(),
            status: change.stable.status.as_str().to_string(),
            base_revision_id: change.base_revision_id.to_string(),
            effective_revision_id: change.effective_revision_id.as_ref().map(ToString::to_string),
            reason: change.reason,
            created_at: change.base.created_at,
        })
        .collect()
}

// 生成采购中心详情视图时，已解析身份、内容及关联事实统一组装为既有对象中心响应。
fn center_view(
    order: &PurchaseOrder,
    identity: CenterIdentity,
    content: CenterContent,
    source_sales_order: Option<PurchaseSourceSalesOrderView>,
    relations: CenterRelations,
    approval: DocumentApprovalView,
) -> PurchaseOrderCenterView {
    PurchaseOrderCenterView {
        id: order.base.id.clone(),
        purchase_no: order.purchase_no.clone(),
        status: order.stable.status,
        review_status: order.review_status,
        version: order.base.version,
        sales_order_id: identity.sales_order_id,
        sales_order_no: identity.sales_order_no,
        supplier_id: order.supplier_id.to_string(),
        supplier_name: identity.supplier_name,
        purchase_type: order.purchase_type,
        payment_term_code: order.payment_term_code.clone(),
        fulfillment_responsibility: order.fulfillment_responsibility,
        owner_user_id: identity.owner_user_id,
        owner_name: identity.owner_name,
        target_warehouse_id: order.target_warehouse_id.as_ref().map(ToString::to_string),
        target_warehouse_name: None,
        payment_progress: relations.payment_progress,
        invoice_progress: order.invoice_progress,
        fulfillment_progress: order.fulfillment_progress,
        current_submission_id: order.current_submission_id.clone(),
        current_revision_id: order.stable.current_revision_id.clone(),
        revision_no: relations.revision_no,
        content_source: content.source,
        lines: content.lines,
        line_return_quantities: Vec::new(),
        source_sales_order,
        source_update: None,
        pending_direct_return_numbers: Vec::new(),
        delivery: None,
        totals: content.totals,
        allocations: relations.allocations,
        api_executions: Vec::new(),
        fulfillment_quantities: Vec::new(),
        api_execution_funds: None,
        changes: relations.changes,
        payable_summary: relations.payable_summary,
        return_refund_records: relations.return_refund_records,
        approval,
        created_at: order.base.created_at,
    }
}

// 补齐采购中心详情的展示名称时，已授权采购详情只解析其关联目标仓的名称。
async fn target_warehouse_name(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let Some(id) = &order.target_warehouse_id else {
        return Ok(None);
    };
    let Some(warehouse) = db.warehouses().find_by_id(id.as_ref(), executor).await? else {
        return Ok(None);
    };
    let Some(revision_id) = warehouse.stable.current_revision_id else {
        return Ok(None);
    };
    Ok(db.warehouse_revisions().find_by_id(&revision_id, executor).await?.map(|revision| revision.name))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::money::Amount;
    use erp_finance::entity::payable::PayableAccountStatus;

    use super::*;
    use crate::purchase_center::repository::PurchasePayableFact;

    #[test]
    fn detail_payment_progress_and_summary_share_current_payable_fact() {
        let amount = |value| Amount::from_str(value).unwrap();
        let facts = PurchaseOrderCenterFacts {
            payable: Some(PurchasePayableFact {
                id: "payable-1".into(),
                status: PayableAccountStatus::PartiallySettled,
                open_total: amount("30"),
                settled_total: amount("30"),
                over_settled_total: Amount::zero(),
                return_refund_available_total: Amount::zero(),
                invoiced_total: Amount::zero(),
                over_invoiced_total: Amount::zero(),
            }),
            ..Default::default()
        };
        let relations = center_relations(facts);
        assert_eq!(relations.payment_progress, ProgressStatus::Partial);
        let summary = relations.payable_summary.unwrap();
        assert_eq!(summary.payable_account_id, "payable-1");
        assert_eq!(summary.paid_allocated_amount, amount("30"));
        assert_eq!(summary.payable_open_amount, amount("30"));

        let relations = center_relations(PurchaseOrderCenterFacts::default());
        assert_eq!(relations.payment_progress, ProgressStatus::None);
        assert!(relations.payable_summary.is_none());
    }

    #[test]
    fn excess_payments_remain_incomplete_in_purchase_detail() {
        let amount = |value| Amount::from_str(value).unwrap();
        let facts = PurchaseOrderCenterFacts {
            payable: Some(PurchasePayableFact {
                id: "payable-2".into(),
                status: PayableAccountStatus::OverSettled,
                open_total: Amount::zero(),
                settled_total: amount("60"),
                over_settled_total: amount("30"),
                return_refund_available_total: amount("25"),
                invoiced_total: amount("40"),
                over_invoiced_total: amount("10"),
            }),
            ..Default::default()
        };

        let relations = center_relations(facts);
        assert_eq!(relations.payment_progress, ProgressStatus::Partial);
        let summary = relations.payable_summary.unwrap();
        assert_eq!(summary.payable_open_amount, Amount::zero());
        assert_eq!(summary.over_settled_total, amount("30"));
        assert_eq!(summary.return_refund_available_total, amount("25"));
        assert_eq!(summary.over_invoiced_total, amount("10"));
    }

    #[test]
    fn detail_relations_forward_return_refund_records() {
        let record = PurchaseReturnRefundRecordView {
            id: "srf-1".into(),
            refund_no: "SRF-1".into(),
            supplier_payment_id: "pay-1".into(),
            amount: Amount::from_str("50.00").unwrap(),
            settlement_mode: "SUPPLIER_CREDIT".into(),
            status: "in_approval".into(),
            created_at: erp_core::common::time::Instant::from_unix_secs(100),
        };
        let facts =
            PurchaseOrderCenterFacts { return_refund_records: vec![record.clone()], ..Default::default() };
        let relations = center_relations(facts);
        assert_eq!(relations.return_refund_records, vec![record]);
    }
}

//! 采购审批对照仅读取精确采购提交及冻结允许的销售版本，不访问当前草稿。

use erp_catalog::repository::catalog::sku_reference_prices;
use erp_core::ids::{PurchaseOrderId, PurchaseOrderSubmissionId, SalesOrderRevisionLineId};
use erp_finance::dto::extra_cost::{SalesExtraCostListView, SalesExtraCostView};
use erp_finance::service::cost::order_costs;
use erp_procurement::entity::purchase_order::{
    FulfillmentResponsibility, PurchaseDeliveryAllocation, PurchaseLineType, PurchaseOrderSubmissionLine,
    PurchaseType,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::service::purchase_order::expense_lines::{ExpenseLine, purchase_expense_facts};
use erp_sales::entity::sales_order::{LineType, SalesOrderGoodsServiceLineRevision, SalesOrderRevisionLine};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_sales::repository::sales_order::revision_lines;
use erp_sales::service::sales_order::prices::{SalesLinePrices, revision_line_prices};
use erp_warehouse::repository::WarehouseExt;
use erp_workflow::entity::approval_integration::display_snapshot::ApprovalRelatedSalesSnapshot;
use erp_workflow::service::approval::execution::runtime_service::ApprovalMaterialsView;
use mongodb::Database;
use persistence_core::Executor;
use serde::Serialize;

use crate::Result;

/// 本次采购提交行，以及通过精确行关系证明的客户销售需求。
#[derive(Debug, Serialize)]
pub struct ApprovalPurchaseLine {
    pub id: String,
    pub line_no: u32,
    pub title: String,
    pub specification: Option<String>,
    pub quantity: Option<String>,
    pub unit: Option<String>,
    pub unit_cost_gross: Option<String>,
    pub gross_amount: String,
    pub net_amount: String,
    pub tax_amount: String,
    pub expected_delivery_date: Option<String>,
    /// 本次不可变提交的进项税率与实际承担的收货安排。
    pub input_tax_rate: Option<String>,
    pub delivery_allocations: Vec<PurchaseDeliveryAllocation>,
    pub source: Option<ApprovalPurchaseSourceLine>,
}

/// 采购审批提交时的履约方式及入仓目标仓库信息。
#[derive(Debug, Serialize)]
pub struct ApprovalPurchaseFulfillment {
    pub responsibility: FulfillmentResponsibility,
    pub target_warehouse_name: Option<String>,
}

/// 费用采购单审批时来源销售单的附加费用合计（含本单之外已生效的费用）。
#[derive(Debug, Serialize)]
pub struct ApprovalExtraCostSummary {
    pub sales_order_id: String,
    pub occurred_gross_total: String,
    pub pending_gross_total: String,
}

// 读取本次采购审批提交的履约责任与目标仓库名称，便于区分入仓与供应商直发。
pub async fn purchase_fulfillment(
    db: &Database,
    materials: &ApprovalMaterialsView,
    executor: &mut dyn Executor,
) -> Result<Option<ApprovalPurchaseFulfillment>> {
    let submission = db
        .purchase_order_submissions()
        .find_by_order_and_submission_no(
            &PurchaseOrderId::new(&materials.document_id),
            &format!("SUB-{:06}", materials.subject_version),
            executor,
        )
        .await?;
    let order = db.purchase_orders().find_by_id(&materials.document_id, executor).await?;
    let responsibility = submission
        .as_ref()
        .map(|item| item.fulfillment_responsibility)
        .or_else(|| order.as_ref().map(|item| item.fulfillment_responsibility));
    let Some(responsibility) = responsibility else {
        return Ok(None);
    };

    let target_warehouse_name = if responsibility == FulfillmentResponsibility::Warehouse {
        match order.as_ref().and_then(|item| item.target_warehouse_id.as_ref()) {
            Some(warehouse_id) => {
                if let Some(warehouse) = db.warehouses().find_by_id(warehouse_id.as_ref(), executor).await? {
                    match warehouse.stable.current_revision_id {
                        Some(revision_id) => db
                            .warehouse_revisions()
                            .find_by_id(&revision_id, executor)
                            .await?
                            .map(|revision| revision.name),
                        None => None,
                    }
                } else {
                    None
                }
            },
            None => None,
        }
    } else {
        None
    };

    Ok(Some(ApprovalPurchaseFulfillment { responsibility, target_warehouse_name }))
}

// 生成采购审批材料视图时，费用采购单审批资料附带来源销售单已有附加费用合计；其他采购单返回空。
//
// 调用参数：
// * `materials` - 已授权的审批资料
// * `executor` - 原审批授权快照。
//
// 费用采购单返回来源销售单的附加费用合计。
pub async fn extra_cost_summary(
    db: &Database,
    materials: &ApprovalMaterialsView,
    executor: &mut dyn Executor,
) -> Result<Option<ApprovalExtraCostSummary>> {
    let Some(order) = db.purchase_orders().find_by_id(&materials.document_id, executor).await? else {
        return Ok(None);
    };
    if order.purchase_type != PurchaseType::Expense {
        return Ok(None);
    }

    let sales_order_id = order.sales_order_id.to_string();
    let (entries, allocations) = order_costs(db, &sales_order_id, executor).await?;
    let items = SalesExtraCostView::registrations(&entries, &allocations);
    let facts = purchase_expense_facts(db, std::slice::from_ref(&sales_order_id), executor).await?;
    let SalesExtraCostListView { mut occurred_gross_total, mut pending_gross_total, .. } =
        SalesExtraCostListView::from_items(items);
    for (_, line) in facts.active_lines() {
        match line {
            ExpenseLine::Occurred(row) => {
                occurred_gross_total = occurred_gross_total.checked_add(row.gross_amount)
            },
            ExpenseLine::Pending(row) => {
                pending_gross_total = pending_gross_total.checked_add(row.gross_amount)
            },
        }
    }
    Ok(Some(ApprovalExtraCostSummary {
        sales_order_id,
        occurred_gross_total: occurred_gross_total.to_string(),
        pending_gross_total: pending_gross_total.to_string(),
    }))
}

/// 已冻结允许版本中的销售行；金额与数量保持十进制字符串。
#[derive(Debug, Serialize)]
pub struct ApprovalPurchaseSourceLine {
    pub sales_prices: Option<SalesLinePrices>,
    pub revision_id: String,
    pub title: String,
    pub specification: Option<String>,
    pub quantity: String,
    pub unit: String,
    pub unit_price_gross: String,
    /// 销售填写的采购供给价（含税单价）；未填写为空。
    pub procurement_supply_price_gross: Option<String>,
    pub fulfillment_due_at: i64,
}

// 处理采购审批材料时，已授权资料的精确采购提交对照；历史未冻结来源时不回填。
//
// 调用参数：
// 数据库、已经通过审批实例读取授权的资料及原快照执行器。
//
// 全部采购提交行；没有冻结销售来源的历史资料返回空值。
//
// 提交、总行数、销售版本或稳定销售行不匹配时拒绝读取。
pub async fn purchase_lines(
    db: &Database,
    materials: &ApprovalMaterialsView,
    executor: &mut dyn Executor,
) -> Result<Option<Vec<ApprovalPurchaseLine>>> {
    if materials.display.source_sales.is_empty() {
        return Ok(None);
    }

    let submission = db
        .purchase_order_submissions()
        .find_by_order_and_submission_no(
            &PurchaseOrderId::new(&materials.document_id),
            &format!("SUB-{:06}", materials.subject_version),
            executor,
        )
        .await?
        .ok_or_else(crate::errors::approval_purchase_submission_missing)?;
    let lines = db
        .purchase_order()
        .list_submission_lines(&PurchaseOrderSubmissionId::new(&submission.base.id), executor)
        .await?;
    validate_submission(
        materials,
        submission.purchase_order_id.as_ref(),
        submission.formal_sequence(),
        lines.len(),
    )?;

    let ids = lines
        .iter()
        .filter_map(|line| line.sales_order_revision_line_id.as_ref().map(ToString::to_string))
        .collect::<Vec<_>>();
    let sources = revision_lines(db, &ids, executor).await?;
    validate_revisions(db, &materials.display.source_sales, executor).await?;
    let goods = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(
            &ids.iter().map(SalesOrderRevisionLineId::new).collect::<Vec<_>>(),
            executor,
        )
        .await?;

    let mut views = lines
        .iter()
        .map(|line| comparison_line(line, &materials.display.source_sales, &sources, &goods))
        .collect::<Result<Vec<_>>>()?;

    let source_prices = revision_line_prices(db, &ids, executor).await?;
    let references = sku_reference_prices(db, &source_prices.sku_revision_ids(), executor).await?;
    let prices = source_prices.with_reference_prices(&references)?;
    for (view, line) in views.iter_mut().zip(&lines) {
        if let Some(source) = &mut view.source {
            source.sales_prices =
                line.sales_order_revision_line_id.as_ref().and_then(|id| prices.get(id.as_ref())).cloned();
        }
    }
    Ok(Some(views))
}

fn validate_submission(
    materials: &ApprovalMaterialsView,
    order_id: &str,
    version: Option<u32>,
    count: usize,
) -> Result<()> {
    let source = &materials.display.source;
    let expected = u32::try_from(source.lines.len()).ok().and_then(|n| n.checked_add(source.more_count));
    if materials.document_type != "purchase_order"
        || materials.document_id != order_id
        || materials.display.root_document_id != order_id
        || version != Some(materials.subject_version)
        || expected != u32::try_from(count).ok()
    {
        return Err(crate::errors::purchase_submission_approval_mismatch());
    }
    Ok(())
}

async fn validate_revisions(
    db: &Database,
    allowed: &[ApprovalRelatedSalesSnapshot],
    executor: &mut dyn Executor,
) -> Result<()> {
    let ids = allowed.iter().map(|source| source.revision_id.clone()).collect::<Vec<_>>();
    let revisions = db.sales_order_revisions().find_revisions_by_ids(&ids, executor).await?;
    if revisions.len() != allowed.len()
        || allowed.iter().any(|source| {
            !revisions.iter().any(|revision| {
                revision.base.id == source.revision_id
                    && revision.sales_order_id.as_ref() == source.document_id
                    && revision.revision.revision_no == source.revision_no
            })
        })
    {
        return Err(crate::errors::purchase_sales_revision_snapshot_mismatch());
    }
    Ok(())
}

// 从不可变采购行生成主行与补充信息，并校验冻结销售来源。
fn comparison_line(
    line: &PurchaseOrderSubmissionLine,
    allowed: &[ApprovalRelatedSalesSnapshot],
    sources: &[SalesOrderRevisionLine],
    goods: &[SalesOrderGoodsServiceLineRevision],
) -> Result<ApprovalPurchaseLine> {
    Ok(ApprovalPurchaseLine {
        id: line.base.id.clone(),
        line_no: line.line_no,
        title: line.product_name_snapshot.clone().unwrap_or_else(|| match &line.expense {
            Some(expense) => format!("{}：{}", expense.category.label(), expense.description),
            None if line.line_type == PurchaseLineType::LogisticsFee => "费用".into(),
            None => "未记录商品名称".into(),
        }),
        specification: line.specification_snapshot.clone(),
        quantity: line.quantity.as_ref().map(|value| value.to_decimal().to_string()),
        unit: line.base_unit_code.clone(),
        unit_cost_gross: line.unit_cost_gross.as_ref().map(|value| value.to_decimal().to_string()),
        gross_amount: line.gross_amount.to_string(),
        net_amount: line.net_amount.to_string(),
        tax_amount: line.tax_amount.to_string(),
        expected_delivery_date: line.expected_delivery_date.map(|date| date.to_string()),
        input_tax_rate: line.input_tax_rate.map(|rate| rate.to_decimal().to_string()),
        delivery_allocations: line.delivery_allocations.clone(),
        source: source_line(line, allowed, sources, goods)?,
    })
}

fn source_line(
    line: &PurchaseOrderSubmissionLine,
    allowed: &[ApprovalRelatedSalesSnapshot],
    sources: &[SalesOrderRevisionLine],
    goods: &[SalesOrderGoodsServiceLineRevision],
) -> Result<Option<ApprovalPurchaseSourceLine>> {
    if line.line_type == PurchaseLineType::LogisticsFee {
        return Ok(None);
    }

    let source = line
        .sales_order_revision_line_id
        .as_ref()
        .and_then(|id| sources.iter().find(|source| source.base.id == id.as_ref()))
        .filter(|source| {
            source.line_type == LineType::GoodsService
                && Some(&source.sales_order_line_id) == line.sales_order_line_id.as_ref()
                && allowed
                    .iter()
                    .any(|allowed| allowed.revision_id == source.sales_order_revision_id.as_ref())
        })
        .ok_or_else(crate::errors::purchase_submission_frozen_source_line_mismatch)?;
    let goods = goods
        .iter()
        .find(|goods| goods.revision_line_id.as_ref() == source.base.id)
        .ok_or_else(crate::errors::source_sales_line_price_missing)?;

    Ok(Some(ApprovalPurchaseSourceLine {
        sales_prices: None,
        revision_id: source.sales_order_revision_id.to_string(),
        title: source.item_name_snapshot.clone(),
        specification: source.spec_snapshot.clone(),
        quantity: goods.quantity.to_decimal().to_string(),
        unit: goods.base_unit_code.clone(),
        unit_price_gross: goods.unit_price_gross.to_decimal().to_string(),
        procurement_supply_price_gross: goods
            .procurement_supply_price_gross
            .map(|price| price.to_decimal().to_string()),
        fulfillment_due_at: goods.fulfillment_due_at.unix_secs(),
    }))
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::{
        ProcurementConfirmationLineId, PurchaseOrderSubmissionLineId, SalesOrderGoodsServiceLineRevisionId,
        SalesOrderLineId, SalesOrderRevisionId, SkuId, SkuRevisionId,
    };
    use erp_core::region::RegionCode;
    use erp_procurement::entity::purchase_order::PurchaseOrderSubmissionLineData;
    use erp_sales::entity::sales_order::{
        SalesOrderGoodsServiceLineRevisionData, SalesOrderRevisionLineData,
    };
    use erp_workflow::entity::approval_integration::display_snapshot::{
        ApprovalBriefLine, ApprovalBriefSource, ApprovalDisplaySnapshot,
    };

    use super::*;
    fn sales_line() -> SalesOrderRevisionLine {
        SalesOrderRevisionLine::new(
            SalesOrderRevisionLineId::new("source-line"),
            SalesOrderRevisionLineData {
                sales_order_revision_id: SalesOrderRevisionId::new("revision-1"),
                sales_order_line_id: SalesOrderLineId::new("stable-line"),
                line_no: 1,
                line_type: LineType::GoodsService,
                gross_amount: "40".parse().unwrap(),
                net_amount: "40".parse().unwrap(),
                tax_amount: "0".parse().unwrap(),
                sales_tax_rate: "0".parse().unwrap(),
                item_name_snapshot: "礼盒".into(),
                spec_snapshot: None,
                unit_snapshot: Some("盒".into()),
            },
        )
        .unwrap()
    }

    fn purchase_line() -> PurchaseOrderSubmissionLine {
        PurchaseOrderSubmissionLine::new(
            PurchaseOrderSubmissionLineId::new("purchase-line"),
            PurchaseOrderSubmissionLineData {
                purchase_order_submission_id: PurchaseOrderSubmissionId::new("purchase-submission"),
                line_no: 1,
                line_type: PurchaseLineType::ItemService,
                procurement_confirmation_line_id: Some(ProcurementConfirmationLineId::new("confirmation")),
                sku_id: Some(SkuId::new("sku")),
                sku_revision_id: Some(SkuRevisionId::new("sku-revision")),
                supplier_offering_source: None,
                delivery_allocations: Vec::new(),
                product_name_snapshot: Some("礼盒".into()),
                specification_snapshot: Some("标准装".into()),
                quantity: Some("2".parse().unwrap()),
                base_unit_code: Some("盒".into()),
                unit_cost_gross: Some("15".parse().unwrap()),
                gross_amount: "30".parse().unwrap(),
                net_amount: "30".parse().unwrap(),
                tax_amount: "0".parse().unwrap(),
                input_tax_rate: Some("0".parse().unwrap()),
                expected_delivery_date: None,
                sales_order_line_id: Some(SalesOrderLineId::new("stable-line")),
                sales_order_revision_line_id: Some(SalesOrderRevisionLineId::new("source-line")),
                sales_order_submission_line_id: None,
                allocated_quantity: Some("2".parse().unwrap()),
                expense: None,
            },
        )
        .unwrap()
    }

    fn goods() -> SalesOrderGoodsServiceLineRevision {
        SalesOrderGoodsServiceLineRevision::new(
            SalesOrderGoodsServiceLineRevisionId::new("goods"),
            SalesOrderGoodsServiceLineRevisionData {
                revision_line_id: SalesOrderRevisionLineId::new("source-line"),
                sku_id: SkuId::new("sku"),
                sku_revision_id: SkuRevisionId::new("sku-revision"),
                welfare_scenario: None,
                procurement_supply_price_gross: None,
                procurement_price_basis: None,
                fulfillment_due_at: Instant::from_unix_secs(1_800_000_000),
                quantity: "2".parse().unwrap(),
                base_unit_code: "盒".into(),
                unit_price_gross: "20".parse().unwrap(),
                pricing_mode: Default::default(),
                delivery_allocations: Vec::new(),
            },
        )
        .unwrap()
    }

    fn allowed() -> Vec<ApprovalRelatedSalesSnapshot> {
        vec![ApprovalRelatedSalesSnapshot {
            document_id: "sales-1".into(),
            document_no: "XS-1".into(),
            revision_id: "revision-1".into(),
            revision_no: 1,
            source: ApprovalBriefSource::default(),
        }]
    }

    #[test]
    fn comparison_uses_exact_line_prices_and_preserves_partial_quantity() {
        let mut sales = goods();
        sales.quantity = "10".parse().unwrap();
        let view = comparison_line(&purchase_line(), &allowed(), &[sales_line()], &[sales]).unwrap();
        assert_eq!(view.quantity.as_deref(), Some("2"));
        assert_eq!(view.unit_cost_gross.as_deref(), Some("15"));

        let source = view.source.unwrap();
        assert_eq!(source.quantity, "10");
        assert_eq!(source.unit_price_gross, "20");
        assert!(source.procurement_supply_price_gross.is_none());
        assert_eq!(source.fulfillment_due_at, 1_800_000_000);
    }

    // 验证采购审批材料：销售填写的采购供给价随来源行进入采购审批对照，不改变采购单价。
    #[test]
    fn comparison_exposes_sales_procurement_supply_price() {
        let mut sales = goods();
        sales.procurement_supply_price_gross = Some("12.5".parse().unwrap());
        let view = comparison_line(&purchase_line(), &allowed(), &[sales_line()], &[sales]).unwrap();
        assert_eq!(view.unit_cost_gross.as_deref(), Some("15"));
        assert_eq!(view.source.unwrap().procurement_supply_price_gross.as_deref(), Some("12.5"));
    }

    #[test]
    fn supplementary_fields_preserve_frozen_addresses_and_zero_tax() {
        let mut line = purchase_line();
        line.delivery_allocations = vec![
            PurchaseDeliveryAllocation {
                recipient: "收货人甲".into(),
                phone: "13800000001".into(),
                region_code: RegionCode::parse("310115").unwrap(),
                region_name: "上海市浦东新区".into(),
                address: "测试路1号".into(),
                quantity: "0.5".parse().unwrap(),
            },
            PurchaseDeliveryAllocation {
                recipient: "收货人乙".into(),
                phone: "13800000002".into(),
                region_code: RegionCode::parse("310115").unwrap(),
                region_name: "上海市浦东新区".into(),
                address: "测试路2号".into(),
                quantity: "1.5".parse().unwrap(),
            },
        ];

        let view = comparison_line(&line, &allowed(), &[sales_line()], &[goods()]).unwrap();
        assert_eq!(view.input_tax_rate.as_deref(), Some("0"));
        assert_eq!(view.delivery_allocations, line.delivery_allocations);

        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["delivery_allocations"][0]["quantity"], "0.5");
        assert_eq!(json["delivery_allocations"][1]["address"], "测试路2号");

        line.input_tax_rate = None;
        line.delivery_allocations.clear();
        let legacy = comparison_line(&line, &allowed(), &[sales_line()], &[goods()]).unwrap();
        assert!(legacy.input_tax_rate.is_none());
        assert!(legacy.delivery_allocations.is_empty());
    }

    #[test]
    fn missing_or_unfrozen_revision_and_wrong_stable_line_fail_closed() {
        let purchase = purchase_line();
        assert!(comparison_line(&purchase, &[], &[sales_line()], &[goods()]).is_err());
        assert!(comparison_line(&purchase, &allowed(), &[], &[goods()]).is_err());
        assert!(comparison_line(&purchase, &allowed(), &[sales_line()], &[]).is_err());

        let mut source = sales_line();
        source.sales_order_line_id = SalesOrderLineId::new("other-line");
        assert!(comparison_line(&purchase, &allowed(), &[source], &[goods()]).is_err());

        let mut source = sales_line();
        source.sales_order_revision_id = SalesOrderRevisionId::new("later-version");
        assert!(comparison_line(&purchase, &allowed(), &[source], &[goods()]).is_err());
    }

    #[test]
    fn logistics_fee_does_not_invent_sales_price() {
        let mut purchase = purchase_line();
        purchase.line_type = PurchaseLineType::LogisticsFee;
        purchase.quantity = None;
        purchase.unit_cost_gross = None;
        purchase.product_name_snapshot = None;

        let view = comparison_line(&purchase, &allowed(), &[], &[]).unwrap();
        assert!(view.source.is_none());
        assert!(view.unit_cost_gross.is_none());
        assert_eq!(view.title, "费用");

        purchase.expense = Some(
            erp_procurement::entity::purchase_order::PurchaseExpenseDetail::new(
                "exp-1".into(),
                erp_procurement::entity::purchase_order::PurchaseExpenseCategory::Logistics,
                "第三方物流".into(),
                None,
            )
            .unwrap(),
        );
        let view = comparison_line(&purchase, &allowed(), &[], &[]).unwrap();
        assert_eq!(view.title, "物流：第三方物流");
        assert_eq!(view.gross_amount, purchase.gross_amount.to_string());
    }

    #[test]
    fn submission_requires_exact_order_version_and_complete_line_count() {
        let mut display = ApprovalDisplaySnapshot::new("purchase-order".into());
        display.source.lines =
            vec![ApprovalBriefLine { title: "礼盒".into(), quantity: None, due_label: None }];
        display.source.more_count = 2;
        let mut materials = ApprovalMaterialsView {
            document_no: "PO-1".into(),
            document_type: "purchase_order".into(),
            document_id: "purchase-order".into(),
            subject_version: 1,
            display,
            attachments: vec![],
        };

        assert!(validate_submission(&materials, "purchase-order", Some(1), 3).is_ok());
        assert!(validate_submission(&materials, "other-order", Some(1), 3).is_err());
        assert!(validate_submission(&materials, "purchase-order", Some(2), 3).is_err());
        assert!(validate_submission(&materials, "purchase-order", None, 3).is_err());
        assert!(validate_submission(&materials, "purchase-order", Some(1), 1).is_err());

        materials.display.root_document_id = "other-order".into();
        assert!(validate_submission(&materials, "purchase-order", Some(1), 3).is_err());
    }
}

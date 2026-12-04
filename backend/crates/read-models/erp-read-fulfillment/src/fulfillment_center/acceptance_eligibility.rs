use std::collections::HashMap;
use std::str::FromStr;

use erp_core::ids::{DeliveryId, PurchaseOrderId, SalesOrderId, SalesOrderLineId, SalesOrderRevisionLineId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{
    AcceptanceFactEligibility, AcceptanceFulfillmentAllocation, AcceptanceLineEligibility, Delivery,
    DeliveryLine, DeliveryTrackingEntry, ElectronicDelivery, FulfillmentFactType, ServiceFulfillment,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use persistence_core::{Executor, NoTransaction};

use super::FulfillmentReadService;
use super::dto::{AcceptanceEligibilityView, AcceptanceSalesLineGroupView, EligibleFulfillmentFactView};
use super::purchase_source::{
    FulfillmentPurchaseSource, PurchaseSourceSummary, load_purchase_source_summaries,
    resolve_lines_purchase_sources,
};
use super::repository::{apply_to_acceptance, load_for_sales_order};
use crate::{Error, Result};

impl FulfillmentReadService {
    /// 读取客户验收工作台（W06：销售行 + 可验收事实 + 验收历史）。
    ///
    /// 客户验收签署为 `NO_APPROVAL`：工作台只计算可验收事实，不得查询审批
    /// 定义、不得展示或创建审批任务。
    ///
    /// 可验收数量守恒：`eligible = 净成功履约数量 − 净已验收分配（APPLY −
    /// REVERSE）`，全部由服务端计算（§8.2 第 5 条）。
    ///
    /// # 参数
    /// * `sales_order_id` - 销售单
    ///
    /// # 返回
    /// 返回验收工作台视图。
    ///
    /// # 错误
    /// * `NotFound` - 销售单或其生效版本不存在
    /// * `RepositoryError` - 数据库查询失败
    #[tracing::instrument(
        name = "fulfillment.acceptance_eligibility",
        skip_all,
        fields(layer = "service", domain = "fulfillment", operation = "acceptance_eligibility")
    )]
    pub async fn acceptance_eligibility(&self, sales_order_id: &str) -> Result<AcceptanceEligibilityView> {
        self.load_acceptance_eligibility(sales_order_id, &mut NoTransaction).await
    }

    // 读取客户验收工作台时，沿用调用方授权事务读取剩余验收事实。
    //
    // 调用参数：
    // * `sales_order_id` - 销售单身份
    //
    // 返回销售行分组与验收历史。
    //
    // 销售单不存在、没有生效版本或生效版本不存在时返回 `NotFound`。销售、履约仓储读取失败，或行资格投影失败时返回对应错误。
    pub(super) async fn load_acceptance_eligibility(
        &self,
        sales_order_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<AcceptanceEligibilityView> {
        let so_id = SalesOrderId::new(sales_order_id.to_string());
        let so = self
            .db
            .sales_orders()
            .find_by_id(sales_order_id, executor)
            .await?
            .ok_or_else(erp_sales::query_errors::sales_order_not_found)?;

        let revision_id = so
            .stable
            .current_revision_id
            .clone()
            .ok_or_else(crate::errors::sales_order_has_no_effective_revision)?;
        let revision = self
            .db
            .sales_order_revisions()
            .find_by_id(&revision_id, executor)
            .await?
            .ok_or_else(crate::errors::sales_effective_revision_not_found)?;
        let revision_lines = self
            .db
            .sales_order_revision_lines()
            .list_lines_by_revision(&revision.base.id.clone().into(), executor)
            .await?;
        let revision_line_ids: Vec<SalesOrderRevisionLineId> =
            revision_lines.iter().map(|line| line.base.id.clone().into()).collect();
        let goods_service_lines = self
            .db
            .sales_order_goods_service_line_revisions()
            .list_by_revision_line_ids(&revision_line_ids, executor)
            .await?;

        let deliveries = self.db.fulfillment().list_acceptance_eligible_deliveries(&so_id, executor).await?;
        let delivery_ids: Vec<DeliveryId> =
            deliveries.iter().map(|delivery| delivery.base.id.clone().into()).collect();
        let delivery_lines =
            self.db.fulfillment().delivery_lines_by_delivery_ids(&delivery_ids, executor).await?;
        let sales_order_line_ids = so_line_ids(&revision_lines);
        let electronic = self
            .db
            .fulfillment()
            .list_confirmed_electronic_deliveries(&sales_order_line_ids, executor)
            .await?;
        let service = self
            .db
            .fulfillment()
            .list_confirmed_service_fulfillments(&sales_order_line_ids, executor)
            .await?
            .into_iter()
            .filter(ServiceFulfillment::is_acceptance_eligible)
            .collect::<Vec<_>>();

        let delivery_fact_ids: Vec<String> = delivery_lines.iter().map(|line| line.base.id.clone()).collect();
        let electronic_fact_ids: Vec<String> =
            electronic.iter().map(|record| record.base.id.clone()).collect();
        let service_fact_ids: Vec<String> = service.iter().map(|record| record.base.id.clone()).collect();
        let delivery_allocations = self
            .db
            .fulfillment()
            .allocations_by_fulfillment_fact(FulfillmentFactType::Delivery, &delivery_fact_ids, executor)
            .await?;
        let electronic_allocations = self
            .db
            .fulfillment()
            .allocations_by_fulfillment_fact(
                FulfillmentFactType::ElectronicDelivery,
                &electronic_fact_ids,
                executor,
            )
            .await?;
        let service_allocations = self
            .db
            .fulfillment()
            .allocations_by_fulfillment_fact(
                FulfillmentFactType::ServiceFulfillment,
                &service_fact_ids,
                executor,
            )
            .await?;

        let history = self.db.fulfillment().list_customer_acceptance_history(&so_id, executor).await?;
        let returned = load_for_sales_order(&self.db, &so_id, executor).await?;

        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &electronic,
            service: &service,
            delivery_allocations: &delivery_allocations,
            electronic_allocations: &electronic_allocations,
            service_allocations: &service_allocations,
            exception_released_by_fact: &returned.released_before_acceptance,
        };
        let mut lines = build_line_eligibilities(&sources)?;
        apply_to_acceptance(&returned, &mut lines)?;
        let mut groups = build_eligibility_views(&sources, &lines);
        enrich_purchase_sources(&self.db, &sources, &mut groups, executor).await?;
        for fact in groups.iter_mut().flat_map(|group| &mut group.fulfillment_facts) {
            let reserved = returned
                .reserved_after_acceptance
                .get(&fact.fulfillment_line_id)
                .map(|quantity| quantity.to_decimal())
                .unwrap_or_default();
            let remaining = (fact.net_accepted_allocated_quantity.to_decimal() - reserved)
                .max(rust_decimal::Decimal::ZERO);
            fact.returnable_quantity = Some(Quantity::try_from(remaining)?);
        }
        Ok(AcceptanceEligibilityView {
            sales_order_id: so_id.to_string(),
            sales_lines: groups,
            history: history.into_iter().map(Into::into).collect(),
        })
    }
}

async fn enrich_purchase_sources(
    db: &mongodb::Database,
    sources: &EligibilityGroupSources<'_>,
    groups: &mut [AcceptanceSalesLineGroupView],
    executor: &mut dyn Executor,
) -> Result<()> {
    let delivery_by_id: HashMap<_, _> =
        sources.deliveries.iter().map(|delivery| (delivery.base.id.as_str(), delivery)).collect();
    let mut facts = HashMap::<_, HashMap<_, _>>::new();
    for line in sources.delivery_lines {
        if let Some(delivery) = delivery_by_id.get(line.delivery_id.as_ref()) {
            facts
                .entry(FulfillmentFactType::Delivery)
                .or_default()
                .insert(line.base.id.as_str(), FulfillmentPurchaseSource::delivery(delivery, line));
        }
    }
    for fact in sources.electronic {
        facts.entry(FulfillmentFactType::ElectronicDelivery).or_default().insert(
            fact.base.id.as_str(),
            FulfillmentPurchaseSource::PurchaseOrder(fact.purchase_order_id.clone()),
        );
    }
    for fact in sources.service {
        facts.entry(FulfillmentFactType::ServiceFulfillment).or_default().insert(
            fact.base.id.as_str(),
            FulfillmentPurchaseSource::PurchaseOrder(fact.purchase_order_id.clone()),
        );
    }
    let mut views = Vec::new();
    let mut references = Vec::new();
    for view in groups.iter_mut().flat_map(|group| &mut group.fulfillment_facts) {
        let reference = facts
            .get_mut(&view.fulfillment_fact_type)
            .and_then(|by_id| by_id.remove(view.fulfillment_line_id.as_str()))
            .ok_or_else(crate::errors::acceptance_source_record_missing)?;
        references.push(reference);
        views.push(view);
    }
    let resolved = resolve_lines_purchase_sources(db, &references, executor).await?;
    let summaries = load_purchase_source_summaries(db, resolved.orders, executor).await?;
    apply_resolved_purchase_sources(&mut views, resolved.line_sources, &summaries)
}

fn apply_resolved_purchase_sources(
    views: &mut [&mut EligibleFulfillmentFactView],
    line_sources: Vec<Result<Option<PurchaseOrderId>>>,
    summaries: &HashMap<String, PurchaseSourceSummary>,
) -> Result<()> {
    for (view, source) in views.iter_mut().zip(line_sources) {
        match source {
            Ok(Some(id)) => {
                if let Some(summary) = summaries.get(id.as_ref()) {
                    view.source_purchase_order_no = Some(summary.purchase_order_no.clone());
                    view.source_supplier_name = summary.supplier_name.clone();
                    view.source_procurement_owner_user_id = summary.owner_user_id.clone();
                    view.source_procurement_owner_name = summary.owner_name.clone();
                }
                view.source_purchase_order_id = Some(id.to_string());
            },
            Ok(None) => {},
            Err(Error::BusinessLogicError(reason)) => view.source_purchase_resolution_error = Some(reason),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

// 定位客户验收工作台关联时，取当前生效版本行涉及的销售稳定明细 ID 集合。
//
// 调用参数：
// * `revision_lines` - 销售版本公共行
pub(crate) fn so_line_ids(
    revision_lines: &[erp_sales::entity::sales_order::SalesOrderRevisionLine],
) -> Vec<SalesOrderLineId> {
    revision_lines.iter().map(|line| line.sales_order_line_id.clone()).collect()
}

/// 验收工作台分组的销售行、履约事实与分配集合。
///
/// # 用途
/// 将构建分组所需的版本行、履约集合与分配一次性传入。
///
/// # 参数
/// 无
///
/// # 返回
/// 无
///
/// # 错误
/// 无
///
/// # 关键业务约束
/// 事实/分配由数据模型 §6.7 固定为三类来源，字段不可压缩。
pub(crate) struct EligibilityGroupSources<'a> {
    /// 销售版本公共行。
    pub(crate) revision_lines: &'a [erp_sales::entity::sales_order::SalesOrderRevisionLine],
    /// 实物及服务行（数量/单位）。
    pub(crate) goods_service_lines:
        &'a [erp_sales::entity::sales_order::SalesOrderGoodsServiceLineRevision],
    /// 有效发货单。
    pub(crate) deliveries: &'a [Delivery],
    /// 发货行。
    pub(crate) delivery_lines: &'a [DeliveryLine],
    /// 已确认电子交付。
    pub(crate) electronic: &'a [ElectronicDelivery],
    /// 已确认服务履约。
    pub(crate) service: &'a [ServiceFulfillment],
    /// 发货事实的验收分配。
    pub(crate) delivery_allocations: &'a [AcceptanceFulfillmentAllocation],
    /// 电子交付事实的验收分配。
    pub(crate) electronic_allocations: &'a [AcceptanceFulfillmentAllocation],
    /// 服务履约事实的验收分配。
    pub(crate) service_allocations: &'a [AcceptanceFulfillmentAllocation],
    /// 按履约事实行 ID 聚合的未作废异常/退货释放量。
    pub(crate) exception_released_by_fact: &'a HashMap<String, Quantity>,
}

// 生成客户验收工作台视图时，将外域销售实体明确映射为履约消费的最小事实，复用唯一数量规则。
//
// 调用参数：
// * `sources` - 版本行、履约集合与分配
//
// 返回按销售稳定明细组织的行级资格投影。
//
// 下层行资格投影失败时返回对应错误。
pub(crate) fn build_line_eligibilities(
    sources: &EligibilityGroupSources<'_>,
) -> Result<Vec<AcceptanceLineEligibility>> {
    use erp_fulfillment::entity::facts::{AcceptanceSalesLineFact, AcceptanceSalesQuantityFact};
    use erp_fulfillment::service::acceptance_eligibility::{self, EligibilitySources};
    let revision_lines = sources
        .revision_lines
        .iter()
        .map(|line| AcceptanceSalesLineFact {
            id: line.base.id.clone(),
            sales_order_line_id: line.sales_order_line_id.clone(),
        })
        .collect::<Vec<_>>();
    let goods_service_lines = sources
        .goods_service_lines
        .iter()
        .map(|line| AcceptanceSalesQuantityFact {
            revision_line_id: line.revision_line_id.clone(),
            quantity: line.quantity,
        })
        .collect::<Vec<_>>();
    Ok(acceptance_eligibility::build_line_eligibilities_with_exceptions(
        &EligibilitySources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            delivery_lines: sources.delivery_lines,
            electronic: sources.electronic,
            service: sources.service,
            delivery_allocations: sources.delivery_allocations,
            electronic_allocations: sources.electronic_allocations,
            service_allocations: sources.service_allocations,
        },
        sources.exception_released_by_fact,
    )?)
}

// 生成客户验收工作台视图时，把销售行资格投影映射为验收工作台分组视图。
//
// 仅做展示字段映射：数量字段全部取自领域投影，展示字段（行号/品名/单位/
// 单号/时间/物流）按来源事实与版本行组装，分组按行号稳定排序。
//
// 调用参数：
// * `sources` - 版本行、履约集合与分配（展示字段来源）
// * `lines` - 领域行级资格投影
//
// 返回按行号稳定排序的工作台分组视图。
fn build_eligibility_views(
    sources: &EligibilityGroupSources<'_>,
    lines: &[AcceptanceLineEligibility],
) -> Vec<AcceptanceSalesLineGroupView> {
    let mut meta_by_line: HashMap<String, (u32, String, Option<String>)> = HashMap::new();
    for revision_line in sources.revision_lines {
        let goods = sources
            .goods_service_lines
            .iter()
            .find(|goods| goods.revision_line_id.to_string() == revision_line.base.id);
        meta_by_line.insert(
            revision_line.sales_order_line_id.to_string(),
            (
                revision_line.line_no,
                revision_line.item_name_snapshot.clone(),
                goods.map(|goods| goods.base_unit_code.clone()),
            ),
        );
    }

    let mut groups: Vec<AcceptanceSalesLineGroupView> = Vec::with_capacity(lines.len());
    for line in lines {
        let (line_no, item_snapshot, unit_code) =
            meta_by_line.get(&line.sales_order_line_id).cloned().unwrap_or_default();
        let meta = (line_no, item_snapshot.clone(), unit_code.clone());
        let fact_views = line
            .facts
            .iter()
            .filter_map(|fact| {
                if let Some(delivery_line) =
                    sources.delivery_lines.iter().find(|row| row.base.id == fact.fulfillment_line_id)
                {
                    Some(delivery_fact_view(sources, line, delivery_line, fact, &meta))
                } else {
                    non_delivery_fact_view(sources, line, fact, &meta)
                }
            })
            .collect();
        groups.push(AcceptanceSalesLineGroupView {
            sales_order_line_id: line.sales_order_line_id.clone(),
            line_no,
            item_snapshot,
            unit_code,
            required_quantity: line.required_quantity,
            net_accepted_quantity: line.net_accepted_quantity,
            fulfillment_facts: fact_views,
        });
    }
    groups.sort_by_key(|group| group.line_no);
    groups
}

// 生成客户验收工作台视图时，保持事实行身份；同商品发往不同地址时只附上该行包裹。
fn delivery_fact_view(
    sources: &EligibilityGroupSources<'_>,
    acceptance_line: &AcceptanceLineEligibility,
    line: &DeliveryLine,
    fact: &AcceptanceFactEligibility,
    meta: &(u32, String, Option<String>),
) -> EligibleFulfillmentFactView {
    let delivery = sources.deliveries.iter().find(|row| row.base.id == line.delivery_id.as_ref());
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let exception_released_quantity =
        sources.exception_released_by_fact.get(&fact.fulfillment_line_id).copied().unwrap_or(zero);
    let reship_return_case_id =
        delivery.and_then(|row| row.reship_return_case_id.as_ref()).map(ToString::to_string);
    EligibleFulfillmentFactView {
        fulfillment_line_id: fact.fulfillment_line_id.clone(),
        fulfillment_fact_type: FulfillmentFactType::Delivery,
        delivery_type: delivery.map(|row| row.delivery_type),
        source_purchase_order_id: None,
        source_purchase_order_no: None,
        source_supplier_name: None,
        source_procurement_owner_user_id: None,
        source_procurement_owner_name: None,
        source_purchase_resolution_error: None,
        fulfillment_no: delivery.map(|row| row.delivery_no.clone()).unwrap_or_default(),
        sales_order_line_id: line.sales_order_line_id.to_string(),
        line_no: line.line_no,
        item_snapshot: meta.1.clone(),
        unit_code: meta.2.clone(),
        occurred_at: delivery.and_then(|row| row.shipped_at).map(|time| time.unix_secs()).unwrap_or_default(),
        net_successful_quantity: line.quantity,
        net_accepted_allocated_quantity: fact.net_accepted_quantity,
        exception_released_quantity,
        eligible_quantity: acceptance_line.capped_fact_eligible(fact),
        returnable_quantity: None,
        tracking_entries: exact_delivery_tracking(delivery, line),
        delivery_id: Some(line.delivery_id.to_string()),
        is_reship: reship_return_case_id.is_some(),
        reship_return_case_id,
    }
}

// 生成客户验收工作台视图时，电子交付和服务事实保持原资格规则，不附加实体物流。
fn non_delivery_fact_view(
    sources: &EligibilityGroupSources<'_>,
    line: &AcceptanceLineEligibility,
    fact: &AcceptanceFactEligibility,
    meta: &(u32, String, Option<String>),
) -> Option<EligibleFulfillmentFactView> {
    let (kind, number, time, quantity, is_reship, reship_return_case_id) =
        if let Some(record) = sources.electronic.iter().find(|row| row.base.id == fact.fulfillment_line_id) {
            let is_reship = record.fact.reason_code.as_deref() == Some("RESHIP");
            (
                FulfillmentFactType::ElectronicDelivery,
                &record.fulfillment_no,
                record.fact.occurred_at,
                record.quantity,
                is_reship,
                is_reship.then(|| record.fact.source_reference.clone()).flatten(),
            )
        } else {
            let record = sources.service.iter().find(|row| row.base.id == fact.fulfillment_line_id)?;
            let is_reship = record.fact.reason_code.as_deref() == Some("RESHIP");
            (
                FulfillmentFactType::ServiceFulfillment,
                &record.fulfillment_no,
                record.fact.occurred_at,
                record.quantity,
                is_reship,
                is_reship.then(|| record.fact.source_reference.clone()).flatten(),
            )
        };
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let exception_released_quantity =
        sources.exception_released_by_fact.get(&fact.fulfillment_line_id).copied().unwrap_or(zero);
    Some(EligibleFulfillmentFactView {
        fulfillment_line_id: fact.fulfillment_line_id.clone(),
        fulfillment_fact_type: kind,
        delivery_type: None,
        source_purchase_order_id: None,
        source_purchase_order_no: None,
        source_supplier_name: None,
        source_procurement_owner_user_id: None,
        source_procurement_owner_name: None,
        source_purchase_resolution_error: None,
        fulfillment_no: number.clone(),
        sales_order_line_id: line.sales_order_line_id.clone(),
        line_no: meta.0,
        item_snapshot: meta.1.clone(),
        unit_code: meta.2.clone(),
        occurred_at: time.unix_secs(),
        net_successful_quantity: quantity,
        net_accepted_allocated_quantity: fact.net_accepted_quantity,
        exception_released_quantity,
        eligible_quantity: line.capped_fact_eligible(fact),
        returnable_quantity: None,
        tracking_entries: Vec::new(),
        delivery_id: None,
        is_reship,
        reship_return_case_id,
    })
}

// 处理客户验收工作台时，只投影当前销售稳定明细的物流条目，不跨明细推断或去重。
// 新发货事实按真实发货行过滤包裹，旧事实保留已记录的销售行物流。
fn exact_delivery_tracking(delivery: Option<&Delivery>, line: &DeliveryLine) -> Vec<DeliveryTrackingEntry> {
    let Some(delivery) = delivery else {
        return Vec::new();
    };
    let Some(packing) = &delivery.packing else {
        return delivery_tracking_entries(Some(delivery), line.sales_order_line_id.as_ref());
    };
    packing
        .packages
        .iter()
        .filter(|package| package.items.iter().any(|item| item.delivery_line_id == line.base.id))
        .map(|package| DeliveryTrackingEntry {
            sales_order_line_id: line.sales_order_line_id.clone(),
            tracking_no: package.tracking_no.clone(),
            carrier: Some(package.carrier.clone()),
        })
        .collect()
}

fn delivery_tracking_entries(
    delivery: Option<&Delivery>,
    sales_order_line_id: &str,
) -> Vec<DeliveryTrackingEntry> {
    delivery
        .map(|delivery| {
            delivery
                .tracking_entries
                .iter()
                .filter(|entry| entry.sales_order_line_id.as_ref() == sales_order_line_id)
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod acceptance_eligibility_rule_source_tests {
    use std::collections::HashMap;
    use std::str::FromStr;

    use erp_core::common::source::SourceType;
    use erp_core::common::time::Instant;
    use erp_core::ids::{
        AcceptanceFulfillmentAllocationId, CustomerAcceptanceLineId, DeliveryId, DeliveryLineId,
        ElectronicDeliveryId, FileAssetId, PurchaseLineSalesAllocationId, PurchaseOrderId,
        SalesOrderGoodsServiceLineRevisionId, SalesOrderId, SalesOrderLineId, SalesOrderRevisionId,
        SalesOrderRevisionLineId, ServiceFulfillmentId, SkuId, SkuRevisionId, StockReservationId,
        WarehouseId,
    };
    use erp_core::money::{Amount, Quantity, Rate, UnitPrice};
    use erp_fulfillment::entity::facts::AcceptanceFulfillmentProgress as FulfillmentProgress;
    use erp_fulfillment::entity::fulfillment::{
        AcceptanceFulfillmentAllocation, AcceptanceFulfillmentAllocationData, AcceptanceProgress,
        AllocationAction, Delivery, DeliveryData, DeliveryLine, DeliveryLineData, DeliveryState,
        DeliveryTrackingEntry, DeliveryType, ElectronicDelivery, ElectronicDeliveryData,
        ElectronicDeliveryState, FulfillmentFactType, FulfillmentResult, ServiceFulfillment,
        ServiceFulfillmentData, ServiceFulfillmentState,
    };
    use erp_sales::entity::sales_order::{
        LineType, SalesOrderGoodsServiceLineRevision, SalesOrderGoodsServiceLineRevisionData,
        SalesOrderRevisionLine, SalesOrderRevisionLineData,
    };

    use super::{
        EligibilityGroupSources, build_eligibility_views, build_line_eligibilities,
        delivery_tracking_entries, exact_delivery_tracking,
    };

    // 处理客户验收工作台时，生成销售版本公共行（实物服务行）。
    fn revision_line(id: &str, line_no: u32, sales_order_line_id: &str) -> SalesOrderRevisionLine {
        SalesOrderRevisionLine::new(
            SalesOrderRevisionLineId::new(id),
            SalesOrderRevisionLineData {
                sales_order_revision_id: SalesOrderRevisionId::new("rev-1"),
                sales_order_line_id: SalesOrderLineId::new(sales_order_line_id),
                line_no,
                line_type: LineType::GoodsService,
                gross_amount: Amount::from_str("100.00").unwrap(),
                net_amount: Amount::from_str("88.50").unwrap(),
                tax_amount: Amount::from_str("11.50").unwrap(),
                sales_tax_rate: Rate::from_str("0.130000").unwrap(),
                item_name_snapshot: format!("商品-{sales_order_line_id}"),
                spec_snapshot: None,
                unit_snapshot: None,
            },
        )
        .unwrap()
    }

    // 处理客户验收工作台时，生成与公共行一对一的实物服务子行。
    fn goods_line(
        revision_line_id: &str,
        quantity: &str,
        unit_code: &str,
    ) -> SalesOrderGoodsServiceLineRevision {
        SalesOrderGoodsServiceLineRevision::new(
            SalesOrderGoodsServiceLineRevisionId::new(format!("gs-{revision_line_id}")),
            SalesOrderGoodsServiceLineRevisionData {
                pricing_mode: Default::default(),
                delivery_allocations: Vec::new(),
                revision_line_id: SalesOrderRevisionLineId::new(revision_line_id),
                sku_id: SkuId::new("sku-1"),
                sku_revision_id: SkuRevisionId::new("skurev-1"),
                welfare_scenario: None,
                procurement_supply_price_gross: None,
                procurement_price_basis: None,
                fulfillment_due_at: Instant::from_unix_secs(1_800_000_000),
                quantity: Quantity::from_str(quantity).unwrap(),
                base_unit_code: unit_code.to_string(),
                unit_price_gross: UnitPrice::from_str("9.9900").unwrap(),
            },
        )
        .unwrap()
    }

    // 处理客户验收工作台时，生成已发货的仓发发货单。
    fn delivery(id: &str, delivery_no: &str) -> Delivery {
        let mut delivery = Delivery::new(
            DeliveryId::new(id),
            DeliveryData {
                delivery_no: delivery_no.to_string(),
                delivery_type: DeliveryType::WarehouseShip,
                sales_order_id: SalesOrderId::new("so-1"),
                purchase_order_id: None,
                warehouse_id: Some(WarehouseId::new("wh-1")),
                tracking_entries: vec![
                    DeliveryTrackingEntry {
                        sales_order_line_id: SalesOrderLineId::new("so-line-1"),
                        tracking_no: "SF123456".to_string(),
                        carrier: Some("顺丰".to_string()),
                    },
                    DeliveryTrackingEntry {
                        sales_order_line_id: SalesOrderLineId::new("so-line-1"),
                        tracking_no: "LL123456".to_string(),
                        carrier: Some("货拉拉".to_string()),
                    },
                    DeliveryTrackingEntry {
                        sales_order_line_id: SalesOrderLineId::new("so-line-2"),
                        tracking_no: "SF123456".to_string(),
                        carrier: Some("顺丰".to_string()),
                    },
                ],
                address_snapshot_encrypted: None,
                address_snapshot_fingerprint: None,
            },
        )
        .unwrap();
        delivery.status = DeliveryState::Shipped;
        delivery.shipped_at = Some(Instant::from_unix_secs(1_700_100_000));
        delivery
    }

    // 处理客户验收工作台时，生成仓发发货行。
    fn delivery_line(
        id: &str,
        delivery_id: &str,
        line_no: u32,
        sales_order_line_id: &str,
        quantity: &str,
    ) -> DeliveryLine {
        DeliveryLine::new(
            DeliveryLineId::new(id),
            DeliveryLineData {
                delivery_id: DeliveryId::new(delivery_id),
                line_no,
                sales_order_line_id: SalesOrderLineId::new(sales_order_line_id),
                quantity: Quantity::from_str(quantity).unwrap(),
                stock_reservation_id: Some(StockReservationId::new("res-1")),
                purchase_line_sales_allocation_id: None,
            },
            DeliveryType::WarehouseShip,
        )
        .unwrap()
    }

    // 处理客户验收工作台时，生成已确认的电子交付记录。
    fn electronic_delivery(
        id: &str,
        fulfillment_no: &str,
        sales_order_line_id: &str,
        quantity: &str,
    ) -> ElectronicDelivery {
        let mut record = ElectronicDelivery::new(
            ElectronicDeliveryId::new(id),
            ElectronicDeliveryData {
                fulfillment_no: fulfillment_no.to_string(),
                sales_order_line_id: SalesOrderLineId::new(sales_order_line_id),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                purchase_line_sales_allocation_id: PurchaseLineSalesAllocationId::new("pla-1"),
                recipient_snapshot: "ciphertext-recipient".to_string(),
                recipient_snapshot_fingerprint: ElectronicDelivery::recipient_snapshot_fingerprint(
                    "plaintext-recipient",
                    b"test-key",
                ),
                quantity: Quantity::from_str(quantity).unwrap(),
                result: FulfillmentResult::Success,
                evidence_attachment_id: Some(FileAssetId::new("file-1")),
                fact_no: format!("F-{id}"),
                occurred_at: Instant::from_unix_secs(1_700_200_000),
                recorded_at: Instant::from_unix_secs(1_700_200_100),
                recorded_by: "operator-1".to_string(),
                source_type: SourceType::Erp,
                source_reference: None,
                reason_code: None,
                reason_text: None,
            },
        )
        .unwrap();
        record.status = ElectronicDeliveryState::Confirmed;
        record
    }

    // 处理客户验收工作台时，生成已确认的线下服务履约记录。
    fn service_fulfillment(
        id: &str,
        fulfillment_no: &str,
        sales_order_line_id: &str,
        quantity: &str,
        result: FulfillmentResult,
    ) -> ServiceFulfillment {
        let mut record = ServiceFulfillment::new(
            ServiceFulfillmentId::new(id),
            ServiceFulfillmentData {
                fulfillment_no: fulfillment_no.to_string(),
                sales_order_line_id: SalesOrderLineId::new(sales_order_line_id),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                purchase_line_sales_allocation_id: PurchaseLineSalesAllocationId::new("pla-1"),
                recipient_snapshot: "ciphertext-recipient".to_string(),
                recipient_snapshot_fingerprint: ServiceFulfillment::recipient_snapshot_fingerprint(
                    "plaintext-recipient",
                    b"test-key",
                ),
                quantity: Quantity::from_str(quantity).unwrap(),
                result,
                evidence_attachment_id: Some(FileAssetId::new("file-1")),
                service_location_encrypted: "ciphertext-location".to_string(),
                service_location_fingerprint: ServiceFulfillment::service_location_fingerprint(
                    "plaintext-location",
                    b"test-key",
                ),
                service_started_at: Some(Instant::from_unix_secs(1_700_300_000)),
                service_ended_at: Some(Instant::from_unix_secs(1_700_303_600)),
                completion_note: Some("上门安装调试完成".to_string()),
                fact_no: format!("F-{id}"),
                occurred_at: Instant::from_unix_secs(1_700_300_000),
                recorded_at: Instant::from_unix_secs(1_700_300_100),
                recorded_by: "operator-1".to_string(),
                source_type: SourceType::Erp,
                source_reference: None,
                reason_code: None,
                reason_text: None,
            },
        )
        .unwrap();
        record.confirm().unwrap();
        record
    }

    // 组装客户验收工作台时，生成一条 APPLY 验收分配。
    fn apply_allocation(
        fact_type: FulfillmentFactType,
        line_id: &str,
        quantity: &str,
    ) -> AcceptanceFulfillmentAllocation {
        AcceptanceFulfillmentAllocation::new(
            AcceptanceFulfillmentAllocationId::new(format!("allocation-{line_id}-{quantity}")),
            AcceptanceFulfillmentAllocationData {
                customer_acceptance_line_id: CustomerAcceptanceLineId::new("acceptance-line-1"),
                fulfillment_fact_type: fact_type,
                fulfillment_line_id: line_id.to_string(),
                allocation_action: AllocationAction::Apply,
                allocated_quantity: Quantity::from_str(quantity).unwrap(),
                reverses_allocation_id: None,
            },
        )
        .unwrap()
    }

    // 验证客户验收工作台：同号关联多个销售明细时，投影保留每个明细自身的完整条目。
    #[test]
    fn logistics_projection_keeps_shared_package_in_each_sales_line() {
        let delivery = delivery("dlv-1", "DLV-2026-001");
        let first = delivery_tracking_entries(Some(&delivery), "so-line-1");
        let second = delivery_tracking_entries(Some(&delivery), "so-line-2");
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 1);
        assert_eq!(first[0].tracking_no, second[0].tracking_no);
        assert_ne!(first[0].sales_order_line_id, second[0].sales_order_line_id);
        assert_eq!(first[1].carrier.as_deref(), Some("货拉拉"));
        assert!(delivery_tracking_entries(Some(&delivery), "unrelated-line").is_empty());
        assert!(delivery_tracking_entries(None, "so-line-1").is_empty());
    }

    // 验证客户验收工作台：三类履约事实（发货/电子交付/服务履约）按稳定销售明细分组，净验收与。
    // 剩余可验收守恒；工作台视图保持行号稳定排序与展示字段。
    #[test]
    fn three_fact_types_group_per_stable_line_with_stable_sort_and_display_fields() {
        // 版本行故意乱序传入：行号 2 在前、行号 1 在后，视图必须按行号稳定排序。
        let revision_lines =
            vec![revision_line("rl-2", 2, "so-line-2"), revision_line("rl-1", 1, "so-line-1")];
        let goods_service_lines = vec![goods_line("rl-1", "5", "箱"), goods_line("rl-2", "3", "次")];
        let deliveries = vec![delivery("dlv-1", "DLV-2026-001")];
        let delivery_lines = vec![delivery_line("dl-1", "dlv-1", 1, "so-line-1", "5")];
        let electronic = vec![electronic_delivery("ed-1", "ED-2026-001", "so-line-2", "1")];
        let service =
            vec![service_fulfillment("sf-1", "SF-2026-001", "so-line-2", "2", FulfillmentResult::Success)];

        let delivery_allocations = vec![apply_allocation(FulfillmentFactType::Delivery, "dl-1", "4")];
        let electronic_allocations =
            vec![apply_allocation(FulfillmentFactType::ElectronicDelivery, "ed-1", "0.5")];
        let service_allocations =
            vec![apply_allocation(FulfillmentFactType::ServiceFulfillment, "sf-1", "1.5")];
        let empty_exceptions = HashMap::new();
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &electronic,
            service: &service,
            delivery_allocations: &delivery_allocations,
            electronic_allocations: &electronic_allocations,
            service_allocations: &service_allocations,
            exception_released_by_fact: &empty_exceptions,
        };

        let lines = build_line_eligibilities(&sources).unwrap();
        let line_1 = lines.iter().find(|line| line.sales_order_line_id == "so-line-1").unwrap();
        assert_eq!(line_1.required_quantity, Quantity::from_str("5").unwrap());
        assert_eq!(line_1.net_accepted_quantity, Quantity::from_str("4").unwrap());
        assert_eq!(line_1.remaining_eligible_quantity, Quantity::from_str("1").unwrap());
        assert_eq!(line_1.facts.len(), 1);
        assert_eq!(line_1.facts[0].fulfillment_line_id, "dl-1");

        let line_2 = lines.iter().find(|line| line.sales_order_line_id == "so-line-2").unwrap();
        assert_eq!(line_2.required_quantity, Quantity::from_str("3").unwrap());
        assert_eq!(line_2.net_accepted_quantity, Quantity::from_str("2").unwrap());
        assert_eq!(line_2.remaining_eligible_quantity, Quantity::from_str("1").unwrap());
        assert_eq!(line_2.facts.len(), 2);
        assert_eq!(line_2.facts[0].fulfillment_line_id, "ed-1");
        assert_eq!(line_2.facts[1].fulfillment_line_id, "sf-1");

        let groups = build_eligibility_views(&sources, &lines);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].line_no, 1);
        assert_eq!(groups[0].sales_order_line_id, "so-line-1");
        assert_eq!(groups[0].item_snapshot, "商品-so-line-1");
        assert_eq!(groups[0].unit_code.as_deref(), Some("箱"));
        assert_eq!(groups[0].fulfillment_facts.len(), 1);
        let delivery_fact = &groups[0].fulfillment_facts[0];
        assert_eq!(delivery_fact.fulfillment_fact_type, FulfillmentFactType::Delivery);
        assert_eq!(delivery_fact.fulfillment_line_id, "dl-1");
        assert_eq!(delivery_fact.delivery_type, Some(DeliveryType::WarehouseShip));
        assert_eq!(delivery_fact.fulfillment_no, "DLV-2026-001");
        assert_eq!(delivery_fact.line_no, 1);
        assert_eq!(delivery_fact.item_snapshot, "商品-so-line-1");
        assert_eq!(delivery_fact.unit_code.as_deref(), Some("箱"));
        assert_eq!(delivery_fact.occurred_at, 1_700_100_000);
        assert_eq!(delivery_fact.net_successful_quantity, Quantity::from_str("5").unwrap());
        assert_eq!(delivery_fact.net_accepted_allocated_quantity, Quantity::from_str("4").unwrap());
        assert_eq!(delivery_fact.eligible_quantity, Quantity::from_str("1").unwrap());
        assert_eq!(delivery_fact.tracking_entries.len(), 2);
        assert!(
            delivery_fact
                .tracking_entries
                .iter()
                .all(|entry| entry.sales_order_line_id.as_ref() == "so-line-1")
        );
        assert_eq!(delivery_fact.tracking_entries[0].tracking_no, "SF123456");
        assert_eq!(delivery_fact.tracking_entries[0].carrier.as_deref(), Some("顺丰"));
        assert_eq!(delivery_fact.tracking_entries[1].carrier.as_deref(), Some("货拉拉"));

        assert_eq!(groups[1].line_no, 2);
        assert_eq!(groups[1].sales_order_line_id, "so-line-2");
        assert_eq!(groups[1].unit_code.as_deref(), Some("次"));
        assert_eq!(groups[1].fulfillment_facts.len(), 2);
        let electronic_fact = &groups[1].fulfillment_facts[0];
        assert_eq!(electronic_fact.fulfillment_fact_type, FulfillmentFactType::ElectronicDelivery);
        assert_eq!(electronic_fact.fulfillment_no, "ED-2026-001");
        assert_eq!(electronic_fact.line_no, 2);
        assert_eq!(electronic_fact.net_successful_quantity, Quantity::from_str("1").unwrap());
        assert_eq!(electronic_fact.net_accepted_allocated_quantity, Quantity::from_str("0.5").unwrap());
        assert_eq!(electronic_fact.eligible_quantity, Quantity::from_str("0.5").unwrap());
        assert_eq!(electronic_fact.delivery_type, None);
        assert!(electronic_fact.tracking_entries.is_empty());

        let service_fact = &groups[1].fulfillment_facts[1];
        assert_eq!(service_fact.fulfillment_fact_type, FulfillmentFactType::ServiceFulfillment);
        assert_eq!(service_fact.fulfillment_no, "SF-2026-001");
        assert_eq!(service_fact.line_no, 2);
        assert_eq!(service_fact.net_successful_quantity, Quantity::from_str("2").unwrap());
        assert_eq!(service_fact.net_accepted_allocated_quantity, Quantity::from_str("1.5").unwrap());
        assert_eq!(service_fact.eligible_quantity, Quantity::from_str("0.5").unwrap());

        let progress = AcceptanceProgress::derive(&lines).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::PartiallyFulfilled);
        assert!(progress.has_remaining_eligible);
    }

    // 验证客户验收工作台：同一销售商品分到不同地址后，验收不得看到另一地址的包裹。
    #[test]
    fn acceptance_tracking_is_scoped_to_actual_delivery_line() {
        use erp_fulfillment::entity::fulfillment::{DeliveryPackage, DeliveryPacking, PackingItem};
        let mut record = delivery("dlv-1", "DLV-1");
        record.packing = Some(DeliveryPacking {
            source_version: "version".into(),
            dispatch: vec![],
            packages: [("address-a", "line-a", "SF-A"), ("address-b", "line-b", "SF-B")]
                .into_iter()
                .map(|(address, line, number)| DeliveryPackage {
                    id: number.into(),
                    destination_key: address.into(),
                    carrier: "顺丰".into(),
                    tracking_no: number.into(),
                    items: vec![PackingItem {
                        delivery_line_id: line.into(),
                        quantity: "1".parse().unwrap(),
                    }],
                })
                .collect(),
        });
        let line_a = delivery_line("line-a", "dlv-1", 1, "same-sales-line", "1");
        let line_b = delivery_line("line-b", "dlv-1", 2, "same-sales-line", "1");

        assert_eq!(
            exact_delivery_tracking(Some(&record), &line_a)
                .iter()
                .map(|entry| entry.tracking_no.as_str())
                .collect::<Vec<_>>(),
            vec!["SF-A"]
        );
        assert_eq!(
            exact_delivery_tracking(Some(&record), &line_b)
                .iter()
                .map(|entry| entry.tracking_no.as_str())
                .collect::<Vec<_>>(),
            vec!["SF-B"]
        );
    }

    // 验证客户验收工作台：已确认但失败的线下服务履约不得影响派生进度与剩余可验收：工作台与过账。
    // 进入规则源前必须剔除该事实，否则全部验收后 `has_remaining_eligible`
    // 仍为真，验收任务不会关闭。
    #[test]
    fn confirmed_failed_service_fact_has_no_effect_on_derived_progress() {
        let revision_lines = vec![revision_line("rl-1", 1, "so-line-1")];
        let goods_service_lines = vec![goods_line("rl-1", "2", "箱")];
        let deliveries = vec![delivery("dlv-1", "DLV-2026-001")];
        let delivery_lines = vec![delivery_line("dl-1", "dlv-1", 1, "so-line-1", "2")];
        let failed_service =
            service_fulfillment("sf-failed", "SF-2026-FAIL", "so-line-1", "2", FulfillmentResult::Failure);
        assert_eq!(failed_service.status, ServiceFulfillmentState::Confirmed);
        assert!(!failed_service.is_acceptance_eligible());
        let delivery_allocations = vec![apply_allocation(FulfillmentFactType::Delivery, "dl-1", "2")];

        // 工作台与过账共用同一筛选：进入分组前剔除不可验收的服务事实。
        let service: Vec<ServiceFulfillment> = vec![failed_service.clone()]
            .into_iter()
            .filter(ServiceFulfillment::is_acceptance_eligible)
            .collect();
        assert!(service.is_empty());

        let empty_exceptions = HashMap::new();
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &service,
            delivery_allocations: &delivery_allocations,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let lines = build_line_eligibilities(&sources).unwrap();
        assert_eq!(lines[0].facts.len(), 1);
        assert_eq!(lines[0].facts[0].fulfillment_line_id, "dl-1");
        let progress = AcceptanceProgress::derive(&lines).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::Completed);
        assert!(!progress.has_remaining_eligible);

        // 与根本不加载失败记录相比，派生结果完全一致（失败记录无任何影响）。
        let sources_without_failed = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &delivery_allocations,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let lines_without_failed = build_line_eligibilities(&sources_without_failed).unwrap();
        assert_eq!(lines, lines_without_failed);
        assert_eq!(AcceptanceProgress::derive(&lines_without_failed), Some(progress));

        // 未筛选时失败记录会污染行级原始事实与剩余额度；但进度派生在已满足应履约数量后
        // 仍收敛 `has_remaining_eligible` 为 false，避免已验收完或已改单归零的订单卡死待办。
        let raw_service = vec![failed_service];
        let raw_sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &raw_service,
            delivery_allocations: &delivery_allocations,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let raw_lines = build_line_eligibilities(&raw_sources).unwrap();
        assert_eq!(raw_lines[0].facts.len(), 2);
        assert!(raw_lines[0].has_remaining_eligible());
        let raw_progress = AcceptanceProgress::derive(&raw_lines).unwrap();
        assert_eq!(raw_progress.progress, FulfillmentProgress::Completed);
        assert!(!raw_progress.has_remaining_eligible);
    }

    // 验证客户验收工作台：净验收超过成功履约数量时错误向上传递，禁止静默回退为零。
    #[test]
    fn net_over_acceptance_error_propagates_from_rule_source() {
        let revision_lines = vec![revision_line("rl-1", 1, "so-line-1")];
        let goods_service_lines = vec![goods_line("rl-1", "5", "箱")];
        let deliveries = vec![delivery("dlv-1", "DLV-2026-001")];
        let delivery_lines = vec![delivery_line("dl-1", "dlv-1", 1, "so-line-1", "5")];
        let over_accepted = vec![apply_allocation(FulfillmentFactType::Delivery, "dl-1", "6")];
        let empty_exceptions = HashMap::new();
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &over_accepted,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };

        let error =
            build_line_eligibilities(&sources).expect_err("净验收超过成功履约数量必须向上传递，禁止回退为零");
        assert!(error.to_string().contains("超过其净成功履约数量"));
    }

    // 验证客户验收工作台：剩余可验收数量驱动过账后的任务关闭：无剩余 → 任务完成；有剩余或未。
    // 开始 → 任务保持开放（`persist_customer_acceptance_task_after_posting`
    // 仅在 `!has_remaining_eligible` 时完成 WorkItem）。
    #[test]
    fn has_remaining_eligible_drives_acceptance_task_completion() {
        let revision_lines = vec![revision_line("rl-1", 1, "so-line-1")];
        let goods_service_lines = vec![goods_line("rl-1", "2", "箱")];
        let deliveries = vec![delivery("dlv-1", "DLV-2026-001")];
        let delivery_lines = vec![delivery_line("dl-1", "dlv-1", 1, "so-line-1", "2")];
        let empty_exceptions = HashMap::new();

        let fully_accepted = vec![apply_allocation(FulfillmentFactType::Delivery, "dl-1", "2")];
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &fully_accepted,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let progress = AcceptanceProgress::derive(&build_line_eligibilities(&sources).unwrap()).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::Completed);
        assert!(!progress.has_remaining_eligible);

        let partial = vec![apply_allocation(FulfillmentFactType::Delivery, "dl-1", "1")];
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &partial,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let progress = AcceptanceProgress::derive(&build_line_eligibilities(&sources).unwrap()).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::PartiallyFulfilled);
        assert!(progress.has_remaining_eligible);

        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &[],
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let progress = AcceptanceProgress::derive(&build_line_eligibilities(&sources).unwrap()).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::NotStarted);
        assert!(progress.has_remaining_eligible);

        // 原批次异常释放 1 盒 + 已验收 1 盒 => 该批次无剩余可验收，直至补发新批次后重新产生可验收额度。
        let mut released = HashMap::new();
        released.insert("dl-1".to_string(), Quantity::from_str("1").unwrap());
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &partial,
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &released,
        };
        let lines = build_line_eligibilities(&sources).unwrap();
        let views = build_eligibility_views(&sources, &lines);
        assert_eq!(
            views[0].fulfillment_facts[0].exception_released_quantity,
            Quantity::from_str("1").unwrap()
        );
        assert_eq!(views[0].fulfillment_facts[0].eligible_quantity, Quantity::from_str("0").unwrap());
        assert!(!views[0].fulfillment_facts[0].is_reship);
        let progress = AcceptanceProgress::derive(&lines).unwrap();
        assert_eq!(progress.progress, FulfillmentProgress::PartiallyFulfilled);
        assert!(!progress.has_remaining_eligible);
    }

    #[test]
    fn apply_resolved_purchase_sources_populates_fields_keeps_own_stock_and_records_row_errors() {
        let revision_lines = vec![revision_line("rl-1", 1, "so-line-1")];
        let goods_service_lines = vec![goods_line("rl-1", "6", "箱")];
        let deliveries = vec![delivery("dlv-1", "DLV-2026-001")];
        let delivery_lines = vec![
            delivery_line("dl-1", "dlv-1", 1, "so-line-1", "2"),
            delivery_line("dl-2", "dlv-1", 2, "so-line-1", "2"),
            delivery_line("dl-3", "dlv-1", 3, "so-line-1", "2"),
        ];
        let empty_exceptions = HashMap::new();
        let sources = EligibilityGroupSources {
            revision_lines: &revision_lines,
            goods_service_lines: &goods_service_lines,
            deliveries: &deliveries,
            delivery_lines: &delivery_lines,
            electronic: &[],
            service: &[],
            delivery_allocations: &[],
            electronic_allocations: &[],
            service_allocations: &[],
            exception_released_by_fact: &empty_exceptions,
        };
        let lines = build_line_eligibilities(&sources).unwrap();
        let mut groups = build_eligibility_views(&sources, &lines);
        let original_eligible: Vec<_> =
            groups[0].fulfillment_facts.iter().map(|fact| fact.eligible_quantity).collect();
        let mut fact_refs: Vec<_> = groups[0].fulfillment_facts.iter_mut().collect();
        let summaries = HashMap::from([(
            "po-1".to_string(),
            super::PurchaseSourceSummary {
                purchase_order_no: "PO-2026-001".into(),
                supplier_name: Some("甲供应商".into()),
                owner_user_id: Some("buyer-1".into()),
                owner_name: Some("张采购".into()),
            },
        )]);

        super::apply_resolved_purchase_sources(
            &mut fact_refs,
            vec![
                Ok(Some(erp_core::ids::PurchaseOrderId::new("po-1"))),
                Ok(None),
                Err(crate::Error::BusinessLogicError("仓发行缺少有效库存预占".into())),
            ],
            &summaries,
        )
        .unwrap();

        let facts = &groups[0].fulfillment_facts;
        assert_eq!(facts[0].source_purchase_order_id.as_deref(), Some("po-1"));
        assert_eq!(facts[0].source_purchase_order_no.as_deref(), Some("PO-2026-001"));
        assert_eq!(facts[0].source_supplier_name.as_deref(), Some("甲供应商"));
        assert_eq!(facts[0].source_procurement_owner_user_id.as_deref(), Some("buyer-1"));
        assert_eq!(facts[0].source_procurement_owner_name.as_deref(), Some("张采购"));
        assert_eq!(facts[0].source_purchase_resolution_error, None);

        assert_eq!(facts[1].source_purchase_order_id, None);
        assert_eq!(facts[1].source_purchase_order_no, None);
        assert_eq!(facts[1].source_purchase_resolution_error, None);

        assert_eq!(facts[2].source_purchase_order_id, None);
        assert_eq!(facts[2].source_purchase_resolution_error.as_deref(), Some("仓发行缺少有效库存预占"));
        assert_eq!(facts[2].eligible_quantity, original_eligible[2]);

        let mut single_ref = vec![&mut groups[0].fulfillment_facts[0]];
        let err = super::apply_resolved_purchase_sources(
            &mut single_ref,
            vec![Err(crate::Error::Internal("db down".into()))],
            &summaries,
        )
        .unwrap_err();
        assert!(matches!(err, crate::Error::Internal(msg) if msg == "db down"));
    }
}

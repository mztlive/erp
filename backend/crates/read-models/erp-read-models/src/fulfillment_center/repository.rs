//! 验收根流程使用的跨域履约进度事实读取，贯穿调用方 Executor。
mod acceptance;
mod return_quantities;
use std::collections::HashMap;

pub(crate) use acceptance::{acceptance_identity, acceptance_list};
use erp_core::ids::SalesOrderId;
use erp_core::money::Quantity;
pub use erp_fulfillment::entity::facts::AcceptanceFulfillmentProgress;
pub use erp_fulfillment::entity::fulfillment::AcceptanceProgress;
use erp_fulfillment::entity::fulfillment::{FulfillmentFactType, ServiceFulfillment};
use erp_fulfillment::repository::FulfillmentExt;
use erp_sales::entity::sales_order::BusinessType;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;
pub(super) use return_quantities::load_for_sales_order;
pub(crate) use return_quantities::load_sales_returned_quantities;

use super::acceptance_eligibility::{EligibilityGroupSources, build_line_eligibilities, so_line_ids};
use crate::{Error, Result};

/// 汇总已审批售后单按 `source_fulfillment_line_id` 释放的未验收数量。
pub async fn load_exception_released_by_fact(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn persistence_core::Executor,
) -> Result<HashMap<String, Quantity>> {
    load_sales_return_quantity_by_fact(db, sales_order_id, false, executor).await
}

/// 汇总已审批售后单占用的批次数量。签收后退货占用已验收数量，其余异常占用未验收数量。
pub async fn load_sales_return_quantity_by_fact(
    db: &Database,
    sales_order_id: &SalesOrderId,
    after_acceptance: bool,
    executor: &mut dyn persistence_core::Executor,
) -> Result<HashMap<String, Quantity>> {
    let quantities = load_for_sales_order(db, sales_order_id, executor).await?;
    Ok(if after_acceptance {
        quantities.reserved_after_acceptance
    } else {
        quantities.released_before_acceptance
    })
}

/// 读取客户验收时，验收过账/冲正后读取履约进度投影（§4.3.1：实物与服务「客户验收通过即履约完成」）。
///
/// 当前销售行扣除已确认退货量后得到净应履约量，验收分配扣除冲正及签收后退货占用量后得到净验收量。
/// `AcceptanceProgress` 根据两者及剩余可验收量派生进度，与验收工作台共用数量规则。
/// 卡券销售单进度由履约期限到期任务写入（§4.3.1）。
///
/// # 参数
/// * `session` - 事务会话执行器
/// * `sales_order_id` - 销售单
///
/// # 返回
/// 返回可派生的进度及剩余可验收标记；None 表示不得刷新销售。
///
/// # 错误
/// 销售单不存在、没有生效版本或生效版本不存在时返回 `NotFound`。仓储读取或行资格投影失败时返回对应错误。
pub async fn load_customer_acceptance_progress(
    db: &Database,
    session: &mut dyn persistence_core::Executor,
    sales_order_id: &SalesOrderId,
) -> Result<Option<AcceptanceProgress>> {
    let order = db
        .sales_orders()
        .find_by_id(sales_order_id.as_ref(), session)
        .await?
        .ok_or_else(|| Error::NotFound("销售单不存在".to_string()))?;
    if order.business_type != BusinessType::GoodsService {
        return Ok(None);
    }

    let revision_id = order
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(|| Error::NotFound("销售单没有生效版本".to_string()))?;
    let revision = db
        .sales_order_revisions()
        .find_by_id(&revision_id, session)
        .await?
        .ok_or_else(|| Error::NotFound("销售生效版本不存在".to_string()))?;
    let revision_lines = db
        .sales_order_revision_lines()
        .list_lines_by_revision(&revision.base.id.clone().into(), session)
        .await?;
    let revision_line_ids: Vec<erp_core::ids::SalesOrderRevisionLineId> =
        revision_lines.iter().map(|line| line.base.id.clone().into()).collect();
    let goods_service_lines = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(&revision_line_ids, session)
        .await?;

    let deliveries = db.fulfillment().list_acceptance_eligible_deliveries(sales_order_id, session).await?;
    let delivery_ids: Vec<erp_core::ids::DeliveryId> =
        deliveries.iter().map(|delivery| delivery.base.id.clone().into()).collect();
    let delivery_lines = db.fulfillment().delivery_lines_by_delivery_ids(&delivery_ids, session).await?;
    let sales_order_line_ids = so_line_ids(&revision_lines);
    let electronic =
        db.fulfillment().list_confirmed_electronic_deliveries(&sales_order_line_ids, session).await?;
    let service = db
        .fulfillment()
        .list_confirmed_service_fulfillments(&sales_order_line_ids, session)
        .await?
        .into_iter()
        .filter(ServiceFulfillment::is_acceptance_eligible)
        .collect::<Vec<_>>();

    let delivery_allocations = db
        .fulfillment()
        .allocations_by_fulfillment_fact(
            FulfillmentFactType::Delivery,
            &delivery_lines.iter().map(|line| line.base.id.clone()).collect::<Vec<_>>(),
            session,
        )
        .await?;
    let electronic_allocations = db
        .fulfillment()
        .allocations_by_fulfillment_fact(
            FulfillmentFactType::ElectronicDelivery,
            &electronic.iter().map(|record| record.base.id.clone()).collect::<Vec<_>>(),
            session,
        )
        .await?;
    let service_allocations = db
        .fulfillment()
        .allocations_by_fulfillment_fact(
            FulfillmentFactType::ServiceFulfillment,
            &service.iter().map(|record| record.base.id.clone()).collect::<Vec<_>>(),
            session,
        )
        .await?;

    let returned = load_for_sales_order(db, sales_order_id, session).await?;
    let mut lines = build_line_eligibilities(&EligibilityGroupSources {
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
    })?;
    returned.apply_to_acceptance(&mut lines)?;
    Ok(AcceptanceProgress::derive(&lines))
}

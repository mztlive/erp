//! 验收根流程使用的跨域履约进度事实读取，贯穿调用方 Executor。
mod acceptance;
use std::collections::HashMap;
use std::str::FromStr;

pub(crate) use acceptance::{acceptance_identity, acceptance_list};
use erp_core::ids::{SalesOrderId, SalesReturnCaseId};
use erp_core::money::Quantity;
pub use erp_fulfillment::entity::facts::AcceptanceFulfillmentProgress;
pub use erp_fulfillment::entity::fulfillment::AcceptanceProgress;
use erp_fulfillment::entity::fulfillment::{FulfillmentFactType, ServiceFulfillment};
use erp_fulfillment::repository::FulfillmentExt;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_sales::entity::sales_order::BusinessType;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;

use super::acceptance_eligibility::{EligibilityGroupSources, build_line_eligibilities, so_line_ids};
use crate::{Error, Result};

/// 汇总某销售单下全部未作废异常/退货处理单按 `source_fulfillment_line_id` 释放的数量。
pub async fn load_exception_released_by_fact(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn persistence_core::Executor,
) -> Result<HashMap<String, Quantity>> {
    load_sales_return_quantity_by_fact(db, sales_order_id, false, executor).await
}

/// 汇总未作废售后单的批次数量。退货占用已验收数量，其他异常占用未验收数量。
pub async fn load_sales_return_quantity_by_fact(
    db: &Database,
    sales_order_id: &SalesOrderId,
    after_acceptance: bool,
    executor: &mut dyn persistence_core::Executor,
) -> Result<HashMap<String, Quantity>> {
    use erp_returns::entity::returns::{CaseType, SalesReturnCaseStatus};

    let case_ids: Vec<SalesReturnCaseId> = db
        .sales_return_cases()
        .find_active_by_sales_order(sales_order_id, executor)
        .await?
        .into_iter()
        .filter(|case| {
            !matches!(
                case.stable.status(),
                SalesReturnCaseStatus::Draft
                    | SalesReturnCaseStatus::InApproval
                    | SalesReturnCaseStatus::Rejected
                    | SalesReturnCaseStatus::Voided
            ) && (case.case_type == CaseType::Return) == after_acceptance
        })
        .map(|case| case.base.id.into())
        .collect();
    if case_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let lines = db.sales_return_lines().find_lines_by_cases(&case_ids, executor).await?;
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let mut totals: HashMap<String, Quantity> = HashMap::new();
    for line in lines {
        let Some(fact_id) =
            line.source_fulfillment_line_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
        else {
            continue;
        };
        let current = totals.get(fact_id).copied().unwrap_or(zero);
        let next = Quantity::try_from(current.to_decimal() + line.requested_quantity.to_decimal())?;
        totals.insert(fact_id.to_string(), next);
    }
    Ok(totals)
}

/// 读取客户验收时，验收过账/冲正后读取履约进度投影（§4.3.1：实物与服务「客户验收通过即履约完成」）。
///
/// 净验收（APPLY − REVERSE）、剩余可验收与进度派生全部由领域投影
/// `AcceptanceProgress` 执行（与验收工作台同一规则源）：全部明细验收通过 →
/// 已完成；部分通过 → 部分履约；否则 → 未开始。数量错误向上传递，不得静默
/// 降为零。卡券销售单进度由履约期限到期任务写入（§4.3.1），本函数不触碰。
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

    let exception_released_by_fact = load_exception_released_by_fact(db, sales_order_id, session).await?;
    let post_acceptance_returned =
        load_sales_return_quantity_by_fact(db, sales_order_id, true, session).await?;
    let lines = build_line_eligibilities(&EligibilityGroupSources {
        revision_lines: &revision_lines,
        goods_service_lines: &goods_service_lines,
        deliveries: &deliveries,
        delivery_lines: &delivery_lines,
        electronic: &electronic,
        service: &service,
        delivery_allocations: &delivery_allocations,
        electronic_allocations: &electronic_allocations,
        service_allocations: &service_allocations,
        exception_released_by_fact: &exception_released_by_fact,
    })?;
    let Some(mut progress) = AcceptanceProgress::derive(&lines) else {
        return Ok(None);
    };
    if !post_acceptance_returned.is_empty() {
        let mut all_fulfilled = true;
        let mut any_effective = false;
        for line in &lines {
            let returned_for_line: rust_decimal::Decimal = line
                .facts
                .iter()
                .filter_map(|fact| post_acceptance_returned.get(&fact.fulfillment_line_id))
                .map(|q| q.to_decimal())
                .sum();
            let effective_accepted = (line.net_accepted_quantity.to_decimal() - returned_for_line)
                .max(rust_decimal::Decimal::ZERO);
            all_fulfilled &= effective_accepted >= line.required_quantity.to_decimal();
            any_effective |= !effective_accepted.is_zero();
        }
        progress.progress = if all_fulfilled {
            AcceptanceFulfillmentProgress::Completed
        } else if any_effective {
            AcceptanceFulfillmentProgress::PartiallyFulfilled
        } else {
            AcceptanceFulfillmentProgress::NotStarted
        };
    }
    Ok(Some(progress))
}

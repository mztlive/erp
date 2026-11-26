//! 原采购改单生效后的直退结案。款票守卫已通过，金额只由该次改单调整。
use erp_core::ids::SalesOrderId;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnOrderUpdate, PurchaseReturnStatus, ReturnMode, ReturnRoute,
    SalesReturnCaseStatus, SalesReturnCaseUpdate, SalesReturnLine,
};
use crate::repository::ReturnsExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 在采购改单生效的同一事务完成该采购已核实直退及已出库公司仓退货的双向处理单。
/// 完成已登记的客户直退或公司仓采购退货；不创建金额分录或改写原发货。
/// `returns` 为已由本次采购改单的数量和款票覆盖的退货单，`sales_order_id` 为原采购关联的销售单。
/// `actor` 为生效操作人；`executor` 为原生效事务执行器。
/// 关联处理单缺失或状态、仓储异常时整体回滚改单。
pub async fn complete_direct_returns(
    db: &Database,
    returns: Vec<PurchaseReturnOrder>,
    sales_order_id: &SalesOrderId,
    actor: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    for mut returned in returns {
        if returned.stable.status() != PurchaseReturnStatus::Returned {
            return Err(Error::ConflictError("退货单尚未处于已退货状态".into()));
        }
        if returned.return_mode == ReturnMode::DirectToSupplier && returned.direct_return.is_none() {
            return Err(Error::ConflictError("直退单缺少已核实的收货记录".into()));
        }

        if let Some(case_id) = returned.sales_return_case_id.as_ref() {
            let mut case = db
                .sales_return_cases()
                .find_by_id(case_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("退货关联的销售退货处理单不存在".into()))?;
            if &case.sales_order_id != sales_order_id {
                return Err(Error::ConflictError("退货关联的销售单不一致，请核对销售退货记录".into()));
            }
            if returned.return_mode == ReturnMode::DirectToSupplier {
                if case.stable.status != SalesReturnCaseStatus::PendingFinance {
                    return Err(Error::ConflictError("直退处理状态发生变化，请核对销售退货记录".into()));
                }
                case.update(
                    SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::Completed), ..Default::default() },
                    actor,
                )?;
                db.sales_return_cases().update(&mut case, executor).await?;
            } else if matches!(
                case.stable.status,
                SalesReturnCaseStatus::PendingProcurement | SalesReturnCaseStatus::PendingFinance
            ) {
                let case_lines = db
                    .sales_return_lines()
                    .find_lines_by_cases(std::slice::from_ref(case_id), executor)
                    .await?;
                let ready_to_close = case.return_route != ReturnRoute::CompanyWarehouse
                    || case_lines.iter().all(SalesReturnLine::is_warehouse_inspected);
                if ready_to_close {
                    case.update(
                        SalesReturnCaseUpdate {
                            status: Some(SalesReturnCaseStatus::Completed),
                            ..Default::default()
                        },
                        actor,
                    )?;
                    db.sales_return_cases().update(&mut case, executor).await?;
                }
            }
        } else if returned.return_mode == ReturnMode::DirectToSupplier {
            return Err(Error::BusinessLogicError("直退记录缺少销售退货依据".into()));
        }

        returned.update(
            PurchaseReturnOrderUpdate { status: Some(PurchaseReturnStatus::Completed), ..Default::default() },
            actor,
        )?;
        db.purchase_return_orders().update(&mut returned, executor).await?;
    }
    Ok(())
}

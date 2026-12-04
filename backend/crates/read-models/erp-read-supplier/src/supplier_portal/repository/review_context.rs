//! 新品审核既有供给的精确查询，供应商和订货码始终为并列等值条件。

use erp_supply::portal::{OfferingApplication, pending_offering_changes};
use mongodb::Database;
use persistence_core::Executor;

use crate::{Result, errors};

// 依据精确供应商和供给获取待确认修订与停供申请，使用101项探测上限。
//
// 调用参数：
// 数据库、已验证绑定的供应商、已证明归属的供给及调用方执行器。
//
// 返回至多100项冻结申请事实，不混入其他供给的申请。
//
// 超限或持久化错误时拒绝，不截断或猜测结果。
pub(in crate::supplier_portal) async fn pending_applications(
    db: &Database,
    supplier_id: &str,
    offering_id: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<OfferingApplication>> {
    const MAX_ITEMS: u32 = 100;
    let rows = pending_offering_changes(db, supplier_id, offering_id, MAX_ITEMS, executor).await?;
    if rows.len() > MAX_ITEMS as usize {
        return Err(errors::pending_offering_application_limit());
    }
    Ok(rows)
}

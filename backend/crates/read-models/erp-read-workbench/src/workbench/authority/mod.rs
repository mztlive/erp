//! 工作台展示数据，沿调用方执行器从所属领域读取。
mod account_names;
pub(in crate::workbench) mod amount;
pub(in crate::workbench) mod changes;
pub(in crate::workbench) mod command;
pub(in crate::workbench) mod fulfillment;
pub(in crate::workbench) mod funds;
mod inquiry;
pub(in crate::workbench) mod inventory;
pub(in crate::workbench) mod purchase;
pub(in crate::workbench) mod returns;
pub(in crate::workbench) mod sales;
mod sources;
pub(in crate::workbench) mod supplier_portal;
pub(crate) use command::object_ids;
use erp_workflow::ports::{ObjectFact, ObjectFactMap, ObjectKind, SubjectBrief};
use mongodb::Database;
/// 通过调用方的执行器读取工作台展示所需的领域数据。
#[derive(Clone)]
pub(in crate::workbench) struct WorkItemFactsReader {
    pub(super) db: Database,
}
impl WorkItemFactsReader {
    /// 将工作台展示查询绑定到当前数据库。
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}

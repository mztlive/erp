//! 当前生效采购费用行及其发生状态。
use std::collections::{HashMap, HashSet};

use erp_core::ids::PurchaseOrderRevisionId;
use erp_core::money::Amount;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::entity::purchase_order::{
    PurchaseExpenseOccurrence, PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine,
};
use crate::repository::PurchaseOrderExt;
use crate::repository::prelude::*;
use crate::repository::purchase_expense::{formal_orders_by_sales_orders, occurrences_by_orders};

/// 待发生金额取当前版本费用行，已发生金额取确认记录。
pub enum ExpenseLine<'a> {
    Pending(&'a PurchaseOrderRevisionLine),
    Occurred(&'a PurchaseExpenseOccurrence),
}

/// 一组销售单上的采购费用行事实。
#[derive(Debug, Default)]
pub struct PurchaseExpenseFacts {
    /// 非作废且已生效的采购单。
    pub orders: Vec<PurchaseOrder>,
    /// 这些采购单当前版本的费用行。
    pub lines: Vec<PurchaseOrderRevisionLine>,
    /// 已确认发生事实。
    pub occurrences: Vec<PurchaseExpenseOccurrence>,
}

impl PurchaseExpenseFacts {
    /// 处理销售附加费用时，已生效、金额为正且尚未确认发生的费用行所属销售单。
    ///
    /// # 返回
    /// 返回存在待发生附加费用的销售单集合。
    pub fn sales_orders_with_pending(&self) -> HashSet<String> {
        self.active_lines()
            .filter(|(_, line)| matches!(line, ExpenseLine::Pending(_)))
            .map(|(order, _)| order.sales_order_id.to_string())
            .collect()
    }

    /// 匹配当前版本的费用行与确认记录。金额为零的未发生行不计入费用。
    pub fn active_lines(&self) -> impl Iterator<Item = (&PurchaseOrder, ExpenseLine<'_>)> {
        let occurred = self
            .occurrences
            .iter()
            .map(|row| ((row.purchase_order_id.as_ref(), row.expense_line_id.as_str()), row))
            .collect::<HashMap<_, _>>();
        let orders = self.revision_orders();
        self.lines.iter().filter_map(move |line| {
            let order = *orders.get(line.purchase_order_revision_id.as_ref())?;
            let expense = line.expense.as_ref()?;
            let item = match occurred.get(&(order.base.id.as_str(), expense.expense_line_id.as_str())) {
                Some(row) => ExpenseLine::Occurred(row),
                None if line.gross_amount > Amount::zero() => ExpenseLine::Pending(line),
                None => return None,
            };
            Some((order, item))
        })
    }

    fn revision_orders(&self) -> HashMap<&str, &PurchaseOrder> {
        self.orders
            .iter()
            .filter_map(|order| Some((order.stable.current_revision_id.as_deref()?, order)))
            .collect()
    }
}

/// 处理销售附加费用时，批量读取一组销售单的采购费用行与确认事实。
///
/// # 参数
/// * `sales_order_ids` - 销售单
///
/// # 返回
/// 返回已生效采购单当前版本的费用行及确认发生事实。
///
/// # 错误
/// 仓储读取失败时返回对应错误。
pub async fn purchase_expense_facts(
    db: &Database,
    sales_order_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<PurchaseExpenseFacts> {
    let mut facts = PurchaseExpenseFacts::default();
    for chunk in sales_order_ids.chunks(500) {
        let orders = formal_orders_by_sales_orders(db, chunk, executor).await?;
        let orders =
            orders.into_iter().filter(|order| order.stable.current_revision_id.is_some()).collect::<Vec<_>>();

        let revision_ids = orders
            .iter()
            .filter_map(|order| order.stable.current_revision_id.clone().map(PurchaseOrderRevisionId::new))
            .collect::<Vec<_>>();
        facts.lines.extend(
            db.purchase_order_revision_lines()
                .find_lines_by_revision_ids(&revision_ids, executor)
                .await?
                .into_iter()
                .filter(|line| line.line_type == PurchaseLineType::LogisticsFee && line.expense.is_some()),
        );

        let order_ids = orders.iter().map(|order| order.base.id.clone()).collect::<Vec<_>>();
        facts.occurrences.extend(occurrences_by_orders(db, &order_ids, executor).await?);
        facts.orders.extend(orders);
    }
    Ok(facts)
}

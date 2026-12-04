//! 审批来源查询使用的本域集合及真实外键。
use mongodb::Database;

use super::PurchaseOrderExt;

pub const PURCHASE_CHANGE: (&str, &str) =
    (<Database as PurchaseOrderExt>::PURCHASE_CHANGE_ORDERS, "purchase_order_id");

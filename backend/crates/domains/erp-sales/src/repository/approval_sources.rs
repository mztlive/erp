//! 审批来源查询使用的本域集合及真实外键。
use mongodb::Database;

use super::SalesReviewExt;

pub const SALES_CHANGE: (&str, &str) = (<Database as SalesReviewExt>::SALES_CHANGE_ORDERS, "sales_order_id");

//! 审批来源查询使用的本域集合及真实外键。
use mongodb::Database;

use super::ReturnsExt;

pub const SALES_RETURN_CASE: (&str, &str) = (<Database as ReturnsExt>::SALES_RETURN_CASES, "sales_order_id");

pub const PURCHASE_RETURN_ORDER: (&str, &str) =
    (<Database as ReturnsExt>::PURCHASE_RETURN_ORDERS, "purchase_order_id");

pub const RECEIPT_REVERSAL: (&str, &str) =
    (<Database as ReturnsExt>::RECEIPT_REVERSALS, "original_customer_receipt_id");

pub const PAYMENT_REVERSAL: (&str, &str) =
    (<Database as ReturnsExt>::PAYMENT_REVERSALS, "original_supplier_payment_id");

pub const CUSTOMER_REFUND: (&str, &str, &str) =
    (<Database as ReturnsExt>::CUSTOMER_REFUNDS, "original_receipt_id", "original_receivable_entry_id");

pub const SUPPLIER_REFUND: (&str, &str, &str) =
    (<Database as ReturnsExt>::SUPPLIER_REFUNDS, "original_payment_id", "original_payable_entry_id");

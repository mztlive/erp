//! 财务费用、采购付款核销与关联文件的共享查询事实。

pub mod document_files;
pub mod extra_cost;
pub mod purchase_payments;
pub mod receivable;

use erp_read_core::{Error, Result};

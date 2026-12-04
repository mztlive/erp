//! `erp_procurement::Error` 重导出共享错误。旧调用方仅导入该类型即可使用以下固有方法，
//! 因此这三个既有构造保留在共享类型的定义 crate。

use crate::Error;

impl Error {
    /// 采购类型与采购来源单据不一致。
    pub fn basis_purchase_type_mismatch() -> Self {
        Self::ValidationError("采购类型与采购来源单据不一致，请核对后重试".to_string())
    }

    /// 付款条件与采购来源单据不一致。
    pub fn basis_payment_term_mismatch() -> Self {
        Self::ValidationError("付款条件与采购来源单据不一致，请核对后重试".to_string())
    }

    /// 采购预计交付日晚于销售承诺期限。
    pub fn delivery_beyond_sales_due(sales_due: impl std::fmt::Display) -> Self {
        Self::ValidationError(format!("预计交付日不能晚于销售承诺期限 {sales_due}"))
    }
}

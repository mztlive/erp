pub use erp_contract::repository::customer_activity::CustomerCenterContractRow;
pub use erp_sales::repository::sales_order::customer_activity::CustomerCenterSalesOrderRow;
use serde::Deserialize;

/// 客户中心合同与销售读模型。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CustomerCenterRelatedRow {
    pub active_contract_count: i64,
    pub in_progress_sales_order_count: i64,
    #[serde(default)]
    pub contracts: Vec<CustomerCenterContractRow>,
    #[serde(default)]
    pub sales_orders: Vec<CustomerCenterSalesOrderRow>,
}

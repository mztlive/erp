//! 把销售 `BusinessType` 适配为工作流单据类型。

use erp_sales::entity::sales_order::BusinessType;
use erp_workflow::entity::approval_integration::{
    SalesBusinessKind, document_type_of_sales_business as map_kind,
};
use erp_workflow::entity::document_registry::DocumentType;

/// 组装销售审批主体时，把销售业务性质映射为唯一的工作流单据类型。
///
/// # 参数
/// * `business_type` - 销售单业务性质。
///
/// # 返回
/// 返回实物及服务或卡券对应的单据类型。
pub fn document_type_of_sales_business(business_type: BusinessType) -> DocumentType {
    map_kind(sales_kind(business_type))
}

fn sales_kind(business_type: BusinessType) -> SalesBusinessKind {
    match business_type {
        BusinessType::GoodsService => SalesBusinessKind::GoodsService,
        BusinessType::Voucher => SalesBusinessKind::Voucher,
    }
}

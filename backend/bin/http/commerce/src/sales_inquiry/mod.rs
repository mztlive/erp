//! 独立销售询价和采购询价 HTTP 合同。

pub mod commands;
pub mod conversion;
pub mod import;
pub mod import_creation;
pub mod internal;
pub mod query;
pub mod recovery;

use erp_http_core::http::state::HttpState;
use erp_order_to_cash::sales_inquiry::SalesInquiryProcess;

fn inquiry_process(state: &HttpState) -> SalesInquiryProcess {
    let app = state.application();
    SalesInquiryProcess::scoped(app.db(), app.rbac(), app.authorization())
}

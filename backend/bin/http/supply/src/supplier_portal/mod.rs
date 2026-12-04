//! 门户 HTTP 仅适配协议，供应商身份和跨域事务由独立入口提供。

use std::sync::Arc;

use erp_approval_runtime::workflow::work_item_service;
use erp_supplier_catalog::wiring::catalog_services;
pub mod admin;
mod asset_pdf;
pub mod assets;
pub mod auth;
pub(crate) mod authentication;
pub mod read;
pub mod write;

use erp_http_core::http::state::HttpState;
use erp_supplier_catalog::supplier_portal::SupplierPortalProcess;

fn process(state: &HttpState) -> SupplierPortalProcess {
    SupplierPortalProcess::new(
        state.application().db(),
        state.application().authorization(),
        catalog_services(
            state.application().db(),
            state.application().authorization(),
            Arc::new(work_item_service(
                state.application().db(),
                state.application().rbac(),
                state.application().authorization(),
            )),
        ),
    )
}

use std::sync::Arc;

use axum::routing::{delete, get, post, put};
use axum::{Router, middleware};
use erp_http_approvals::ApprovalRuntimeService;
use erp_permissions as permissions;
use erp_resource_grants::ResourceGrantRuntime;

use crate::http::handler::admin;
use crate::http::middleware::authenticate;
use crate::http::routes::{party, permission_route};
use crate::http::state::HttpState;

/// 把各领域路由合并到 `/admin` 并统一验证后台 JWT。路由权限标记供目录生成，操作与对象访问仍由业务用例授权。
pub fn routes(
    state: HttpState,
    resource_grants: ResourceGrantRuntime,
    approval_runtime: Arc<ApprovalRuntimeService>,
) -> Router<HttpState> {
    Router::new()
        .merge(account_routes())
        .merge(role_routes())
        .merge(audit_log_routes())
        .merge(procurement_responsibility_routes())
        .merge(erp_http_platform::access_control_routes(resource_grants))
        .merge(erp_http_approvals::approval_instance_routes(approval_runtime))
        .merge(erp_http_platform::bulk_job_routes())
        .merge(erp_http_commerce::catalog_routes())
        .merge(erp_http_commerce::contract_routes())
        .merge(erp_http_trade::cost_routes())
        .merge(erp_http_commerce::customer_routes())
        .merge(erp_http_commerce::customer_quality_routes())
        .merge(erp_http_platform::document_registry_routes())
        .merge(erp_http_platform::file_asset_routes())
        .merge(erp_http_trade::financial_files_routes())
        .merge(erp_http_commerce::fulfillment_routes())
        .merge(erp_http_platform::integration_ops_routes())
        .merge(erp_http_approvals::inventory_routes())
        .merge(erp_http_platform::legacy_import_routes())
        .merge(party::routes())
        .merge(erp_http_trade::payable_routes())
        .merge(erp_http_trade::purchase_order_routes())
        .merge(erp_http_trade::purchase_payment_request_routes())
        .merge(erp_http_trade::receivable_routes())
        .merge(erp_http_trade::returns_routes())
        .merge(erp_http_commerce::sales_order_routes())
        .merge(erp_http_commerce::sales_inquiry_routes())
        .merge(erp_http_commerce::sales_review_routes())
        .merge(erp_http_commerce::sales_selection_routes())
        .merge(erp_http_platform::source_registry_routes())
        .merge(erp_http_supply::supplier_routes())
        .merge(erp_http_supply::supplier_deposit_routes())
        .merge(erp_http_supply::supplier_api_routes())
        .merge(erp_http_supply::supplier_offering_routes())
        .merge(erp_http_supply::supplier_portal_admin_routes())
        .merge(erp_http_supply::supplier_fulfillment_routes())
        .merge(erp_http_supply::supplier_settlement_routes())
        .merge(erp_http_supply::warehouse_routes())
        .merge(erp_http_approvals::work_item_routes())
        .merge(erp_http_platform::demo_master_data_routes())
        .route_layer(middleware::from_fn_with_state(state.clone(), authenticate))
        .with_state(state)
}

// 为父路由挂载管理后台账号相关路由。
// 返回账号相关路由集合。
fn account_routes() -> Router<HttpState> {
    Router::new()
        .route(
            "/admins",
            permission_route(get(admin::account::list_admins), &permissions::admin::ACCOUNT_LIST_ADMINS),
        )
        .route(
            "/admins",
            permission_route(post(admin::account::create_admin), &permissions::admin::ACCOUNT_CREATE_ADMIN),
        )
        .route(
            "/admins/{id}",
            permission_route(put(admin::account::update_admin), &permissions::admin::ACCOUNT_UPDATE_ADMIN),
        )
        .route(
            "/admins/{id}",
            permission_route(delete(admin::account::delete_admin), &permissions::admin::ACCOUNT_DELETE_ADMIN),
        )
        .route(
            "/admins/{id}/role",
            permission_route(
                put(admin::account::update_admin_role),
                &permissions::admin::ACCOUNT_UPDATE_ADMIN_ROLE,
            ),
        )
}

// 为父路由挂载管理后台角色相关路由。
// 返回角色相关路由集合。
fn role_routes() -> Router<HttpState> {
    role_template_routes().merge(role_crud_routes())
}

// 在角色管理下挂载内建岗位模板预览和生成，分别沿用普通角色查看与创建资格。
fn role_template_routes() -> Router<HttpState> {
    Router::new()
        .route(
            "/role-templates",
            permission_route(
                get(admin::role_template::list_role_templates),
                &permissions::admin::ROLE_LIST_ROLES,
            ),
        )
        .route(
            "/role-templates/generate",
            permission_route(
                post(admin::role_template::generate_builtin_roles),
                &permissions::admin::ROLE_CREATE_ROLE,
            ),
        )
}

// 为父路由挂载普通角色的列表、创建、修改和删除入口。
fn role_crud_routes() -> Router<HttpState> {
    Router::new()
        .route("/roles", permission_route(get(admin::role::list_roles), &permissions::admin::ROLE_LIST_ROLES))
        .route(
            "/roles/assignable",
            permission_route(
                get(admin::role::list_assignable_roles),
                &permissions::admin::ROLE_LIST_ASSIGNABLE_ROLES,
            ),
        )
        .route(
            "/roles",
            permission_route(post(admin::role::create_role), &permissions::admin::ROLE_CREATE_ROLE),
        )
        .route(
            "/roles/{id}",
            permission_route(put(admin::role::update_role), &permissions::admin::ROLE_UPDATE_ROLE),
        )
        .route(
            "/roles/{id}",
            permission_route(delete(admin::role::delete_role), &permissions::admin::ROLE_DELETE_ROLE),
        )
}

// 为父路由挂载管理后台审计日志相关路由。
// 返回审计日志相关路由集合。
fn audit_log_routes() -> Router<HttpState> {
    Router::new().route(
        "/audit-logs",
        permission_route(
            get(admin::audit_log::list_audit_logs),
            &permissions::admin::AUDIT_LOG_LIST_AUDIT_LOGS,
        ),
    )
}

// 为父路由挂载采购责任规则维护与解析预览路由。
// 返回规则查询、创建、更新和逐行解析路由集合。
fn procurement_responsibility_routes() -> Router<HttpState> {
    Router::new()
        .route(
            "/procurement-responsibility-rules",
            permission_route(
                get(admin::procurement_responsibility::list_rules),
                &permissions::admin::PROCUREMENT_RESPONSIBILITY_RESOLVE,
            ),
        )
        .route(
            "/procurement-responsibility-rules",
            permission_route(
                post(admin::procurement_responsibility::create_rule),
                &permissions::admin::PROCUREMENT_RESPONSIBILITY_CREATE_RULE,
            ),
        )
        .route(
            "/procurement-responsibility-rules/{id}",
            permission_route(
                put(admin::procurement_responsibility::update_rule),
                &permissions::admin::PROCUREMENT_RESPONSIBILITY_CREATE_RULE,
            ),
        )
        .route(
            "/procurement-responsibility/resolve",
            permission_route(
                post(admin::procurement_responsibility::resolve),
                &permissions::admin::PROCUREMENT_RESPONSIBILITY_RESOLVE,
            ),
        )
}

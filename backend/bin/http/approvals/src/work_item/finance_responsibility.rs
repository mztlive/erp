//! 财务责任规则 HTTP 适配层。

use application_core::AuditActor;
use axum::extract::{Extension, Path, State};
use erp_approval_runtime::workflow::work_item_service;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::ValidatedJson;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_workflow::service::work_item::{
    CreateFinanceResponsibilityRuleRequest, FinanceResponsibilityOwnerOptionView,
    FinanceResponsibilityRuleView, UpdateFinanceResponsibilityRuleRequest,
};

/// 为财务责任分配配置读取现有规则，使用当前认证人及请求筛选条件。
pub async fn finance_responsibility_rule_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<Vec<FinanceResponsibilityRuleView>> {
    let views = work_item_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .finance_responsibility_rule_list(&actor)
    .await?;
    Ok(ApiResponse::ok_with_data(views))
}

/// 创建财务责任规则。
/// 返回新规则视图。
/// 请求非法、资格校验或规则创建失败时返回错误。
pub async fn finance_responsibility_rule_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    ValidatedJson(request): ValidatedJson<CreateFinanceResponsibilityRuleRequest>,
) -> Result<FinanceResponsibilityRuleView> {
    let view = work_item_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .create_finance_responsibility_rule(request, actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 整项更新财务责任规则。
/// 返回更新后的规则视图。
/// 请求非法、版本冲突、资格校验或规则更新失败时返回错误。
pub async fn finance_responsibility_rule_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    ValidatedJson(request): ValidatedJson<UpdateFinanceResponsibilityRuleRequest>,
) -> Result<FinanceResponsibilityRuleView> {
    let view = work_item_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .update_finance_responsibility_rule(id, request, actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 需要为付款或销项开票指定责任人时读取各自符合条件的负责人候选。
pub async fn finance_responsibility_owner_options(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<Vec<FinanceResponsibilityOwnerOptionView>> {
    let views = work_item_service(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .finance_responsibility_owner_options(&actor)
    .await?;
    Ok(ApiResponse::ok_with_data(views))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use validator::Validate;

    use super::*;

    #[test]
    fn finance_pool_request_requires_members_and_implemented_strategy() {
        let request = json!({
            "operation": "SUPPLIER_PAYMENT", "scope": "DEFAULT",
            "owner_user_ids": ["payer-a", "payer-b"], "strategy": "ROUND_ROBIN", "status": "active"
        });
        let parsed: CreateFinanceResponsibilityRuleRequest = serde_json::from_value(request.clone()).unwrap();
        parsed.validate().unwrap();
        assert_eq!(parsed.owner_user_ids, ["payer-a", "payer-b"]);
        let mut update = request.clone();
        update["version"] = json!(1);
        serde_json::from_value::<UpdateFinanceResponsibilityRuleRequest>(update).unwrap().validate().unwrap();
        let mut empty = request.clone();
        empty["owner_user_ids"] = json!([]);
        assert!(
            serde_json::from_value::<CreateFinanceResponsibilityRuleRequest>(empty)
                .unwrap()
                .validate()
                .is_err()
        );
        for field in ["owner_user_id", "strategy"] {
            let mut invalid = request.clone();
            invalid[field] = json!("unsupported");
            assert!(serde_json::from_value::<CreateFinanceResponsibilityRuleRequest>(invalid).is_err());
        }
        for field in ["owner_user_ids", "strategy"] {
            let mut missing = request.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<CreateFinanceResponsibilityRuleRequest>(missing).is_err());
        }
    }
}

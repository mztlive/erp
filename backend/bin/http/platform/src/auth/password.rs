use application_core::AuditActor;
use axum::extract::{Extension, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::rate_limit::RateLimiter;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_identity::{BackofficeAuthResult, BackofficeAuthService, ChangePasswordRequest};
use tracing::{info, instrument};

pub(crate) fn password_change_key(account_id: &str) -> String {
    format!("backoffice_password|{account_id}")
}

/// 当前后台已登录账号自助修改自己的登录密码；成功后原账号版本递增，旧会话自动失效。
#[instrument(skip_all, fields(account_id = %identity.account_id()))]
pub async fn change_password(
    State(state): State<HttpState>,
    Extension(limiter): Extension<RateLimiter>,
    Extension(identity): Extension<BackofficeAuthResult>,
    Extension(actor): Extension<AuditActor>,
    #[cfg(feature = "integration-test")] gate: Option<
        Extension<erp_identity::integration_gate::IdentityTestGate>,
    >,
    Json(request): Json<ChangePasswordRequest>,
) -> Result<()> {
    let _permit = limiter.admit(&password_change_key(identity.account_id()))?;
    let service = BackofficeAuthService::new(state.application().db());
    let change = service.change_password(&identity, actor, &request, state.application().identity_audit());
    #[cfg(feature = "integration-test")]
    let updated = match gate {
        Some(Extension(gate)) => gate.scope(change).await?,
        None => change.await?,
    };
    #[cfg(not(feature = "integration-test"))]
    let updated = change.await?;
    info!(account_id = %updated.account_id(), account_version = updated.account_version(), "Backoffice account password changed");
    Ok(ApiResponse::<()>::ok())
}

#[cfg(test)]
mod tests {
    use application_core::ValidationIssues;
    use axum::body::to_bytes;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use erp_http_core::http::errors::Error;
    use serde_json::Value;

    use super::password_change_key;

    #[test]
    fn password_change_key_is_isolated_by_account_id() {
        assert_eq!(password_change_key("admin-1"), "backoffice_password|admin-1");
        assert_ne!(password_change_key("admin-1"), password_change_key("admin-2"));
    }

    #[tokio::test]
    async fn wrong_old_password_maps_to_422_business_rule_instead_of_401() {
        let http_error = Error::from(erp_identity::Error::BusinessLogicError(
            "原密码不正确，请核对后重新输入".to_string(),
        ));
        let response = http_error.into_response();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["code"], "BUSINESS_RULE_BLOCKED");
        assert_eq!(json["errorMessage"], "原密码不正确，请核对后重新输入");
        assert_eq!(json["success"], false);
    }

    #[tokio::test]
    async fn same_password_maps_to_400_field_error() {
        let http_error = Error::from(erp_identity::Error::InvalidInput(ValidationIssues::field(
            "new_password",
            "新密码不能与原密码相同",
        )));
        let response = http_error.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["code"], "INVALID_REQUEST");
        assert_eq!(json["fieldErrors"]["new_password"], "新密码不能与原密码相同");
        assert_eq!(json["success"], false);
    }
}

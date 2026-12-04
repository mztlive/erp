//! 门户逐请求身份验证；不会向请求装入内部 Casbin 主体或组织身份。
use std::result::Result as StdResult;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use erp_core::AccountKind;
use erp_identity::{PortalActor, PortalIdentityService};
use erp_supplier_catalog::Error as ProcessError;
use erp_supplier_catalog::supplier_portal::SupplierPortalProcess;
use persistence_core::NoTransaction;

use erp_http_core::http::auth::jwt::{SubjectKind, TokenPayload};
use erp_http_core::http::errors::Error;
use erp_http_core::http::middleware::bearer_token;
use erp_http_core::http::state::HttpState;

/// 进入供应商门户 Handler 前，重读当前账号、绑定版本与供应商状态；成功只注入门户身份。凭证和会话无效返回 401，读取失败按系统错误处理。
pub(crate) async fn authenticate_portal(
    State(state): State<HttpState>,
    mut request: Request,
    next: Next,
) -> Response {
    let token = bearer_token(request.headers()).map(str::to_owned);
    let result = match token {
        Some(token) => verified_actor(&state, &token).await,
        None => Err(Error::expired_portal_session()),
    };
    match result {
        Ok(actor) => {
            request.extensions_mut().insert(actor);
            next.run(request).await
        },
        Err(error) => error.into_response(),
    }
}

async fn verified_actor(state: &HttpState, token: &str) -> StdResult<PortalActor, Error> {
    let engine = state.jwt_engine().await.map_err(|error| Error::Internal(error.to_string()))?;
    let payload = engine.verify_token(token).map_err(|_| Error::expired_portal_session())?;
    ensure_portal_payload(&payload)?;
    let actor = PortalIdentityService::new(state.application().db())
        .validate_session(
            &payload.id,
            &payload.account,
            payload.account_version.ok_or_else(Error::expired_portal_session)?,
            payload.binding_version.ok_or_else(Error::expired_portal_session)?,
            &mut NoTransaction,
        )
        .await?;
    match SupplierPortalProcess::new(
        state.application().db(),
        state.application().authorization(),
        erp_approval_runtime::supplier_catalog::catalog_services(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .session_validate(&actor, &mut NoTransaction)
    .await
    {
        Ok(actor) => Ok(actor),
        Err(ProcessError::Forbidden(_) | ProcessError::NotFound(_)) => Err(Error::expired_portal_session()),
        Err(error) => Err(error.into()),
    }
}

fn ensure_portal_payload(payload: &TokenPayload) -> StdResult<(), Error> {
    if payload.subject_kind != SubjectKind::SupplierPortal
        || payload.account_kind != Some(AccountKind::Supplier)
        || payload.account_version.is_none()
        || payload.binding_version.is_none()
    {
        return Err(Error::expired_portal_session());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_gate_accepts_only_supplier_subject_with_both_versions() {
        let mut payload = TokenPayload::supplier_portal("account-a".into(), "supplier01".into(), 1, 2);
        assert!(ensure_portal_payload(&payload).is_ok());
        payload.binding_version = None;
        assert!(ensure_portal_payload(&payload).is_err());
        assert!(
            ensure_portal_payload(&TokenPayload::backoffice(
                "a".into(),
                "admin".into(),
                AccountKind::Admin,
                1
            ))
            .is_err()
        );
    }
}

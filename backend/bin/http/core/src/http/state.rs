//! HTTP 请求状态及请求衍生任务的生命周期。
use std::sync::Arc;

use erp_app::Application;
use tokio::sync::RwLock;

use super::auth::{JwtEngine, JwtError};
use super::notification_feed::NotificationFeed;
use super::tasks::RequestTasks;

/// HTTP 专属缓存与任务边界；业务能力由共享装配提供。
#[derive(Clone)]
pub struct HttpState {
    application: Application,
    jwt_engine: Arc<RwLock<Option<(String, JwtEngine)>>>,
    tasks: RequestTasks,
    pub notification_feed: NotificationFeed,
}
impl HttpState {
    /// 为 HTTP 装配独立的缓存和任务管理。
    /// HTTP 状态。
    pub fn from_application(application: Application) -> Self {
        Self {
            application,
            jwt_engine: Arc::new(RwLock::new(None)),
            tasks: RequestTasks::default(),
            notification_feed: NotificationFeed::default(),
        }
    }
    /// 访问进程共享业务装配。
    /// 共享装配引用。
    pub fn application(&self) -> &Application {
        &self.application
    }
    // 访问请求衍生任务管理器。
    // 同一 HTTP 进程的任务管理器。
    pub fn tasks(&self) -> &RequestTasks {
        &self.tasks
    }
    /// 用当前配置快照的密钥获取 JWT 引擎，供签发和验签复用；密钥变化时重建，初始化失败不沿用旧密钥。
    pub async fn jwt_engine(&self) -> std::result::Result<JwtEngine, JwtError> {
        let mut engine_guard = self.jwt_engine.write().await;

        engine_for_secret(&mut engine_guard, self.application().config_snapshot().app.secret)
    }
}

// 签发或验签时只复用与当前密钥相同的缓存引擎。持锁构造新引擎，成功后原子替换；构造错误返回给调用方。
fn engine_for_secret(cache: &mut Option<(String, JwtEngine)>, secret: String) -> Result<JwtEngine, JwtError> {
    if let Some((active, engine)) = cache.as_ref()
        && active == &secret
    {
        return Ok(engine.clone());
    }
    let engine = JwtEngine::new(secret.clone())?;
    *cache = Some((secret, engine.clone()));
    Ok(engine)
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;

    use super::*;
    use crate::http::auth::jwt::TokenPayload;

    #[test]
    fn jwt_cache_reuses_current_secret_and_replaces_rotated_secret() {
        let mut cache = None;
        let old = "old-secret-at-least-thirty-two-bytes".to_string();
        let new = "new-secret-at-least-thirty-two-bytes".to_string();
        let first = engine_for_secret(&mut cache, old.clone()).unwrap();
        let payload = TokenPayload::backoffice("id".into(), "account".into(), AccountKind::Admin, 1);
        let token = first.create_token(payload).unwrap();
        assert!(engine_for_secret(&mut cache, old).unwrap().verify_token(&token).is_ok());
        assert!(engine_for_secret(&mut cache, new.clone()).unwrap().verify_token(&token).is_err());
        assert_eq!(cache.as_ref().unwrap().0, new);
        assert!(engine_for_secret(&mut cache, "short".into()).is_err());
        assert_eq!(cache.as_ref().unwrap().0, new);
    }
}

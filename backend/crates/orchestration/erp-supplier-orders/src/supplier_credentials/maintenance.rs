use std::sync::Arc;
use std::time::Duration;

use erp_supply::ports::connector::common::ConnectorResult;
use erp_supply::ports::jd_vop::token::JdVopTokenProvider;

use crate::errors::messages::maintenance_timeout;

/// 同一部署账号的后台凭据维护，复用业务 HTTP 所持的同一提供器。
pub struct JdVopCredentialMaintenance {
    tokens: Arc<dyn JdVopTokenProvider>,
    credential_id: String,
    timeout: Duration,
}

impl JdVopCredentialMaintenance {
    pub fn new(credential_id: String, tokens: Arc<dyn JdVopTokenProvider>) -> Self {
        // HTTP 自身仍受配置的短超时控制；此边界留给 Mongo 领取、发送登记及提交恢复。
        Self { tokens, credential_id, timeout: Duration::from_secs(300) }
    }

    // 检查本账号的有效凭据，续期时点和唯一发送由提供器负责。
    // 无；稳定身份、提供器及截止预算来自同一启动快照。
    // 已取得可用令牌时成功，不把令牌交付给调度日志。
    // 读取、续期或完整编排超时时失败；已经发送的未知结果不得自动重放。
    pub async fn run_once(&self) -> ConnectorResult<()> {
        tokio::time::timeout(self.timeout, self.tokens.access_token(&self.credential_id))
            .await
            .map_err(|_| maintenance_timeout())??;
        Ok(())
    }

    // 等待已开始的续期保存完成，不在停机阶段发起新的续期。
    // 已开始的原续期已完成持久化或有界失败处理。
    // 提供器无法收敛原续期时返回脱敏错误，不重发请求。
    pub async fn settle_refresh(&self) -> ConnectorResult<()> {
        self.tokens.settle_refresh().await
    }
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use erp_supply::ports::jd_vop::token::JdVopAccessToken;

    use super::*;

    struct PendingTokens(Arc<AtomicUsize>);

    #[async_trait]
    impl JdVopTokenProvider for PendingTokens {
        async fn access_token(&self, _: &str) -> ConnectorResult<JdVopAccessToken> {
            self.0.fetch_add(1, Ordering::SeqCst);
            pending().await
        }
    }

    #[tokio::test]
    async fn maintenance_timeout_preserves_failure_and_never_retries_provider() {
        let calls = Arc::new(AtomicUsize::new(0));
        let maintenance = JdVopCredentialMaintenance {
            tokens: Arc::new(PendingTokens(calls.clone())),
            credential_id: "test-jd-token".into(),
            timeout: Duration::from_millis(1),
        };
        assert_eq!(maintenance.run_once().await.unwrap_err().code, "JD_VOP_CREDENTIAL_MAINTENANCE_TIMEOUT");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

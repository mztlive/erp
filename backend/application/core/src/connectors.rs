//! 由启动组合根提供的连接器就绪状态。
use serde::Serialize;

/// 外部连接器装配模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectorMode {
    /// 组合根已注入可用实现。
    Configured,
    /// 组合根注入失败关闭实现，任何外部写均不得伪造成功。
    FailClosed,
}

/// 外部连接器 readiness 视图。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ExternalConnectorReadiness {
    pub supplier_api: ConnectorMode,
    pub supplier_reference_registry: ConnectorMode,
    pub supplier_fulfillment: ConnectorMode,
}

impl ExternalConnectorReadiness {
    /// 用于未配置供应商协议的进程及离线用例。
    pub const FAIL_CLOSED: Self = Self {
        supplier_api: ConnectorMode::FailClosed,
        supplier_reference_registry: ConnectorMode::FailClosed,
        supplier_fulfillment: ConnectorMode::FailClosed,
    };

    /// 供 API 就绪探针判定是否全部必需的外部端口均已配置；配置就绪不是外部调用成功的证明。
    pub const fn is_ready(self) -> bool {
        matches!(self.supplier_api, ConnectorMode::Configured)
            && matches!(self.supplier_reference_registry, ConnectorMode::Configured)
            && matches!(self.supplier_fulfillment, ConnectorMode::Configured)
    }
}

#[cfg(test)]
mod tests {
    use super::{ConnectorMode, ExternalConnectorReadiness};

    #[test]
    fn readiness_requires_every_external_port() {
        let configured = ExternalConnectorReadiness {
            supplier_api: ConnectorMode::Configured,
            supplier_reference_registry: ConnectorMode::Configured,
            supplier_fulfillment: ConnectorMode::Configured,
        };
        assert!(configured.is_ready());

        assert!(
            !ExternalConnectorReadiness { supplier_api: ConnectorMode::FailClosed, ..configured }.is_ready()
        );
        assert!(
            !ExternalConnectorReadiness {
                supplier_reference_registry: ConnectorMode::FailClosed,
                ..configured
            }
            .is_ready()
        );
    }
}

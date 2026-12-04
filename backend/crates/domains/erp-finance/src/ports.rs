//! 财务端口合同。

/// 资金业务筛选使用的组织事实端口；权限由 identity 的统一授权入口执行。
pub mod funds_scope {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::{Error, Result};

    /// 仅提供组织展开事实，不执行或解释权限规则。
    #[async_trait]
    pub trait FundsDataScopePort: Send + Sync {
        /// 展开请求中的组织及其可选下级。
        /// 返回启用节点的组织 ID 集合。
        /// 失败条件：未知组织拒绝，不得忽略后查询全部组织。
        /// 业务边界：筛选只能收窄授权结果；不得把完整组织树交给资金域自行重建。
        ///
        /// 输入约定：
        /// - `org_unit_ids`：请求中的组织 ID
        /// - `include_descendants`：是否包含有效下级
        /// - `executor`：与授权相同的执行器
        async fn expand_org_units(
            &self,
            org_unit_ids: &[String],
            include_descendants: bool,
            executor: &mut dyn Executor,
        ) -> Result<BTreeSet<String>>;
    }

    /// 未装配时组织事实读取失败关闭。
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedFundsDataScopePort;
    impl FailClosedFundsDataScopePort {
        /// 返回未装配的共享组织事实端口。
        /// 结果：所有事实读取均失败的端口。
        pub fn shared() -> Arc<dyn FundsDataScopePort> {
            Arc::new(Self)
        }
    }
    #[async_trait]
    impl FundsDataScopePort for FailClosedFundsDataScopePort {
        async fn expand_org_units(
            &self,
            _org_unit_ids: &[String],
            _include_descendants: bool,
            _executor: &mut dyn Executor,
        ) -> Result<BTreeSet<String>> {
            Err(unwired())
        }
    }
    fn unwired() -> Error {
        crate::error::messages::ports::organization_failed()
    }

    #[cfg(test)]
    mod tests {
        use persistence_core::NoTransaction;

        use super::*;
        #[tokio::test]
        async fn unwired_organization_reads_fail_closed() {
            let port = FailClosedFundsDataScopePort;
            assert!(port.expand_org_units(&["org".into()], true, &mut NoTransaction).await.is_err());
        }
    }
}
/// 供应商预存款账户授权使用的外域事实。
pub mod supplier_deposit_scope {
    use erp_identity::Result;
    use erp_identity::entity::authorization::ObjectFacts;
    use futures_util::future::BoxFuture;
    use mongodb::Database;
    use persistence_core::Executor;

    type PayerVersion = for<'a> fn(&'a Database, &'a str, &'a mut dyn Executor) -> BoxFuture<'a, Result<u64>>;
    type SupplierScope =
        for<'a> fn(&'a Database, &'a str, &'a mut dyn Executor) -> BoxFuture<'a, Result<ObjectFacts>>;

    /// 组合根连接到付款主体与供应商各自的单域查询。
    #[derive(Copy, Clone)]
    pub struct DepositScopeSources {
        /// 返回有效我方主体的版本，主体不存在或不具备付款资格时拒绝。
        pub payer_version: PayerVersion,
        /// 返回账户指定供应商的当前对象授权事实。
        pub supplier_scope: SupplierScope,
    }
}

/// 原付款申请占用与执行责任的恢复能力；应用连接财务编排。
pub mod payment_restoration {
    use application_core::AuditActor;
    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::entity::payable::{PaymentRequestAllocation, SupplierPayment};

    /// 以原付款和核销分配恢复同一申请；不得新开事务或重放冲正。
    #[async_trait]
    pub trait PaymentRequestRestorationPort: Send + Sync {
        /// 消费方持有的错误类型，保留授权、审批码与未知提交的原始分类。
        type Error: std::error::Error + Send + Sync;

        /// 在调用方事务内重验原付款申请，并恢复净付款、占用和任务责任。
        /// 结果：原付款申请及其执行责任恢复成功时返回。
        /// 失败条件：金额、来源、账户、版本或责任资格不一致时返回原财务错误。
        ///
        /// 输入约定：
        /// - `payment`：原事务已经核验的付款事实。
        /// - `allocations`：原付款申请的精确分配。
        /// - `actor`：当前冲正操作人。
        /// - `executor`：冲正命令的同一执行器。
        async fn restore(
            &self,
            payment: &SupplierPayment,
            allocations: &[PaymentRequestAllocation],
            actor: &AuditActor,
            executor: &mut dyn Executor,
        ) -> std::result::Result<(), Self::Error>;
    }
}
/// 应收决策所需的最小销售快照字段与财务事实。
pub mod receivable {
    use crate::entity::receivable::{
        CustomerReceipt, Invoice, ReceiptAllocation, ReceivableEntry, SalesInvoiceAllocation,
    };

    /// 当前销售版本与应收票款记录快照。
    pub struct ReceivableSnapshot {
        pub current_sales_order_revision_id: String,
        pub sales_order_no: String,
        pub sales_order_revision_no: u32,
        pub sales_order_snapshot_at: u64,
        pub customer_name: String,
        pub counterparty_party_name: Option<String>,
        pub entries: Vec<ReceivableEntry>,
        pub receipt_allocations: Vec<ReceiptAllocation>,
        pub invoice_allocations: Vec<SalesInvoiceAllocation>,
        pub receipts: Vec<CustomerReceipt>,
        pub invoices: Vec<Invoice>,
    }
}

pub mod approval_source;

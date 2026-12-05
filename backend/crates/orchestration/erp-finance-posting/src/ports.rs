//! 财务过账消费的明确应用提供者；不自行构造身份或跨域适配器。

use std::ops::Deref;
use std::sync::Arc;

use erp_approval_runtime::ApprovalRuntimePort;
use erp_approval_runtime::workflow::finance::FinanceTaskPort;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_read_finance::finance::funds_scope::FundsAccess;
use erp_runtime_ports::ReturnFinancePort;

/// 财务过账需要的身份、审批运行、来源访问和正式任务提供者。
#[derive(Clone)]
pub struct FinancePostingPorts {
    pub(crate) identity: SharedRbacService,
    pub(crate) authorization: Arc<AuthorizationService>,
    pub(crate) runtime: Arc<dyn ApprovalRuntimePort>,
    pub(crate) funds: FundsAccess,
    pub(crate) tasks: Arc<dyn FinanceTaskPort>,
    pub(crate) return_finance: Arc<dyn ReturnFinancePort>,
}

impl FinancePostingPorts {
    /// 注入身份、统一来源授权及财务任务事实提供者。
    ///
    /// 注入的能力包括共享身份、审批运行、资金来源访问、财务任务和退货结案。业务步骤沿用调用方执行器。
    pub fn new(
        identity: SharedRbacService,
        authorization: Arc<AuthorizationService>,
        runtime: Arc<dyn ApprovalRuntimePort>,
        funds: FundsAccess,
        tasks: Arc<dyn FinanceTaskPort>,
        return_finance: Arc<dyn ReturnFinancePort>,
    ) -> Self {
        Self { identity, authorization, runtime, funds, tasks, return_finance }
    }
}

impl Deref for FinancePostingPorts {
    type Target = SharedRbacService;

    fn deref(&self) -> &Self::Target {
        &self.identity
    }
}

//! 当前客户查询凭证及对外稳定的范围元信息。
use std::sync::Arc;

use erp_core::common::time::{BusinessDate, Instant};
use erp_identity::CompiledAccess;

/// 当前读取阶段的授权凭证与展示元信息。
#[derive(Clone)]
pub struct CustomerResolvedScope {
    pub user_id: String,
    pub scope_version: String,
    pub as_of: Instant,
    pub compiled: Arc<CompiledAccess>,
}

impl CustomerResolvedScope {
    /// 返回授权时点对应的上海自然日，用于同一读取阶段的负责人关系。
    pub fn business_date(&self) -> crate::Result<BusinessDate> {
        crate::service::customer::access::business_date(self.as_of)
    }
}

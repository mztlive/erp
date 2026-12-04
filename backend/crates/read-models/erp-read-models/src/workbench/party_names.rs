//! 已授权事项的账号显示名读取。

use std::collections::HashMap;

use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use persistence_core::Executor;

use super::authority::WorkItemFactsReader;
use crate::Result;

impl WorkItemFactsReader {
    /// 读取跨域审批人员名称时，按账号 ID 批量读取姓名。
    ///
    /// 调用参数：
    /// * `owner_ids` - 去重后的账号 ID
    ///
    /// 返回账号 ID 到姓名的映射。
    ///
    /// 账号查询失败时返回仓储错误。
    pub async fn load_account_names(
        &self,
        owner_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, String>> {
        Ok(self
            .db
            .accounts()
            .list_work_item_party_accounts(owner_ids, executor)
            .await?
            .into_iter()
            .map(|account| (account.base.id, account.name))
            .collect())
    }
}

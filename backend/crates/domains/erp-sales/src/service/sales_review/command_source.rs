//! 销售变更命令的版本与状态读取守卫，保留调用方安排的回执前读取时点。

use persistence_core::Executor;

use super::SalesReviewService;
use crate::Result;
use crate::entity::sales_review::SalesChangeOrder;
use crate::repository::SalesReviewExt;

impl SalesReviewService {
    /// 读取提交命令的销售状态并检查版本和草稿；必须在流程回执读取之前调用。
    /// 返回仍为草稿且版本匹配的变更单。
    /// 失败条件：缺单、过期版本及非草稿状态保留原错误类别与文案。
    ///
    /// 输入约定：
    /// - `id`：销售变更单。
    /// - `expected_version`：客户端持有的版本。
    /// - `executor`：原用例事务执行器。
    pub async fn load_for_submission(
        &self,
        id: &str,
        expected_version: u64,
        executor: &mut dyn Executor,
    ) -> Result<SalesChangeOrder> {
        let change_order = self.load_versioned_change(id, expected_version, executor).await?;
        if !change_order.is_editable() {
            return Err(crate::error::messages::sales_review::load_for_submission_requires_draft());
        }
        Ok(change_order)
    }
    /// 读取撤回命令的销售状态并检查客户端版本，后续状态动作在工作流计划完成后执行。
    /// 返回版本匹配的变更单；不检查是否草稿，也不修改状态。
    /// 失败条件：缺单或过期版本保持原错误；本方法不修改状态。
    ///
    /// 输入约定：
    /// - `id`：销售变更单。
    /// - `expected_version`：客户端持有的版本。
    /// - `executor`：原用例事务执行器。
    pub async fn load_for_cancellation(
        &self,
        id: &str,
        expected_version: u64,
        executor: &mut dyn Executor,
    ) -> Result<SalesChangeOrder> {
        self.load_versioned_change(id, expected_version, executor).await
    }

    async fn load_versioned_change(
        &self,
        id: &str,
        expected_version: u64,
        executor: &mut dyn Executor,
    ) -> Result<SalesChangeOrder> {
        let change_order = self
            .db
            .sales_change_orders()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::sales_review::sales_change_changed)?;
        if !change_order.matches_version(expected_version) {
            return Err(crate::error::messages::shared::update_revision_conflict());
        }
        Ok(change_order)
    }
}

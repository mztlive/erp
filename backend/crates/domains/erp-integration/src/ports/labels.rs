//! 按集成任务和差异的已授权身份补齐对象名称。

use std::collections::HashMap;

use async_trait::async_trait;
use persistence_core::{Executor, Result};

use crate::dto::{DifferenceView, ErrorTaskView, IntegrationTaskLabels};

#[async_trait]
pub trait IntegrationLabels: Send + Sync {
    async fn error_labels(
        &self,
        tasks: &[ErrorTaskView],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, IntegrationTaskLabels>>;

    async fn difference_labels(
        &self,
        differences: &[DifferenceView],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<(String, String), String>>;
}

//! 在工作项原读取快照内接入集成对象名称查询。

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use erp_integration::dto::{DifferenceView, ErrorTaskView, IntegrationTaskLabels};
mod error_labels;
mod object_labels;
use erp_integration::ports::labels::IntegrationLabels;
use erp_read_workbench::workbench::WorkItemCounterpartyReader;
use erp_workflow::WorkItemCounterpartyPort;
use error_labels::integration_error_labels;
use mongodb::Database;
use object_labels::object_labels;
use persistence_core::Executor;

pub(crate) struct MongoIntegrationLabels(pub(crate) Database);

#[async_trait]
impl IntegrationLabels for MongoIntegrationLabels {
    async fn error_labels(
        &self,
        tasks: &[ErrorTaskView],
        executor: &mut dyn Executor,
    ) -> persistence_core::Result<HashMap<String, IntegrationTaskLabels>> {
        integration_error_labels(&self.0, tasks, executor).await
    }

    async fn difference_labels(
        &self,
        differences: &[DifferenceView],
        executor: &mut dyn Executor,
    ) -> persistence_core::Result<HashMap<(String, String), String>> {
        object_labels(&self.0, differences, executor).await
    }
}

pub fn work_item_counterparties(db: Database) -> Arc<dyn WorkItemCounterpartyPort> {
    Arc::new(WorkItemCounterpartyReader::new(db.clone(), Box::new(MongoIntegrationLabels(db))))
}

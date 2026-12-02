//! 工作流集合的 MongoDB `Database` 访问器。

/// ERP 审批集成仓储访问器。
mod approval_integration {
    use mongodb::Database;

    use crate::repository::owned::{ApprovalNotificationOutboxRepository, ApprovalSubjectSnapshotRepository};

    /// 审批集成仓储访问器。只暴露业务对象快照与通知 outbox。
    pub trait ApprovalIntegrationExt {
        /// `approval_subject_snapshots` 集合名。
        const APPROVAL_SUBJECT_SNAPSHOTS: &'static str = "approval_subject_snapshots";
        /// `approval_notification_outbox` 集合名。
        const APPROVAL_NOTIFICATION_OUTBOX: &'static str = "approval_notification_outbox";
        /// `approval_command_receipts` 集合名；与 BPM 聚合共用同一收据集合。
        const APPROVAL_COMMAND_RECEIPTS: &'static str = "approval_command_receipts";

        /// 返回业务对象快照仓储。
        /// 返回 `ApprovalSubjectSnapshotRepository<'_>`。
        fn approval_subject_snapshots(&self) -> ApprovalSubjectSnapshotRepository<'_>;

        /// 返回通知 outbox 仓储。
        /// 返回 `ApprovalNotificationOutboxRepository<'_>`。
        fn approval_notification_outbox(&self) -> ApprovalNotificationOutboxRepository<'_>;
    }

    impl ApprovalIntegrationExt for Database {
        fn approval_subject_snapshots(&self) -> ApprovalSubjectSnapshotRepository<'_> {
            ApprovalSubjectSnapshotRepository::new(self, Self::APPROVAL_SUBJECT_SNAPSHOTS)
        }

        fn approval_notification_outbox(&self) -> ApprovalNotificationOutboxRepository<'_> {
            ApprovalNotificationOutboxRepository::new(self, Self::APPROVAL_NOTIFICATION_OUTBOX)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::ApprovalIntegrationExt;

        #[test]
        fn integration_collection_names_match_target_runtime() {
            assert_eq!(mongodb::Database::APPROVAL_SUBJECT_SNAPSHOTS, "approval_subject_snapshots");
            assert_eq!(mongodb::Database::APPROVAL_NOTIFICATION_OUTBOX, "approval_notification_outbox");
            assert_eq!(mongodb::Database::APPROVAL_COMMAND_RECEIPTS, "approval_command_receipts");

            assert_ne!(mongodb::Database::APPROVAL_SUBJECT_SNAPSHOTS, "approval_definitions");
            assert_ne!(mongodb::Database::APPROVAL_NOTIFICATION_OUTBOX, "approval_step_instances");
        }
    }
}
/// BPM 模型仓储访问器。
mod bpm {
    use bpm::model::{
        ApprovalCommandReceipt, ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalNodeExecution,
        ApprovalProcessDefinition, ApprovalProcessInstance, ApprovalTransitionDefinition,
    };
    use mongodb::Database;

    use super::super::bpm::BpmWorkflowRepository;

    /// BPM 目标集合仓储访问器。
    ///
    /// 只暴露 BPM 模型集合与聚合仓储 [`BpmWorkflowRepository`]；不得混入 ERP 实体。
    pub trait BpmExt {
        /// `approval_process_definitions` 集合名。
        const APPROVAL_PROCESS_DEFINITIONS: &'static str = "approval_process_definitions";
        /// `approval_node_definitions` 集合名。
        const APPROVAL_NODE_DEFINITIONS: &'static str = "approval_node_definitions";
        /// `approval_transition_definitions` 集合名。
        const APPROVAL_TRANSITION_DEFINITIONS: &'static str = "approval_transition_definitions";
        /// `approval_process_instances` 集合名。
        const APPROVAL_PROCESS_INSTANCES: &'static str = "approval_process_instances";
        /// `approval_node_executions` 集合名。
        const APPROVAL_NODE_EXECUTIONS: &'static str = "approval_node_executions";
        /// `approval_instance_assignees` 集合名。
        const APPROVAL_INSTANCE_ASSIGNEES: &'static str = "approval_instance_assignees";
        /// `approval_command_receipts` 集合名。
        const APPROVAL_COMMAND_RECEIPTS: &'static str = "approval_command_receipts";

        /// 返回流程定义集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalProcessDefinition>`。
        fn approval_process_definitions(&self)
        -> persistence_core::Repository<'_, ApprovalProcessDefinition>;

        /// 返回节点定义集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalNodeDefinition>`。
        fn approval_node_definitions(&self) -> persistence_core::Repository<'_, ApprovalNodeDefinition>;

        /// 返回连线定义集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalTransitionDefinition>`。
        fn approval_transition_definitions(
            &self,
        ) -> persistence_core::Repository<'_, ApprovalTransitionDefinition>;

        /// 返回运行实例集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalProcessInstance>`。
        fn approval_process_instances(&self) -> persistence_core::Repository<'_, ApprovalProcessInstance>;

        /// 返回节点执行集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalNodeExecution>`。
        fn approval_node_executions(&self) -> persistence_core::Repository<'_, ApprovalNodeExecution>;

        /// 返回实例审批人集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalInstanceAssignee>`。
        fn approval_instance_assignees(&self) -> persistence_core::Repository<'_, ApprovalInstanceAssignee>;

        /// 返回命令收据集合仓储。
        /// 返回 `persistence_core::Repository<'_, ApprovalCommandReceipt>`。
        fn approval_command_receipts(&self) -> persistence_core::Repository<'_, ApprovalCommandReceipt>;

        /// 返回跨 BPM 目标集合的聚合仓储。
        /// 返回只映射 BPM 模型的 [`BpmWorkflowRepository`]。
        fn bpm_workflow(&self) -> BpmWorkflowRepository<'_>;
    }

    impl BpmExt for Database {
        fn approval_process_definitions(
            &self,
        ) -> persistence_core::Repository<'_, ApprovalProcessDefinition> {
            persistence_core::Repository::new(self, Self::APPROVAL_PROCESS_DEFINITIONS)
        }

        fn approval_node_definitions(&self) -> persistence_core::Repository<'_, ApprovalNodeDefinition> {
            persistence_core::Repository::new(self, Self::APPROVAL_NODE_DEFINITIONS)
        }

        fn approval_transition_definitions(
            &self,
        ) -> persistence_core::Repository<'_, ApprovalTransitionDefinition> {
            persistence_core::Repository::new(self, Self::APPROVAL_TRANSITION_DEFINITIONS)
        }

        fn approval_process_instances(&self) -> persistence_core::Repository<'_, ApprovalProcessInstance> {
            persistence_core::Repository::new(self, Self::APPROVAL_PROCESS_INSTANCES)
        }

        fn approval_node_executions(&self) -> persistence_core::Repository<'_, ApprovalNodeExecution> {
            persistence_core::Repository::new(self, Self::APPROVAL_NODE_EXECUTIONS)
        }

        fn approval_instance_assignees(&self) -> persistence_core::Repository<'_, ApprovalInstanceAssignee> {
            persistence_core::Repository::new(self, Self::APPROVAL_INSTANCE_ASSIGNEES)
        }

        fn approval_command_receipts(&self) -> persistence_core::Repository<'_, ApprovalCommandReceipt> {
            persistence_core::Repository::new(self, Self::APPROVAL_COMMAND_RECEIPTS)
        }

        fn bpm_workflow(&self) -> BpmWorkflowRepository<'_> {
            BpmWorkflowRepository::new(self)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::BpmExt;

        #[test]
        fn bpm_collection_names_are_isolated_from_legacy_step_collections() {
            assert_eq!(mongodb::Database::APPROVAL_PROCESS_DEFINITIONS, "approval_process_definitions");
            assert_eq!(mongodb::Database::APPROVAL_NODE_DEFINITIONS, "approval_node_definitions");
            assert_eq!(mongodb::Database::APPROVAL_TRANSITION_DEFINITIONS, "approval_transition_definitions");
            assert_eq!(mongodb::Database::APPROVAL_PROCESS_INSTANCES, "approval_process_instances");
            assert_eq!(mongodb::Database::APPROVAL_NODE_EXECUTIONS, "approval_node_executions");
            assert_eq!(mongodb::Database::APPROVAL_INSTANCE_ASSIGNEES, "approval_instance_assignees");
            assert_eq!(mongodb::Database::APPROVAL_COMMAND_RECEIPTS, "approval_command_receipts");

            for name in [
                mongodb::Database::APPROVAL_PROCESS_DEFINITIONS,
                mongodb::Database::APPROVAL_NODE_DEFINITIONS,
                mongodb::Database::APPROVAL_TRANSITION_DEFINITIONS,
                mongodb::Database::APPROVAL_PROCESS_INSTANCES,
                mongodb::Database::APPROVAL_NODE_EXECUTIONS,
                mongodb::Database::APPROVAL_INSTANCE_ASSIGNEES,
                mongodb::Database::APPROVAL_COMMAND_RECEIPTS,
            ] {
                assert_ne!(name, "approval_definitions");
                assert_ne!(name, "approval_step_definitions");
                assert_ne!(name, "approval_step_instances");
                assert_ne!(name, "approval_instances");
            }
        }
    }
}
/// 域 D02 `document_registry` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as DocumentRegistryExt>::BUSINESS_DOCUMENTS` 等值。
mod document_registry {
    use mongodb::Database;

    use super::super::document_registry::{BusinessDocumentFilter, WorkflowActionFilter};
    use crate::repository::owned::{
        BusinessDocumentRepository, DocumentParticipantRepository, DocumentRelationRepository,
        WorkflowActionRepository,
    };

    /// 域 D02 仓储访问器。
    pub trait DocumentRegistryExt {
        /// `business_document` 集合名。
        const BUSINESS_DOCUMENTS: &'static str = "business_documents";
        /// `document_relation` 集合名。
        const DOCUMENT_RELATIONS: &'static str = "document_relations";
        /// `document_participant` 集合名。
        const DOCUMENT_PARTICIPANTS: &'static str = "document_participants";
        /// `workflow_action` 集合名。
        const WORKFLOW_ACTIONS: &'static str = "workflow_actions";

        /// 单据注册列表筛选条件类型（定义见 `repository::document_registry`）。
        type BusinessDocumentFilter;

        /// 工作流动作列表筛选条件类型（定义见 `repository::document_registry`）。
        type WorkflowActionFilter;

        /// 获取 `business_document` 集合的 Repository。
        /// 返回 `BusinessDocumentRepository<'_>`。
        fn business_documents(&self) -> BusinessDocumentRepository<'_>;

        /// 获取 `document_relation` 集合的 Repository。
        /// 返回 `DocumentRelationRepository<'_>`。
        fn document_relations(&self) -> DocumentRelationRepository<'_>;

        /// 获取 `document_participant` 集合的 Repository。
        /// 返回 `DocumentParticipantRepository<'_>`。
        fn document_participants(&self) -> DocumentParticipantRepository<'_>;

        /// 获取 `workflow_action` 集合的 Repository。
        /// 返回 `WorkflowActionRepository<'_>`。
        fn workflow_actions(&self) -> WorkflowActionRepository<'_>;
    }

    impl DocumentRegistryExt for Database {
        type BusinessDocumentFilter = BusinessDocumentFilter;
        type WorkflowActionFilter = WorkflowActionFilter;

        fn business_documents(&self) -> BusinessDocumentRepository<'_> {
            BusinessDocumentRepository::new(self, Self::BUSINESS_DOCUMENTS)
        }

        fn document_relations(&self) -> DocumentRelationRepository<'_> {
            DocumentRelationRepository::new(self, Self::DOCUMENT_RELATIONS)
        }

        fn document_participants(&self) -> DocumentParticipantRepository<'_> {
            DocumentParticipantRepository::new(self, Self::DOCUMENT_PARTICIPANTS)
        }

        fn workflow_actions(&self) -> WorkflowActionRepository<'_> {
            WorkflowActionRepository::new(self, Self::WORKFLOW_ACTIONS)
        }
    }
}
/// 域 D03 `work_item` 责任事实仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as WorkItemExt>::WORK_ITEMS`。
mod work_item {
    use mongodb::Database;

    use super::super::work_item::WorkItemFilter;
    use crate::repository::owned::{FinanceResponsibilityRuleRepository, WorkItemRepository};

    /// 域 D03 仓储访问器。
    pub trait WorkItemExt {
        /// `work_item` 集合名。
        const WORK_ITEMS: &'static str = "work_items";
        /// 财务执行负责人规则集合名。
        const FINANCE_RESPONSIBILITY_RULES: &'static str = "finance_responsibility_rules";

        /// 责任队列筛选条件类型（定义见 `repository::work_item`）。
        type WorkItemFilter;

        /// 获取 `work_item` 集合的 Repository。
        /// 返回 `WorkItemRepository<'_>`。
        fn work_items(&self) -> WorkItemRepository<'_>;

        /// 获取财务执行负责人规则 Repository。
        /// 返回 `FinanceResponsibilityRuleRepository<'_>`。
        fn finance_responsibility_rules(&self) -> FinanceResponsibilityRuleRepository<'_>;
    }

    impl WorkItemExt for Database {
        type WorkItemFilter = WorkItemFilter;

        fn work_items(&self) -> WorkItemRepository<'_> {
            WorkItemRepository::new(self, Self::WORK_ITEMS)
        }

        fn finance_responsibility_rules(&self) -> FinanceResponsibilityRuleRepository<'_> {
            FinanceResponsibilityRuleRepository::new(self, Self::FINANCE_RESPONSIBILITY_RULES)
        }
    }
}

pub use approval_integration::ApprovalIntegrationExt;
pub use bpm::BpmExt;
pub use document_registry::DocumentRegistryExt;
pub use work_item::WorkItemExt;

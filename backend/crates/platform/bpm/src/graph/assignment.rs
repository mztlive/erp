//! 运行图只采用实例冻结人员，不查询当前负责人。
use std::collections::HashSet;

use super::DefinitionGraph;
use crate::model::node_definition::AUTO_SKIP;
use crate::model::{
    ApprovalAssigneeBindingSource, ApprovalInstanceAssignee, ApprovalNodeDefinition, ApprovalProcessInstance,
    AssigneeResolution, ModelError, ModelResult,
};

impl DefinitionGraph {
    /// 用实例绑定还原动态节点的冻结指派或跳过结果，不重新解析动态规则。
    /// 定义版本、归属、节点绑定、规则或参与名单不匹配时返回错误。
    pub fn with_frozen_assignees(
        mut self,
        instance: &ApprovalProcessInstance,
        bindings: &[ApprovalInstanceAssignee],
    ) -> ModelResult<Self> {
        if self.definition.base.id != instance.process_definition_id.as_ref()
            || self.definition.definition_version != instance.definition_version
            || bindings.len() != self.nodes.len()
        {
            return Err(ModelError::INSTANCE_ASSIGNMENT_DEFINITION_MISMATCH);
        }

        self.validate_node_identities()?;
        let mut seen_ids = HashSet::with_capacity(bindings.len());
        let instance_id = instance.typed_id();
        for node in &mut self.nodes {
            let mut matches = bindings.iter().filter(|binding| binding.node_key == node.node_key);
            let (Some(binding), None) = (matches.next(), matches.next()) else {
                return Err(ModelError::INVALID_INSTANCE_ASSIGNMENT_COUNT);
            };
            binding.ensure_unchanged_from_definition()?;
            if binding.process_instance_id != instance_id {
                return Err(ModelError::INSTANCE_ASSIGNMENT_OWNER_MISMATCH);
            }
            if !seen_ids.insert(binding.base.id.as_str()) {
                return Err(ModelError::DUPLICATE_INSTANCE_BINDING_ID);
            }
            apply_frozen_node_binding(node, binding, instance)?;
        }
        Ok(self)
    }
}

fn apply_frozen_node_binding(
    node: &mut ApprovalNodeDefinition,
    binding: &ApprovalInstanceAssignee,
    instance: &ApprovalProcessInstance,
) -> ModelResult<()> {
    if binding.assignment_source == ApprovalAssigneeBindingSource::AutoSkipped {
        if node.assignee_rule.is_none() || node.missing_assignee_policy.as_deref() != Some(AUTO_SKIP) {
            return Err(ModelError::NODE_CANNOT_SKIP);
        }
        node.assignee_participant_id = None;
        node.resolution = None;
        node.resolved_skipped = true;
        node.skip_reason.clone_from(&binding.skip_reason);
    } else if let Some(rule) = &node.assignee_rule {
        let resolution = binding
            .resolution
            .as_ref()
            .filter(|r| &r.rule == rule && resolution_matches_instance(r, instance))
            .ok_or(ModelError::INVALID_FROZEN_ASSIGNMENT_RESOLUTION)?;
        node.assignee_participant_id.clone_from(&binding.current_assignee_participant_id);
        node.assignee_label_snapshot.clone_from(&resolution.participant_name);
        node.resolution = Some(resolution.clone());
        node.resolved_skipped = false;
        node.skip_reason = None;
    } else if binding.resolution.is_some()
        || Some(node.assignee()?) != binding.current_assignee_participant_id.as_ref()
    {
        return Err(ModelError::SPECIFIC_ASSIGNEE_BINDING_MISMATCH);
    }

    if node.additional_assignees != binding.additional_assignees {
        return Err(ModelError::INSTANCE_ASSIGNEE_SET_MISMATCH);
    }
    node.validate_assignment()
}

pub(crate) fn resolution_matches_instance(
    resolution: &AssigneeResolution,
    instance: &ApprovalProcessInstance,
) -> bool {
    resolution.subject_id == instance.started_by.as_str()
        || resolution.subject_id == instance.subject.subject_id()
}

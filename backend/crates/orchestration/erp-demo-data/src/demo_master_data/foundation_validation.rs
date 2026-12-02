//! 在基础写入前校验完整审批政策、岗位引用及岗位分离。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_core::AccountKind;
use erp_identity::PermissionSet;
use erp_permissions::Permission;
use erp_workflow::ports::WorkflowAuthorizationPort;
use erp_workflow::service::approval::business_adapter::ensure_separation_of_duties;
use erp_workflow::service::approval::policy::{
    ALL_DOCUMENT_TYPES, ApprovalRequirement, policy_of, require_process_required,
};
use persistence_core::ReadExecutor;

use super::accounts::PreparedAccounts;
use super::spec::{FoundationFile, document_type};
use super::{DemoMasterDataProcess, spec};
use crate::errors::formatting::demo_master_data as error_message;
use crate::errors::messages::demo_master_data as messages;
use crate::{Error, Result};

impl FoundationFile {
    // 在准备演示环境前检查岗位、部门、责任及审批定义是否覆盖当前工作流政策，拒绝重复身份、缺失引用、错误单据类型或岗位分离冲突。
    pub(super) fn validate(&self) -> Result<()> {
        let keys = self.accounts.iter().map(|row| row.key.as_str()).collect::<HashSet<_>>();
        let logins = self.accounts.iter().map(|row| row.account.as_str()).collect::<HashSet<_>>();
        if keys.len() != self.accounts.len() || logins.len() != self.accounts.len() {
            return Err(messages::position_key_duplicate());
        }
        self.validate_account_references(&keys, &logins)?;

        if self.required_permissions.len() != keys.len() {
            return Err(messages::position_permission_required());
        }
        for (key, permissions) in &self.required_permissions {
            if !keys.contains(key.as_str()) || permissions.is_empty() {
                return Err(Error::ValidationError(error_message!(permission_position_invalid, key = key)));
            }
            for permission in permissions {
                Permission::parse(permission)?;
            }
        }

        let mut types = HashSet::new();
        for approval in &self.approvals {
            let kind = document_type(&approval.document_type)?;
            if !types.insert(kind) || policy_of(kind)?.requirement() != ApprovalRequirement::ProcessRequired {
                return Err(Error::ValidationError(error_message!(
                    approval_duplicate,
                    approval.document_type
                )));
            }
            if !keys.contains(approval.submitter.as_str())
                || approval.nodes.is_empty()
                || approval.nodes.iter().any(|node| !keys.contains(node.assignee.as_str()))
            {
                return Err(Error::ValidationError(error_message!(
                    approval_position_missing,
                    approval.document_type
                )));
            }
            let policy = require_process_required(kind)?;
            let assignees = approval.nodes.iter().map(|node| node.assignee.clone()).collect::<Vec<_>>();
            ensure_separation_of_duties(policy.separation_of_duties_policy, &approval.submitter, &assignees)?;
        }

        for kind in ALL_DOCUMENT_TYPES {
            if policy_of(kind)?.requirement() == ApprovalRequirement::ProcessRequired
                && !types.contains(&kind)
            {
                return Err(Error::ValidationError(error_message!(approval_missing, kind.as_str())));
            }
        }
        Ok(())
    }

    // 确认责任配置和业务范围引用的都是已声明且只有一个主属部门的账号，避免后续生成无法解析实际归属。
    fn validate_account_references(&self, keys: &HashSet<&str>, logins: &HashSet<&str>) -> Result<()> {
        for login in [
            &self.customer_owner_account,
            &self.supplier_maintainer_account,
            &self.product_maintainer_account,
            &self.warehouse_handler_account,
        ] {
            if !logins.contains(login.as_str()) {
                return Err(Error::ValidationError(error_message!(owner_invalid, login = login)));
            }
        }
        if !keys.contains(self.procurement_responsibility_owner.as_str())
            || self.finance_responsibilities.iter().any(|rule| !keys.contains(rule.owner.as_str()))
        {
            return Err(messages::keys_contains_procurement_responsibility_owner_invalid());
        }

        for login in logins {
            let count = self
                .departments
                .iter()
                .flat_map(|department| &department.accounts)
                .filter(|account| account.as_str() == *login)
                .count();
            if count != 1 {
                return Err(Error::ValidationError(error_message!(count_invalid, login = login)));
            }
        }

        let defaults = &self.person_scope_defaults;
        for login in defaults
            .self_accounts
            .iter()
            .chain(&defaults.department_accounts)
            .chain(defaults.company_resources.keys())
        {
            if !logins.contains(login.as_str()) {
                return Err(Error::ValidationError(error_message!(scope_invalid, login = login)));
            }
        }
        Ok(())
    }
}

impl<A: WorkflowAuthorizationPort> DemoMasterDataProcess<A> {
    // 逐项核验已准备账号的启用角色是否授予演示动作；缺权限时指出账号和动作，不覆盖人工撤权，身份或策略读取失败立即停止。
    pub(super) async fn validate_demo_permissions(&self, accounts: &PreparedAccounts) -> Result<()> {
        let service = &self.authorization;
        for account in &spec::foundation_spec().accounts {
            let user = accounts.by_key.get(&account.key).ok_or_else(|| {
                Error::NotFound(error_message!(validate_demo_permissions_not_found, account.account))
            })?;
            let required = spec::foundation_spec().required_permissions[&account.key]
                .iter()
                .map(Permission::parse)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let actor = AuditActor::new(user.clone(), account.account.clone(), AccountKind::Admin);
            let granted = service
                .permissions(&actor, &required, &mut ReadExecutor::default())
                .await?
                .map(|qualified| qualified.permissions())
                .unwrap_or_default();
            if let Some(permission) = granted.missing_from(&PermissionSet::new(required)).into_vec().first() {
                return Err(Error::Forbidden(error_message!(
                    permission_missing,
                    account.account,
                    permission = permission
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use erp_workflow::DocumentType;

    use super::*;

    /// 每例重新解析声明，避免修改全局规格。
    fn spec() -> FoundationFile {
        serde_json::from_str(include_str!("dev-foundation.json")).unwrap()
    }

    #[test]
    fn current_foundation_covers_every_required_policy() {
        spec().validate().unwrap();
    }

    #[test]
    fn missing_duplicate_and_no_approval_types_are_rejected() {
        let mut missing = spec();
        missing.approvals.pop();
        assert!(missing.validate().is_err());

        let mut duplicate = spec();
        duplicate.approvals[1].document_type = duplicate.approvals[0].document_type.clone();
        assert!(duplicate.validate().is_err());

        let mut forbidden = spec();
        forbidden.approvals[0].document_type = "supplier_payment".into();
        assert!(forbidden.validate().is_err());
    }

    #[test]
    fn broken_responsibility_and_submitter_collision_are_rejected() {
        let mut missing = spec();
        missing.procurement_responsibility_owner = "missing".into();
        assert!(missing.validate().is_err());

        let mut collision = spec();
        let approval =
            collision.approvals.iter_mut().find(|row| row.document_type == "purchase_order").unwrap();
        approval.nodes[0].assignee = approval.submitter.clone();
        assert!(collision.validate().is_err());

        let mut missing_department = spec();
        missing_department.departments.clear();
        assert!(missing_department.validate().is_err());
    }

    #[test]
    fn foundation_uses_document_submitter_policy() {
        for kind in ALL_DOCUMENT_TYPES {
            if policy_of(kind).unwrap().requirement() != ApprovalRequirement::ProcessRequired {
                continue;
            }
            let mut spec = spec();
            let approval = spec.approvals.iter_mut().find(|row| row.document_type == kind.as_str()).unwrap();
            approval.submitter = approval.nodes[0].assignee.clone();
            let allows_submitter = matches!(
                kind,
                DocumentType::SalesOrder
                    | DocumentType::VoucherSalesOrder
                    | DocumentType::SalesChangeOrder
                    | DocumentType::SalesReturnCase
                    | DocumentType::PurchaseReturnOrder
            );
            assert_eq!(spec.validate().is_ok(), allows_submitter, "{kind:?}");
        }
    }
}

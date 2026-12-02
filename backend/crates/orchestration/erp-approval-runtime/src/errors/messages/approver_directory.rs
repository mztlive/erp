use crate::Error;

pub(crate) fn approval_missing() -> Error {
    Error::ConflictError("原审批路线缺失，请联系管理员".into())
}

pub(crate) const APPROVAL_OWNER_MISSING: &str = "审批负责人缺少审批读取或决定权限，请联系管理员配置角色";
pub(crate) const APPROVAL_OWNER_NOT_FOUND: &str = "审批负责人账号不存在或已停用，请调整负责人";
pub(crate) fn approval_result_conflict() -> Error {
    Error::ConflictError("原审批结果与本次提交不符，请核对单据的审批记录".into())
}

pub(crate) const APPROVAL_STEP_DISALLOWED: &str = "该审批步骤已指定人员，不能改由组织负责人审批";
pub(crate) fn approval_submission_result_not_found() -> Error {
    Error::ConflictError("找不到原审批提交结果，请先刷新单据确认审批状态".into())
}

pub(crate) const APPROVER_SOURCE_UNSUPPORTED: &str = "此审批人来源不支持动态解析";
pub(crate) const CONFIGURATION_APPROVER_NOT_CONFIGURED: &str = "未配置兜底审批人，请检查审批流程配置";
pub(crate) const CONFIGURATION_PROCUREMENT_NOT_CONFIGURED: &str = "未配置原采购负责人缺失策略";
pub(crate) const ORGANIZATION_OWNER_INVALID: &str = "该组织尚未指定负责人，请联系管理员设置审批负责人";
pub(crate) const PROCUREMENT_OWNER_UNSUPPORTED: &str = "此单据类型不支持原采购负责人审批";

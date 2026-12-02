//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const CUSTOMER_SOURCE_INVALID: &str = "客户没有来源关系";
    pub(crate) const CUSTOMER_UNSUPPORTED: &str = "客户不支持该授权事实";
}

pub(crate) mod customer {
    use crate::Error;

    pub(crate) const ASSIGNMENT_ROLE_INVALID: &str = "不再支持指定协作销售";
    pub(crate) const CREATE_CUSTOMER_DISALLOWED: &str = "创建客户时不能提交既有版本";
    pub(crate) const CREATE_STAGE_NOT_FOUND: &str = "负责销售账号不存在";
    pub(crate) const CUSTOMER_ASSIGNMENT_NORMALIZE_REQUIRED_TEXT: &str = "目标归属 ID 过长";
    pub(crate) const CUSTOMER_COMMAND_INVALID: &str = "客户资料命令操作无效";
    pub(crate) const CUSTOMER_COMMAND_REQUIRED: &str = "客户资料命令发起人不能为空";
    pub(crate) const CUSTOMER_COMMAND_RESULT_INVALID: &str = "客户资料命令结果不属于修订目标客户";
    pub(crate) const CUSTOMER_INVALID: &str = "该销售在此期间已负责该客户，请调整有效期";
    pub(crate) const CUSTOMER_NOT_FOUND: &str = "客户不存在";
    pub(crate) fn customer_not_found_or_inaccessible() -> Error {
        Error::NotFound("客户不存在或无权查看".into())
    }

    pub(crate) const CUSTOMER_NUMBER_DISALLOWED: &str = "新增客户时不能指定已有客户编号，请刷新后重试";
    pub(crate) const CUSTOMER_NUMBER_MISSING: &str = "修改客户资料时缺少客户编号，请刷新页面后重试";
    pub(crate) const CUSTOMER_NUMBER_REQUIRED: &str = "客户编号不能为空";
    pub(crate) const CUSTOMER_NUMBER_TOO_LONG: &str = "客户编号过长";
    pub(crate) const CUSTOMER_OWNER_MISMATCH: &str = "归属不属于该客户";
    pub(crate) fn customer_record_not_found() -> Error {
        Error::NotFound("找不到这条客户归属记录，请刷新后重新选择".into())
    }

    pub(crate) const CUSTOMER_REQUEST_FAILED: &str = "客户资料请求指纹计算失败";
    pub(crate) fn customer_resource_disallowed() -> Error {
        Error::ValidationError("客户访问器不能使用其他资源权限".into())
    }

    pub(crate) const CUSTOMER_SAVE_INVALID: &str = "客户资料保存信息不完整，请核对后重试";
    pub(crate) const CUSTOMER_SELECTION_DISALLOWED: &str = "修订客户不得选择复用其他主体";
    pub(crate) const CUSTOMER_SUBMISSION_INVALID: &str = "本次客户资料提交校验信息无效，请刷新页面后重试";
    pub(crate) fn customer_transaction_owner_mismatch() -> Error {
        Error::ValidationError("客户归属列表必须使用快照事务".into())
    }

    pub(crate) const CUSTOMER_TRANSACTION_REQUIRED: &str = "客户列表必须使用快照事务";
    pub(crate) fn detail_stage_customer_transaction_required() -> Error {
        Error::ValidationError("客户详情必须使用快照事务".into())
    }

    pub(crate) const END_DATE_REQUIRED: &str = "生效结束日期必须晚于生效开始日期";
    pub(crate) const END_DATE_RESTRICTED: &str = "结束负责关系只能缩短有效期，不能延后原结束日期";
    pub(crate) const ENSURE_OWNER_RETAINED_INVALID: &str = "至少保留一名有效负责销售，请先添加接任人员";
    pub(crate) const KEY_TOO_LONG: &str = "幂等键过长";
    pub(crate) const NORMALIZE_ASSIGNMENT_ID_NORMALIZE_REQUIRED_TEXT: &str = "目标归属 ID 不能为空";
    pub(crate) const OWNER_CUSTOMER_CHANGED: &str = "负责人变更必须通过客户归属操作提交";
    pub(crate) fn owner_primary_organization_invalid() -> Error {
        Error::ValidationError("所选负责人没有有效的主属组织，请先在组织与人员中补充".into())
    }

    pub(crate) const PARTY_IDENTITIES_BY_IDS_STD_NOT_FOUND: &str = "主体不存在";
    pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件标识过长，请重新选择付款条件";
    pub(crate) const REASON_REQUIRED: &str = "调整原因不能为空";
    pub(crate) const REASON_TOO_LONG: &str = "调整原因过长";
    pub(crate) fn require_assignment_not_found() -> Error {
        Error::NotFound("负责销售账号不存在".into())
    }

    pub(crate) const REVISION_INVALID: &str = "资料版本无效，请刷新页面后重试";
    pub(crate) fn selection_organization_invalid() -> Error {
        Error::ValidationError("请选择一个组织后再勾选包含下级组织".into())
    }

    pub(crate) const STAFF_REQUIRED: &str = "销售人员不能为空";
    pub(crate) const STAFF_TOO_LONG: &str = "销售人员标识过长";
    pub(crate) const START_DATE_OWNER_MISMATCH: &str = "新归属开始日期必须晚于旧归属开始日期，请调整生效日期";
    pub(crate) const SUBMISSION_NUMBER_INVALID: &str =
        "本次提交编号已用于其他客户资料操作，请核对客户信息后重新提交";
    pub(crate) const SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
    pub(crate) const UPDATE_REVISION_INVALID: &str = "当前资料已有更新版本，请刷新核对后再试";
    pub(crate) fn user_customer_forbidden() -> Error {
        Error::Forbidden("当前用户不在该客户的授权范围内".into())
    }

    // 客户状态阻断。
    pub(crate) const CUSTOMER_DISABLED_BLOCKS_NEW_BUSINESS: &str = "客户已停用，请先恢复客户后再发起新业务";

    pub(crate) const ASSIGNMENT_EXISTING_RECORD_FORBIDDEN: &str =
        "新分配客户归属时不能指定已有归属记录，请刷新后重试";

    pub(crate) const NEW_ASSIGNMENT_VERSION_FORBIDDEN: &str = "新分配客户归属时无需提供版本号，请刷新后重试";

    pub(crate) const ASSIGNMENT_SELLER_REQUIRED: &str = "分配客户归属时请选择销售人员";

    pub(crate) const ASSIGNMENT_ROLE_REQUIRED: &str = "分配客户归属时请选择归属角色";

    pub(crate) const ASSIGNMENT_START_DATE_REQUIRED: &str = "分配客户归属时请填写生效开始日期";

    pub(crate) const END_ASSIGNMENT_SELLER_FORBIDDEN: &str = "结束客户归属时无需填写销售人员，请刷新后重试";

    pub(crate) const END_ASSIGNMENT_ROLE_FORBIDDEN: &str = "结束客户归属时无需填写归属角色，请刷新后重试";

    pub(crate) const END_ASSIGNMENT_START_DATE_FORBIDDEN: &str =
        "结束客户归属时无需填写生效开始日期，请刷新后重试";

    pub(crate) const END_ASSIGNMENT_RECORD_REQUIRED: &str = "结束客户归属时请选择要结束的归属记录";

    pub(crate) const ASSIGNMENT_END_DATE_REQUIRED: &str = "结束客户归属时请填写生效结束日期";

    pub(crate) const END_ASSIGNMENT_VERSION_REQUIRED: &str = "结束客户归属时缺少版本号，请刷新页面后重试";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn identities_by_ids_failed() -> Error {
        Error::Internal("主体端口未接线".into())
    }

    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }
}

pub(crate) mod scope {
    use crate::Error;

    pub(crate) fn customer_invalid() -> Error {
        Error::ValidationError("客户总数超限".into())
    }

    pub(crate) fn customer_query_mismatch() -> Error {
        Error::ValidationError("客户查询模型不匹配".into())
    }

    pub(crate) const CUSTOMER_QUERY_LIMIT: &str = "客户查询超过上限，请收窄组织或负责人条件";

    pub(crate) const ORGANIZATION_MEMBER_LIMIT: &str = "组织成员超过查询上限，请收窄组织筛选";
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("客户不存在".into())
    }
}

//! 按业务能力管理的错误文案。

pub(crate) mod company {
    use crate::Error;

    pub(crate) fn try_from_not_found() -> Error {
        Error::NotFound("公司主体不存在".into())
    }

    pub(crate) fn deposit_payer_missing() -> erp_identity::Error {
        erp_identity::Error::NotFound("我方付款主体不存在".into())
    }

    pub(crate) fn deposit_payer_inactive() -> erp_identity::Error {
        erp_identity::Error::BusinessLogicError("预存款付款主体必须是有效的我方公司".into())
    }
}

pub(crate) mod directory {
    use crate::Error;

    pub(crate) fn data_scope_changed() -> Error {
        Error::ConflictError("DATA_SCOPE_CHANGED：数据范围已变化，请从第一页重新查询".into())
    }
}

pub(crate) mod identity_guard {
    use crate::Error;

    pub(crate) fn name_required() -> Error {
        Error::ValidationError("法定名称不能为空".into())
    }

    pub(crate) fn validation_transaction_required() -> Error {
        Error::Internal("主体身份校验必须位于写事务".into())
    }
}

pub(crate) mod party {
    use crate::Error;

    pub(crate) const ACCOUNT_INVALID: &str = "既有银行账户内容不可原地修改，请结束旧账户后新增账户";
    pub(crate) fn account_not_found() -> Error {
        Error::NotFound("银行账户不存在".into())
    }

    pub(crate) const ACCOUNT_NUMBER_REQUIRED: &str = "账户编号不能为空";
    pub(crate) const ACCOUNT_NUMBER_TOO_LONG: &str = "账户编号过长";
    pub(crate) fn address_not_found() -> Error {
        Error::NotFound("地址不存在".into())
    }

    pub(crate) const ADDRESS_REQUIRED: &str = "地址不能为空";
    pub(crate) const ADDRESS_TOO_LONG: &str = "地址过长";
    pub(crate) fn all_invalid() -> Error {
        Error::ValidationError("内建公司清单格式错误".into())
    }

    pub(crate) const BASE_IS_DELETED_IS_ACTIVE_INVALID: &str =
        "已有主体不可复用，请先核对其启停状态和主体类型";
    pub(crate) fn claims_expires_at_now_invalid() -> Error {
        Error::ValidationError("查看敏感资料的授权已失效，请刷新页面后重新申请查看".into())
    }

    pub(crate) const CLOSE_DATE_DISALLOWED: &str = "关闭日期不能早于生效开始日期";
    pub(crate) const COLLECTION_ACCOUNT_INVALID: &str = "主体存在多个当前默认收款账户，请先修复主数据";
    pub(crate) const COMPANY_DETAIL_SNAPSHOT_NOT_FOUND: &str = "主体不存在";
    pub(crate) fn contact_not_found() -> Error {
        Error::NotFound("联系人不存在".into())
    }

    pub(crate) const CONTACT_REQUIRED: &str = "联系人姓名不能为空";
    pub(crate) const CONTACT_TOO_LONG: &str = "联系人姓名过长";
    pub(crate) const CURRENT_REVISION_NAME_MISSING: &str = "该往来主体缺少当前名称资料，请联系管理员核对档案";
    pub(crate) fn data_failed() -> Error {
        Error::Internal("敏感数据加密初始化失败".into())
    }

    pub(crate) fn data_generate_failed() -> Error {
        Error::Internal("敏感数据随机数生成失败".into())
    }

    pub(crate) fn decrypt_data_failed() -> Error {
        Error::Internal("敏感数据解密初始化失败".into())
    }

    pub(crate) fn encrypt_data_failed() -> Error {
        Error::Internal("敏感数据加密失败".into())
    }

    pub(crate) const END_DATE_REQUIRED: &str = "生效结束日期必须晚于生效开始日期";
    pub(crate) const ENSURE_PARTY_INVALID: &str = "资料事实不属于指定主体";
    pub(crate) fn field_token_failed() -> Error {
        Error::Internal("敏感字段令牌序列化失败".into())
    }

    pub(crate) const LEGAL_NAME_CHARS_COUNT_INVALID: &str = "公司全称必填且不超过 256 字，别名不超过 32 个";
    pub(crate) const LIMIT_INVALID: &str = "主体修订号已达到上限";
    pub(crate) const LINE_NO_REQUIRED: &str = "联行号必须为 12 位数字";
    pub(crate) const MAINTENANCE_BLOCKED: &str = "请在公司主体维护中修改公司资料";
    pub(crate) const NAME_CHARS_COUNT_INVALID: &str = "公司简称或别名不能超过 128 字";
    pub(crate) fn name_conflict() -> Error {
        Error::ConflictError("该企业名称或信用代码已建档，请复用已有主体，不能重复创建".into())
    }

    pub(crate) const NAME_MISMATCH: &str = "名称或信用代码与已有主体不一致，请核对后再复用";
    pub(crate) fn name_missing() -> Error {
        Error::ConflictError("内建公司当前名称修订缺失".into())
    }

    pub(crate) const NAME_NOT_FOUND: &str = "找不到该往来主体的当前名称资料，请联系管理员核对档案";
    pub(crate) const NAME_REQUIRED: &str = "法定名称不能为空";
    pub(crate) const NAME_TOO_LONG: &str = "法定名称过长";
    pub(crate) const NEW_INVALID: &str = "手机号不能为空";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "户名不能为空";
    pub(crate) const NUMBER_CONFLICT: &str = "公司编号已被使用，请刷新后重试";
    pub(crate) const NUMBER_INVALID: &str = "公司编号不可修改";
    pub(crate) const NUMBER_REQUIRED: &str = "主体编号不能为空";
    pub(crate) const NUMBER_TOO_LONG: &str = "主体编号过长";
    pub(crate) const PARTY_BANK_ACCOUNT_NORMALIZE_REQUIRED_TEXT: &str = "户名过长";
    pub(crate) const PARTY_NAME_REQUIRED: &str = "银行名称不能为空";
    pub(crate) const PARTY_NAME_TOO_LONG: &str = "银行名称过长";
    pub(crate) const PARTY_NORMALIZE_REQUIRED_TEXT: &str = "账号不能为空";
    pub(crate) const ACCOUNT_NAME_TOO_LONG: &str = "账号过长";
    pub(crate) fn read_unreadable() -> Error {
        Error::ValidationError("无法读取这项敏感资料，请联系管理员核对资料".into())
    }

    pub(crate) const REASON_CHANGED: &str = "变更原因不能为空";
    pub(crate) const REASON_CHANGED_TOO_LONG: &str = "变更原因过长";
    pub(crate) const REVISION_BASE_IS_DELETED_INVALID: &str = "已有主体的当前资料不完整，请先修复主体资料";
    pub(crate) const REVISION_INVALID: &str = "所选资料版本不属于该往来主体，请刷新后重新选择";
    pub(crate) const REVISION_MISSING: &str = "缺少公司版本，请刷新后重试";
    pub(crate) fn sign_field_token_failed() -> Error {
        Error::Internal("敏感字段令牌签名初始化失败".into())
    }

    pub(crate) const SUPPLIER_BLOCKED: &str = "请在供应商资料页面修改该供应商的主体资料";
    pub(crate) const TRANSACTION_REQUIRED: &str = "公司回读必须使用快照事务";
    pub(crate) const UPDATE_REVISION_INVALID: &str = "当前资料已有更新版本，请刷新核对后再试";
    pub(crate) fn update_stage_not_found() -> Error {
        Error::NotFound("税务资料不存在".into())
    }

    pub(crate) const VALUE_CHARS_ALL_INVALID: &str = "税号只能包含字母和数字";
    pub(crate) const VALUE_CHARS_COUNT_INVALID: &str = "税号过长";
    pub(crate) const VALUE_INVALID: &str = "税号不能为空";
    pub(crate) const VALUE_LEN_CHARS_INVALID: &str = "统一社会信用代码必须是 18 位字母数字";
    pub(crate) fn verify_reveal_token_invalid() -> Error {
        Error::ValidationError("查看敏感资料的凭证无效，请重新打开该资料页面".into())
    }

    pub(crate) fn verify_signature_field_token_failed() -> Error {
        Error::Internal("敏感字段令牌验签初始化失败".into())
    }

    pub(crate) const BANK_ACCOUNT_VERSION: &str = "账户版本";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }

    pub(crate) fn supplier_role_failed() -> Error {
        Error::Internal("供应商角色端口未接线".into())
    }
}

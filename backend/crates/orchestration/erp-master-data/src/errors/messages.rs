//! 按业务能力管理的错误文案。

pub(crate) mod customer_profile {
    use crate::Error;

    pub(crate) fn customer_conflict() -> Error {
        Error::ConflictError(
            "该企业已建立客户档案，请联系有权限的人员添加负责销售；停用或删除的客户须先恢复".into(),
        )
    }

    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("客户关联主体不存在".into())
    }

    pub(crate) fn customer_unsupported() -> Error {
        Error::ValidationError("客户资料不支持此操作，请从客户详情重新选择".into())
    }

    pub(crate) fn name_conflict() -> Error {
        Error::ConflictError("名称或信用代码对应多个主体，请先核对并处理重复主体".into())
    }

    pub(crate) fn number_customer_conflict() -> Error {
        Error::ConflictError("本次操作编号已用于另一项客户资料办理，请核对原操作记录".into())
    }

    pub(crate) fn reuse_identity_conflict() -> Error {
        Error::ConflictError("已有主体的当前资料不完整，请先修复主体资料".into())
    }

    pub(crate) fn reuse_identity_customer_conflict() -> Error {
        Error::ConflictError("该企业已有主体资料但尚未建立客户档案。请勾选“复用已有企业资料”后提交，原有名称、信用代码和联系方式等资料将予以保留".into())
    }

    pub(crate) fn selection_customer_invalid() -> Error {
        Error::ValidationError("未选择要修订的客户，请返回客户列表重新选择".into())
    }
}

pub(crate) mod handover_common {
    use crate::Error;

    pub(crate) fn number_missing() -> Error {
        Error::ValidationError("缺少本次交接的操作编号，请重新打开交接页面".into())
    }
}

pub(crate) mod offering_handover {
    pub(crate) const MAINTENANCE_NOT_FOUND: &str = "目标账号不存在、已失效或不具备供给维护资格";
}

pub(crate) mod product_handover {
    pub(crate) const PRODUCT_MAINTENANCE_NOT_FOUND: &str = "目标账号不存在、已失效或不具备商品维护资格";
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn account_not_found() -> Error {
        Error::NotFound("银行账户不存在".into())
    }

    pub(crate) fn address_not_found() -> Error {
        Error::NotFound("地址不存在".into())
    }

    pub(crate) fn contact_not_found() -> Error {
        Error::NotFound("联系人不存在".into())
    }

    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("客户不存在".into())
    }

    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商不存在".into())
    }

    pub(crate) fn system_time_invalid() -> Error {
        Error::Internal("系统时间非法".into())
    }
}

pub(crate) mod supplier_profile {
    use crate::Error;

    pub(crate) const APPLY_CAPABILITY_HANDOVER_NOT_FOUND: &str = "供给能力不存在";
    pub(crate) fn attachment_invalid() -> Error {
        Error::ValidationError("资质附件敏感级别不足，请按敏感资料重新上传".into())
    }

    pub(crate) fn attachment_not_found() -> Error {
        Error::NotFound("资质附件不存在，请先上传文件".into())
    }

    pub(crate) fn create_supplier_disallowed() -> Error {
        Error::ValidationError("创建供应商时不能提交清空既有资料的意图".into())
    }

    pub(crate) fn import_invalid() -> Error {
        Error::ValidationError("每次导入应为 1–500 行".into())
    }

    pub(crate) fn import_number_conflict() -> Error {
        Error::ConflictError("该导入编号已用于其他供应商资料操作，请核对后重新提交".into())
    }

    pub(crate) fn load_party_for_update_supplier_not_found() -> Error {
        Error::NotFound("供应商关联主体不存在".into())
    }

    pub(crate) fn maintenance_collection_invalid() -> Error {
        Error::ValidationError("请先维护默认收款银行账户".into())
    }

    pub(crate) fn maintenance_owner_invalid() -> Error {
        Error::ValidationError("请先维护负责人的有效主属组织".into())
    }

    pub(crate) fn payment_blocked() -> Error {
        Error::BusinessLogicError("签约或付款主体已停用".into())
    }

    pub(crate) fn payment_maintenance_required() -> Error {
        Error::ValidationError("签约和付款主体必须是已维护的公司主体".into())
    }

    pub(crate) fn payment_not_found() -> Error {
        Error::NotFound("签约或付款主体不存在".into())
    }

    pub(crate) fn prepare_capability_toggles_failed() -> Error {
        Error::Internal("能力计划与已加载事实不一致".into())
    }

    pub(crate) fn prepare_qualification_changes_failed() -> Error {
        Error::Internal("资质停用计划与已加载事实不一致".into())
    }

    pub(crate) fn qualifications_failed() -> Error {
        Error::Internal("资质计划与已加载事实不一致".into())
    }

    pub(crate) fn request_mismatch() -> Error {
        Error::Internal("资质请求与计划不一致".into())
    }

    pub(crate) const RESULT_INVALID: &str = "能力交接结果类型无效";
    pub(crate) const REVISION_CHANGED: &str = "能力责任或版本已变化，请刷新后重试";
    pub(crate) fn selection_owner_invalid() -> Error {
        Error::ValidationError("请选择供给能力负责人".into())
    }

    pub(crate) fn selection_supplier_invalid() -> Error {
        Error::ValidationError("请选择供应商维护人".into())
    }

    pub(crate) fn supplier_blocked() -> Error {
        Error::BusinessLogicError("供应商关联主体已停用".into())
    }

    pub(crate) fn supplier_disallowed() -> Error {
        Error::BusinessLogicError("供应商已停用，不能修订资料".into())
    }

    pub(crate) fn supplier_invalid() -> Error {
        Error::ValidationError("当前填写的敏感资料不属于这家供应商，请重新打开资料后编辑".into())
    }

    pub(crate) const SUPPLIER_MAINTENANCE_NOT_FOUND: &str = "目标账号不存在、已失效或不具备供应商维护资格";
    pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商不存在";
    pub(crate) const SUPPLIER_RESULT_INVALID: &str = "供应商交接结果类型无效";
    pub(crate) const SUPPLIER_REVISION_CHANGED: &str = "供应商责任或版本已变化，请刷新后重试";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const IMPORT_ROW_ALREADY_COMPLETED: &str = "供应商已导入，本行未重复写入";
    pub(crate) const IMPORT_ROW_DUPLICATE_SUPPLIER: &str = "系统已有同名供应商，本行未写入";
}

pub(crate) mod warehouse {
    use crate::Error;

    pub(crate) fn product_specification_not_found() -> Error {
        Error::NotFound("该商品规格不存在，请刷新后重新选择".into())
    }

    pub(crate) fn warehouse_not_found() -> Error {
        Error::NotFound("仓库不存在".into())
    }
}

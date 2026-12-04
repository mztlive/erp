//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    use crate::Error;

    pub(crate) const CONTRACT_KEY_MISSING: &str = "合同主键缺失";
    pub(crate) const CONTRACT_QUERY_INVALID: &str = "合同查询凭证的资源、集合或输出不符";
    pub(crate) const CONTRACT_REVISION_MISSING: &str = "合同缺少业务版本";
    pub(crate) const CONTRACT_SOURCE_INVALID: &str = "合同历史参与来源集合无效";
    pub(crate) const CONTRACT_UNSUPPORTED: &str = "合同不支持该授权事实";
    pub(crate) const CUSTOMER_NOT_FOUND_OR_INACCESSIBLE: &str = "客户不存在或无权访问";
    pub(crate) fn permission_resource_invalid() -> Error {
        Error::ValidationError("权限资源与对象访问器不符".into())
    }

    pub(crate) const RELATION_CONTRACT_SOURCE_INVALID: &str = "合同本体没有来源授权关系";
}

pub(crate) mod contract {
    use crate::Error;

    pub(crate) fn contract_conflict() -> Error {
        Error::ConflictError("合同已被修改，请刷新后重新核对共享人员".into())
    }

    pub(crate) const CONTRACT_CONTRACT_REQUIRED: &str = "合同负责销售不能为空";
    pub(crate) const CONTRACT_CUSTOMER_MISMATCH: &str = "合同引用的客户、身份或编号不匹配";
    pub(crate) const CONTRACT_DISALLOWED: &str = "已终止或已到期的合同不允许修改";
    pub(crate) const CONTRACT_INVALID: &str = "一份合同最多共享给100名销售";
    pub(crate) fn contract_not_found() -> Error {
        Error::NotFound("合同不存在".into())
    }

    pub(crate) fn contract_not_found_or_inaccessible() -> Error {
        Error::NotFound("合同不存在或无权修改".into())
    }

    pub(crate) const CONTRACT_NUMBER_REQUIRED: &str = "合同编号不能为空";
    pub(crate) const CONTRACT_NUMBER_TOO_LONG: &str = "合同编号过长";
    pub(crate) const CONTRACT_REQUIRED: &str = "合同有效期止必须晚于有效期起";
    pub(crate) const CONTRACT_REVISION_MUST_BE_POSITIVE: &str = "合同版本号必须为正整数";
    pub(crate) const CONTRACT_REVISION_OVERFLOW: &str = "合同版本号溢出";
    pub(crate) const CONTRACT_REVISION_UNSUPPORTED: &str = "合同版本是不可变修订，不支持更新";
    pub(crate) fn contract_scope_limit_exceeded() -> Error {
        Error::ValidationError("合同基础范围超过上限，请收窄客户、组织、合同号或状态条件".into())
    }

    pub(crate) fn contract_selection_required() -> Error {
        Error::ValidationError("归档合同必须明确选择我方结算主体".into())
    }

    pub(crate) const CONTRACT_STAFF_INVALID: &str = "请先核对并补齐合同负责销售，再调整共享人员";
    pub(crate) const CONTRACT_TRANSACTION_REQUIRED: &str = "合同列表必须使用快照事务";
    pub(crate) fn customer_contract_blocked() -> Error {
        Error::BusinessLogicError("客户已停用，禁止归档新合同".into())
    }

    pub(crate) const CUSTOMER_NAME_REQUIRED: &str = "客户名称不能为空";
    pub(crate) const CUSTOMER_NAME_TOO_LONG: &str = "客户名称过长";
    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("客户不存在".into())
    }

    pub(crate) const ENTITY_NORMALIZE_REQUIRED_TEXT: &str = "负责销售账号过长";
    pub(crate) const INVOICING_REQUIRED: &str = "开票类型不能为空";
    pub(crate) const INVOICING_TOO_LONG: &str = "开票类型过长";
    pub(crate) const LOAD_CONTRACT_DETAIL_CONTRACT_NOT_FOUND_OR_INACCESSIBLE: &str = "合同不存在或无权查看";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "税点不能为空";
    pub(crate) const NORMALIZED_ORGANIZATION_INVALID: &str = "勾选包含下级组织时，请先选择一个组织";
    pub(crate) fn organization_invalid() -> Error {
        Error::ValidationError("勾选包含下级组织时，请先选择一个组织".into())
    }

    pub(crate) fn organization_query_exceeded() -> Error {
        Error::ValidationError("组织成员超过查询上限，请收窄组织筛选".into())
    }

    pub(crate) const PAYMENT_NAME_REQUIRED: &str = "付款条件名称不能为空";
    pub(crate) const PAYMENT_NAME_TOO_LONG: &str = "付款条件名称过长";
    pub(crate) const PAYMENT_REQUIRED: &str = "付款条件代码不能为空";
    pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件代码过长";
    pub(crate) fn require_active_sales_not_found() -> Error {
        Error::NotFound("共享销售账号不存在".into())
    }

    pub(crate) const SETTLEMENT_NAME_REQUIRED: &str = "结算主体名称不能为空";
    pub(crate) const SETTLEMENT_NAME_TOO_LONG: &str = "结算主体名称过长";
    pub(crate) fn settlement_required() -> Error {
        Error::ValidationError("我方结算主体必须是启用且资料完整的我方公司".into())
    }

    pub(crate) const SNAPSHOT_NORMALIZE_REQUIRED_TEXT: &str = "税点过长";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const USER_LEN_INVALID: &str = "共享销售账号无效";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) const AI_NOT_CONFIGURED: &str = "AI_NOT_CONFIGURED";
    pub(crate) fn attachment_failed() -> Error {
        Error::Internal("附件端口未接线".into())
    }

    pub(crate) fn contract_failed() -> Error {
        Error::Internal("合同参与端口未接线".into())
    }

    pub(crate) const CONTRACT_FIELD_NOT_CONFIGURED: &str = "合同字段提取服务尚未配置，请联系管理员配置后重试";
    pub(crate) const CONTRACT_SERVICE_NOT_CONFIGURED: &str = "合同识别服务尚未配置，请联系管理员配置后重试";
    pub(crate) fn customer_failed() -> Error {
        Error::Internal("客户端口未接线".into())
    }

    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) const OCR_NOT_CONFIGURED: &str = "OCR_NOT_CONFIGURED";
    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }
}

pub(crate) mod recognition {
    use crate::Error;

    pub(crate) const CODE_CREDIT_AS_DEREF_ERROR: &str = "未找到对应主体，请核对名称或确认创建客户";
    pub(crate) fn contract_conflict() -> Error {
        Error::ConflictError("合同正在识别，请稍后查看结果".into())
    }

    pub(crate) const CONTRACT_EXCEEDED: &str = "合同页数不完整或超过 200 页，请检查文件";
    pub(crate) const IDENTITY_CONFLICT: &str = "IDENTITY_CONFLICT";
    pub(crate) fn import_request_conflict() -> Error {
        Error::ConflictError("导入请求已用于另一份文件或业务上下文，请重新发起导入".into())
    }

    pub(crate) fn import_request_invalid() -> Error {
        Error::ValidationError("导入请求无效，请刷新后重试".into())
    }

    pub(crate) fn import_task_not_found_or_inaccessible() -> Error {
        Error::NotFound("导入任务不存在或无权查看".into())
    }

    pub(crate) const INVALID_CONFIRMATION: &str = "INVALID_CONFIRMATION";
    pub(crate) const INVALID_PDF: &str = "INVALID_PDF";
    pub(crate) const MASTER_AMBIGUOUS: &str = "MASTER_AMBIGUOUS";
    pub(crate) const MASTER_NOT_FOUND: &str = "MASTER_NOT_FOUND";
    pub(crate) const NAME_DATA_UNAVAILABLE: &str = "名称对应多个主数据，无法自动选择，请先整理主数据";
    pub(crate) const OCR_METADATA: &str = "OCR_METADATA";
    pub(crate) const PAGE_COVERAGE: &str = "PAGE_COVERAGE";
    pub(crate) const PAGE_UNREADABLE: &str = "PAGE_UNREADABLE";
    pub(crate) const PDF_CONTRACT_EXCEEDED: &str = "请上传未加密且不超过 200 页的合同 PDF";
    pub(crate) const PDF_PARSE_UNAVAILABLE: &str = "PDF 无法解析，请上传完整文件";
    pub(crate) fn result_revision_changed() -> Error {
        Error::ConflictError("识别结果或版本已变化，请刷新后确认".into())
    }

    pub(crate) const SERVICE_REVISION_ERROR: &str = "识别服务未返回版本信息，请联系管理员";
    pub(crate) fn status_next_conflict() -> Error {
        Error::ConflictError("识别阶段已变化，请刷新查看结果".into())
    }

    pub(crate) fn task_conflict() -> Error {
        Error::ConflictError("任务未在识别中，请刷新查看结果".into())
    }

    pub(crate) fn task_mismatch() -> Error {
        Error::ConflictError("此任务已归档，确认内容不一致，请刷新查看结果".into())
    }

    pub(crate) const USIZE_TRY_FROM_PAGE_ERROR: &str = "页面无法完整识别，请上传清晰、完整的合同";
    pub(crate) const VERSION_FIELDS_VALUES_ERROR: &str = "确认内容无效，请检查字段或刷新重试";

    pub(crate) fn identity_credit_mismatch(
        legal_name: &str,
        existing: &str,
        name: &str,
        code: &str,
    ) -> String {
        format!(
            "系统已有“{}”的主体档案，登记的统一社会信用代码为“{existing}”；本次为“{name}”填写的是“{code}”，两者不一致，暂不能继续导入。请核对合同原文；填写有误请修改导入信息，已有档案有误请联系管理员核实更正",
            legal_name,
        )
    }

    pub(crate) fn identity_credit_missing(legal_name: &str, code: &str) -> String {
        format!(
            "系统已有“{}”的主体档案，但未登记统一社会信用代码；本次填写的是“{code}”，暂时无法确认是否为同一主体。请联系管理员核实并补全已有档案后重试",
            legal_name,
        )
    }

    pub(crate) fn identity_credit_ambiguous(name: &str, code: &str) -> String {
        format!(
            "系统查到多个相关主体档案，但均未登记本次为“{name}”填写的信用代码“{code}”，无法确定对应关系。请核对填写内容；确认无误后，请联系管理员核实已有档案"
        )
    }

    pub(crate) const SUPPORTED_INVOICE_TYPE_REQUIRED: &str = "请选择支持的开票类型";

    pub(crate) const SUPPORTED_TAX_POINT_REQUIRED: &str = "请选择支持的税率";

    pub(crate) const VALIDITY_END_BEFORE_START: &str = "有效期止不能早于生效日期";

    pub(crate) const CONTRACT_FIELD_REQUIRED: &str = "合同缺少必需信息，请补充后确认";

    pub(crate) const CONTRACT_DATE_INVALID: &str = "日期格式无效，请填写有效日期";

    pub(crate) const SUPPORTED_PAYMENT_TERMS_REQUIRED: &str = "请选择支持的付款条件";
}

pub(crate) mod template {
    use crate::Error;

    pub(crate) fn binding_contract_conflict() -> Error {
        Error::ConflictError("该公司已绑定其他合同编号组，请沿用原编号组".into())
    }

    pub(crate) fn contract_blocked() -> Error {
        Error::BusinessLogicError("本年度合同流水已用完，请联系管理员".into())
    }

    pub(crate) fn contract_invalid() -> Error {
        Error::ValidationError("合同流水超限".into())
    }

    pub(crate) fn contract_not_found_or_inaccessible() -> Error {
        Error::NotFound("合同申请不存在或无权下载".into())
    }

    pub(crate) fn contract_number_invalid() -> Error {
        Error::ValidationError("合同编号年度须在 2000 至 2099 年之间".into())
    }

    pub(crate) fn contract_reservation_conflict() -> Error {
        Error::ConflictError("已有合同占用后续号码，请联系管理员校准已用流水".into())
    }

    pub(crate) fn contract_template_not_found() -> Error {
        Error::NotFound("合同模板不存在".into())
    }

    pub(crate) fn existing_as_ref_map_conflict() -> Error {
        Error::ConflictError("流水已变化，请刷新后重试".into())
    }

    pub(crate) fn request_command_id_len_invalid() -> Error {
        Error::ValidationError("申请信息无效，请刷新页面重试".into())
    }

    pub(crate) fn scope_restricted() -> Error {
        Error::ValidationError("已用流水只能向前调整，范围为 0 至 9999".into())
    }

    pub(crate) fn selection_invalid() -> Error {
        Error::ValidationError("请选择启用的公司主体".into())
    }

    pub(crate) fn template_blocked() -> Error {
        Error::BusinessLogicError("模板已停用，请选择其他模板".into())
    }

    pub(crate) fn template_changed() -> Error {
        Error::ConflictError("模板已变化，请刷新后重试".into())
    }

    pub(crate) fn template_handle_failed() -> Error {
        Error::Internal("Word 模板处理失败".into())
    }

    pub(crate) fn template_handle_unavailable() -> Error {
        Error::Internal("Word 模板处理暂不可用".into())
    }

    pub(crate) fn template_id_purpose_conflict() -> Error {
        Error::ConflictError("该申请已登记，请刷新后重新申请".into())
    }
}

pub(crate) mod template_docx {
    use crate::Error;

    pub(crate) fn template_handle_unavailable() -> Error {
        Error::ValidationError("Word 模板无法处理，请重新另存为标准 DOCX 后上传".into())
    }
}

pub(crate) mod materials {
    use crate::Error;
    pub(crate) fn source_sales_locked_contract_revision_missing() -> Error {
        Error::ConflictError("来源销售锁定的合同版本不存在".into())
    }

    pub(crate) fn source_sales_locked_contract_missing() -> Error {
        Error::ConflictError("来源销售锁定的合同不存在".into())
    }

    pub(crate) fn source_sales_contract_revision_mismatch() -> Error {
        Error::ConflictError("来源销售与合同版本不匹配".into())
    }

    pub(crate) fn previous_sales_locked_contract_missing() -> Error {
        Error::ConflictError("销售原版本锁定合同不存在".into())
    }
}

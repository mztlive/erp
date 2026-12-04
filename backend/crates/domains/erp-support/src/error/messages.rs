//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const FILE_SUBMISSION_FORBIDDEN: &str = "文件材料提交账号已失效";
    pub(crate) const TASK_INVALID: &str = "后台任务仅提供发起人事实";
    pub(crate) const TASK_PERMISSION_INVALID: &str = "后台任务事实未接入该权限";
    pub(crate) const TASK_SOURCE_INVALID: &str = "后台任务没有授权来源关系";
    pub(crate) const WRITE_TRANSACTION_REQUIRED: &str = "写入授权必须使用快照事务";
}

pub(crate) mod bulk_job {
    use crate::Error;

    pub(crate) fn authorized_background_page_task_invalid() -> Error {
        Error::ValidationError("后台任务总数超限".into())
    }

    pub(crate) const BACKGROUND_JOB_NORMALIZE_REQUIRED_TEXT: &str = "发起人过长";
    pub(crate) const BULK_JOB_OBJECT_REQUIRED: &str = "对象类型不能为空";
    pub(crate) const BULK_JOB_OBJECT_TOO_LONG: &str = "对象类型过长";
    pub(crate) const BULK_JOB_SCOPE_OUT_OF_RANGE: &str = "目标总数超出范围";
    pub(crate) const ITEM_SEQUENCE_OUT_OF_RANGE: &str = "逐项序号超出范围";
    pub(crate) fn cancel_candidate_task_not_found() -> Error {
        Error::NotFound("后台任务不存在".into())
    }

    pub(crate) const DATA_ITEM_COUNT_INVALID: &str = "冻结目标数必须大于零";
    pub(crate) const DATA_TIME_OUT_OF_RANGE: &str = "数据截止时间超出支持范围";
    pub(crate) const DOCUMENT_IDS_ITER_ANY_NOT_FOUND: &str = "找不到该业务单据类型，请联系管理员核对";
    pub(crate) const HANDLE_DISALLOWED: &str = "仍有目标未处理，不能标记成功";
    pub(crate) const HANDLE_DISALLOWED_EXCEEDED: &str = "已处理数不能超过目标总数";
    pub(crate) const HANDLE_FAILED: &str = "失败项数超过已处理数";
    pub(crate) const HANDLE_OVERFLOW: &str = "处理计数溢出";
    pub(crate) const HANDLE_REQUIRED: &str = "全部行终态时已处理数必须等于目标总数";
    pub(crate) const HEARTBEAT_EXECUTION_TASK_INVALID: &str = "任务执行权已失效，请查询原任务";
    pub(crate) const IMPORT_TASK_INVALID: &str = "该导入任务已开始处理，请等待结果后核对，不能中途取消";
    pub(crate) const ITEM_COUNT_INVALID: &str = "冻结目标不能为空";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "发起人不能为空";
    pub(crate) const OBJECT_REQUIRED: &str = "对象ID不能为空";
    pub(crate) const OBJECT_TOO_LONG: &str = "对象ID过长";
    pub(crate) const PAGE_INVALID: &str = "页码必须大于0";
    pub(crate) fn read_task_unreadable() -> Error {
        Error::ValidationError("无法读取任务提交时的资料，请核对任务详情并联系管理员".into())
    }

    pub(crate) const RECORD_REASON_FAILED: &str = "失败项必须记录原因代码";
    pub(crate) const RECORD_REASON_FAILED_REQUIRED: &str = "失败项必须记录脱敏原因代码";
    pub(crate) const RESULT_OVERFLOW: &str = "成功结果计数溢出";
    pub(crate) const RESULT_QUANTITY_REQUIRED: &str = "目标总数必须与逐项结果数量一致";
    pub(crate) const RESULT_RECORD_RESTRICTED: &str = "逐项结果只能记录一次";
    pub(crate) const RESULT_REQUIRED: &str = "逐项结果不能为空";
    pub(crate) const SAVE_SELECTION_NOT_FOUND: &str = "找不到此前保存的批量选择结果，请重新选择";
    pub(crate) const SCOPE_OUT_OF_RANGE: &str = "冻结目标数超出范围";
    pub(crate) const SELECTION_RESULT_RESTRICTED: &str = "选择项结果只能记录一次";
    pub(crate) const SELECTION_SCOPE_OUT_OF_RANGE: &str = "批量选择的有效期超出允许范围，请重新设置";
    pub(crate) const SELECTION_SUPPLIER_INVALID: &str = "请选择供应商连接后重试";
    pub(crate) const SELECTION_UNSUPPORTED: &str = "不支持该批量选择操作，请刷新页面后重试";
    pub(crate) const SPEC_REQUESTED_BY_TRIM_INVALID: &str = "发起人不能为空";
    pub(crate) const START_REQUIRED: &str = "逐项序号必须从 1 开始";
    pub(crate) const STATUS_LINE_FAILED: &str = "仅处于待确认状态的明细项可确认失败，请刷新查看最新状态";
    pub(crate) const STATUS_LINE_INVALID: &str = "仅处于待确认状态的明细项可确认成功，请刷新查看最新状态";
    pub(crate) const SUBMISSION_NUMBER_INVALID: &str = "本次操作的提交编号格式无效，请重新发起操作";
    pub(crate) const SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
    pub(crate) const SUBMISSION_NUMBER_TOO_LONG: &str = "本次操作的提交编号过长，请重新发起操作";
    pub(crate) const SUBMISSION_NUMBER_UNAVAILABLE: &str =
        "本次提交编号已被其他后台任务使用，或原任务无法核对提交内容；请先查看已有任务，再发起新任务";
    pub(crate) const SUBMISSION_TASK_CONFLICT: &str = "其他操作刚刚提交了后台任务，请刷新任务列表后重试";
    pub(crate) const TASK_CREATE_DUPLICATE: &str = "任务创建信息不可重复绑定，请刷新任务列表后重试";
    pub(crate) const TASK_END_INVALID: &str = "同步任务仍在运行或已经结束";
    pub(crate) const TASK_FAILED: &str = "领域失败项与后台任务计数不一致";
    pub(crate) fn task_invalid() -> Error {
        Error::ValidationError("任务所需资料格式不正确或内容过大，请检查后重新提交".into())
    }

    pub(crate) const TASK_NOT_FOUND: &str = "后台任务不存在";
    pub(crate) const TASK_NUMBER_REQUIRED: &str = "任务编号不能为空";
    pub(crate) const TASK_NUMBER_TOO_LONG: &str = "任务编号过长";
    pub(crate) fn task_pagination_invalid() -> Error {
        Error::ValidationError("后台任务分页要求完整后台任务模型".into())
    }

    pub(crate) const TASK_STATUS_DISALLOWED: &str = "任务状态或待确认结果计数不允许核对成功";
    pub(crate) const TASK_STATUS_RETRY_DISALLOWED_FAILED: &str = "当前任务状态不允许重试失败项";

    pub(crate) fn cancellation_failure_message(error: &crate::Error) -> &'static str {
        use crate::Error;

        match error {
            Error::NotFound(_) => "该后台任务已不存在，请刷新任务列表",
            Error::Forbidden(_) => "当前账号无权取消该任务，请联系管理员",
            Error::Unauthenticated(_) => "登录状态已失效，请重新登录后查看任务状态",
            Error::ConflictError(_) | Error::ReceiptDuplicate(_) | Error::TransientTransaction(_) => {
                "任务状态可能已变化，请刷新任务列表并核对后再取消"
            },
            Error::OutcomeUnknown(_) => "暂时无法确认任务是否已取消，请先查看当前状态，勿重复提交",
            Error::ValidationError(_)
            | Error::InvalidInput(_)
            | Error::BusinessLogicError(_)
            | Error::Logic(_) => "当前任务无法取消，请核对任务状态；如仍无法取消，请联系管理员",
            Error::Internal(_) | Error::RepositoryError(_) => {
                "暂时无法取消该任务，请稍后查看任务状态；如仍无法取消，请联系管理员"
            },
        }
    }

    pub(crate) const OBJECT_TYPE_AND_ID_MISMATCH: &str = "对象类型与对象ID必须同时提供或同时省略";

    pub(crate) const RESULT_TYPE_AND_ID_MISMATCH: &str = "结果对象类型与结果对象ID必须同时提供或同时省略";

    pub(crate) const VERSION_AND_DIGEST_MISMATCH: &str = "预期版本与内容摘要必须同时提供或同时省略";
}

pub(crate) mod file_asset {
    pub(crate) fn payment_receipt_file_not_found() -> crate::Error {
        crate::Error::NotFound("付款回单不存在".into())
    }

    use crate::Error;

    pub(crate) const ATTACHMENT_FILE_DUPLICATE: &str = "附件中有重复文件，请删除重复项后提交";
    pub(crate) const ATTACHMENT_INVALID: &str = "所选附件尚未上传，请上传后再提交";
    pub(crate) const DESTROY_FILE_INVALID: &str = "文件资产已销毁";
    pub(crate) const DESTROYED_INVALID: &str = "银行回单已销毁";
    pub(crate) const ENSURE_ALL_USED_FILE_INVALID: &str = "有已上传文件未关联到本次操作，请核对附件后再提交";
    pub(crate) const ENTITY_NORMALIZE_REQUIRED_TEXT: &str = "内容类型过长";
    pub(crate) const FILE_ASSET_FILE_MISSING: &str = "缺少已上传文件的信息，请重新上传文件";
    pub(crate) const FILE_DISALLOWED: &str = "临时文件引用不能重复";
    pub(crate) const FILE_DISALLOWED_DUPLICATE: &str = "同一个已上传文件不能重复添加，请删除重复附件后提交";
    pub(crate) const FILE_INVALID: &str = "基础内容检查须经受控文件准备流程登记";
    pub(crate) const FILE_MISSING: &str = "缺少上传文件的信息，请重新选择并上传文件";
    pub(crate) fn file_not_found() -> Error {
        Error::NotFound("文件资产不存在".into())
    }

    pub(crate) const FILE_REQUIRED: &str = "文件名不能为空";
    pub(crate) const FILE_SAVE_REQUIRED: &str = "银行回单必须按敏感文件保存";
    pub(crate) const FILE_TOO_LONG: &str = "文件名过长";
    pub(crate) const FILE_UNAVAILABLE: &str = "无法确认文件完整性，请重新上传文件";
    pub(crate) const IMAGE_UNSUPPORTED: &str = "银行回单仅支持 JPG、PNG 或 WebP 图片";
    pub(crate) const INVOICE_FILE_INVALID: &str = "发票文件须按敏感长期文件保存且通过安全检查";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "内容类型不能为空";
    pub(crate) const OBJECT_KEY_TOO_LONG: &str = "对象键过长";
    pub(crate) const PARSE_ATTACHMENT_INVALID: &str = "所选附件的上传信息无效，请重新上传文件";
    pub(crate) const PDF_INVOICE_INVALID: &str = "发票文件须为 5 MiB 内的有效图片或 PDF";
    pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
    pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
    pub(crate) const RETENTION_INVALID: &str = "银行回单必须长期保留";
    pub(crate) const TIME_REQUIRED: &str = "非长期保留策略必须提供到期时间";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn ensure_registered_failed() -> Error {
        Error::Internal("业务单据端口未接线".into())
    }

    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
    pub(crate) const CREATE_TOO_LONG: &str = "创建人过长";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const SUPPLIER_CONNECTION_ERROR_TIME: &str = "异常时间";
}

pub(crate) mod source_registry {
    use crate::Error;

    pub(crate) const EXPIRE_REQUIRES_ELIGIBLE_STATE: &str = "只有有效映射目标可以失效";
    pub(crate) const MAPPING_REQUIRED: &str = "映射责任人不能为空";
    pub(crate) const MAPPING_TIME_REQUIRED: &str = "映射失效时间必须晚于生效时间";
    pub(crate) const MAPPING_TOO_LONG: &str = "映射责任人过长";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "外部ID不能为空";
    pub(crate) const OBJECT_REQUIRED: &str = "内部对象ID不能为空";
    pub(crate) const OBJECT_TOO_LONG: &str = "内部对象ID过长";
    pub(crate) const SOURCE_REGISTRY_NORMALIZE_REQUIRED_TEXT: &str = "外部ID过长";
    pub(crate) const SOURCE_SYSTEM_NAME_REQUIRED: &str = "来源系统名称不能为空";
    pub(crate) const SOURCE_SYSTEM_NAME_TOO_LONG: &str = "来源系统名称过长";
    pub(crate) fn source_system_not_found() -> Error {
        Error::NotFound("来源系统不存在".into())
    }

    pub(crate) const SOURCE_SYSTEM_REQUIRED: &str = "来源系统代码不能为空";
    pub(crate) const SOURCE_SYSTEM_TOO_LONG: &str = "来源系统代码过长";

    pub(crate) const MAPPING_TIME_AND_ACTOR_MISMATCH: &str = "映射时间与映射责任人必须同时提供或同时省略";

    pub(crate) const CONFIRMATION_TIME_AND_ACTOR_MISMATCH: &str = "确认时间与确认人必须同时提供或同时省略";
}

impl crate::Error {
    pub(crate) fn source_sales_material_changed() -> Self {
        Self::ConflictError("来源销售材料已变化，请重新核对".into())
    }

    pub(crate) fn source_sales_material_link_changed() -> Self {
        Self::ConflictError("来源销售材料关联已变化".into())
    }

    pub(crate) fn source_sales_material_missing() -> Self {
        Self::ConflictError("来源销售材料不存在或已删除".into())
    }

    pub(crate) fn source_sales_material_unreadable() -> Self {
        Self::Forbidden("来源销售材料当前不可读取".into())
    }
}

impl crate::Error {
    pub(crate) fn locked_contract_not_pdf() -> Self {
        Self::ConflictError("锁定合同正文不是 PDF，请核对归档文件".into())
    }
}

impl crate::Error {
    pub(crate) fn sales_inherited_material_limit() -> Self {
        Self::ConflictError("销售继承材料超过100个文件".into())
    }
    pub(crate) fn source_sales_contract_not_pdf() -> Self {
        Self::ConflictError("来源销售锁定合同正文不是 PDF".into())
    }
    pub(crate) fn source_sales_contract_pdf_not_found() -> Self {
        Self::NotFound("来源销售合同 PDF 不存在".into())
    }
    pub(crate) fn sales_contract_and_evidence_limit() -> Self {
        Self::ConflictError("销售合同与凭证超过100个文件".into())
    }
}

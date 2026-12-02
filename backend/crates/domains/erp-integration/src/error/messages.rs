//! 按业务能力管理的错误文案。

pub(crate) mod access {
    use crate::Error;

    pub(crate) fn assignee_organization_missing() -> Error {
        Error::ValidationError("处理人缺少有效内部组织".into())
    }

    pub(crate) fn assignee_selection_disallowed() -> Error {
        Error::ValidationError("处理人请选择具体人员，不能填写当前账号简称".into())
    }
}

pub(crate) mod authorization {
    pub(crate) const LOAD_RESOURCE_INVALID: &str = "集成事实资源未登记";
    pub(crate) const PREDICATE_INVALID: &str = "集成模型不支持该事实维度";
    pub(crate) const RESOURCE_INVALID: &str = "未知集成资源";
    pub(crate) const SOURCE_INVALID: &str = "集成模型没有来源授权关系";
}

pub(crate) mod error_task {
    use crate::Error;

    pub(crate) fn ensure_message_exists_not_found() -> Error {
        Error::NotFound("关联消息不存在".into())
    }
}

pub(crate) mod evidence {
    pub(crate) const ENSURE_DIRECT_REASON_REASON_MISMATCH: &str = "所选对账原因与原因类型不一致，请重新选择";
    pub(crate) const KINDS_SUBSET_BLOCKED: &str = "终态证据尚未满足固定策略要求";
    pub(crate) const REASON_CHANGED: &str = "对账原因注册表已变化，请刷新后重试";
    pub(crate) const REASON_MISMATCH: &str = "对账原因与结论不一致";
    pub(crate) const REASON_NOT_REGISTERED: &str = "对账原因未注册";
    pub(crate) const REFS_INVALID: &str = "必须提供受控证据引用";
    pub(crate) const SUBMITTED_ID_EXPECTED_EVIDENCE_POLICY_ID_CONFLICT: &str =
        "终态证据策略已变化，请刷新后重试";
}

pub(crate) mod inbox_message {
    use crate::Error;

    pub(crate) fn inbox_detail_not_found() -> Error {
        Error::NotFound("消息不存在".into())
    }
}

pub(crate) mod integration_ops {
    use crate::Error;

    pub(crate) const ASSIGNEE_ORGANIZATION_DISALLOWED: &str = "处理人组织不得使用公司占位";
    pub(crate) const ASSIGNEE_ORGANIZATION_REQUIRED: &str = "处理人组织不能为空";
    pub(crate) const ASSIGNEE_ORGANIZATION_TOO_LONG: &str = "处理人组织过长";
    pub(crate) const ASSIGNEE_REQUIRED: &str = "处理人不能为空";
    pub(crate) const ASSIGNEE_SELECTION_DISALLOWED: &str = "处理人请选择具体人员，不能填写当前账号简称";
    pub(crate) const ASSIGNEE_TOO_LONG: &str = "处理人过长";
    pub(crate) const CLOSE_DUPLICATE: &str = "领域关闭证据只接受重复或误派关闭动作";
    pub(crate) const CLOSE_INVALID: &str = "领域关闭证据引用格式非法";
    pub(crate) const CLOSE_REASON_RESTRICTED: &str = "关闭原因只能选择任务重复或分派错误，请重新选择";
    pub(crate) const CLOSE_TASK_INVALID: &str = "以分派错误为由关闭时，不要填写替代任务";
    pub(crate) const CLOSE_TASK_REQUIRED: &str = "关闭任务必须使用“关闭”解决方式";
    pub(crate) const CREATE_TASK_NOT_REGISTERED: &str = "差异类型未注册固定责任规则，禁止创建任务";
    pub(crate) fn handle_submission_mismatch() -> Error {
        Error::ConflictError("本次处理内容与之前提交的不一致，请先查询原处理结果".into())
    }

    pub(crate) const HANDLE_TIME_REQUIRED: &str = "标记已处理时必须同时提供处理完成时间";
    pub(crate) const HANDLE_TIME_STATUS_REQUIRED: &str = "设置处理完成时间必须同时把状态置为已处理";
    pub(crate) const INTEGRATION_OPS_KEY_REQUIRED: &str = "业务事实键不能为空";
    pub(crate) const INTEGRATION_OPS_NORMALIZE_REQUIRED_TEXT: &str = "差异分类过长";
    pub(crate) const KEY_REQUIRED: &str = "业务事实键不能为空";
    pub(crate) const KEY_TOO_LONG: &str = "业务事实键过长";
    pub(crate) const LEFT_FACT_REFERENCE_RIGHT_FACT_REFERENCE_INVALID: &str =
        "差异必须至少提供一侧不可变证据引用";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "决定人不能为空";
    pub(crate) const OBJECT_NUMBER_REQUIRED: &str = "差异对象编号不能为空";
    pub(crate) const OBJECT_NUMBER_TOO_LONG: &str = "差异对象编号过长";
    pub(crate) const OBJECT_REQUIRED: &str = "差异对象类型不能为空";
    pub(crate) const OBJECT_TOO_LONG: &str = "差异对象类型过长";
    pub(crate) fn receipt_result_mismatch() -> Error {
        Error::Internal("W29 回执结果类型不一致".into())
    }

    pub(crate) const RECONCILIATION_DIFFERENCE_NORMALIZE_REQUIRED_TEXT: &str = "差异分类不能为空";
    pub(crate) const RECONCILIATION_DIFFERENCE_RESOLUTION_NORMALIZE_REQUIRED_TEXT: &str = "决定人标识过长";
    pub(crate) const RECORD_HANDLE_MISSING: &str = "缺少原业务记录，无法重新处理，请补充对应的业务凭据";
    pub(crate) const RESOLUTION_TYPE_RESOLUTION_INVALID: &str = "非终态迁移不允许携带解决信息";
    pub(crate) fn result_invalid() -> Error {
        Error::Internal("W29 幂等收据结果无效".into())
    }

    pub(crate) const RESULT_REQUIRED: &str = "该决定必须引用可追溯证据或正式结果";
    pub(crate) const SOURCE_NUMBER_REQUIRED: &str = "来源事件编号不能为空";
    pub(crate) const SOURCE_NUMBER_TOO_LONG: &str = "来源事件编号过长";
    pub(crate) const SOURCE_REVISION_REQUIRED: &str = "来源契约版本不能为空";
    pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源契约版本过长";
    pub(crate) const START_REQUIRED: &str = "决定序号必须从 1 开始";
    pub(crate) const STATUS_HANDLE_REQUIRED: &str = "消息状态为已处理时必须提供处理完成时间";
    pub(crate) const STATUS_MISMATCH: &str = "决定后的派生状态与决定不一致";
    pub(crate) const TASK_ASSIGNEE_REQUIRED: &str = "错误任务必须指定合格内部处理人";
    pub(crate) const TASK_CLOSE_DISALLOWED: &str = "解决任务不得使用“关闭”解决方式，请走关闭迁移";
    pub(crate) const TASK_DISALLOWED: &str = "替代任务不能引用自身";
    pub(crate) const TASK_OBJECT_REQUIRED: &str = "错误任务必须关联消息或业务对象";
    pub(crate) const TASK_REASON_INVALID: &str = "请说明任务分派错误的原因";
    pub(crate) const TASK_RECORD_DISALLOWED: &str = "终态任务不允许再记录尝试";
    pub(crate) const TASK_REQUIRED: &str = "解决任务必须提供解决方式";
    pub(crate) const VALUE_CONTAINS_INVALID: &str = "证据引用不能包含分号";
    pub(crate) const VALUE_INVALID: &str = "证据引用格式无效，请重新选择有效证据";
    pub(crate) const VALUE_LEN_INVALID: &str = "终态证据引用为空或过长";

    pub(crate) const INTEGRATION_ACCESS_EXPIRED: &str = "集成授权阶段已失效";
    pub(crate) const INTEGRATION_ACCESS_MODEL_MISMATCH: &str = "集成授权模型与仓储不匹配";

    pub(crate) const DUPLICATE_TASK_REQUIRED: &str = "DUPLICATE 必须提供替代任务";

    pub(crate) const CLOSE_EVIDENCE_REQUIRED: &str = "关闭任务必须提供替代任务或终态证据";

    pub(crate) const CLOSE_EVIDENCE_TOO_LONG: &str = "关闭证据过长";

    pub(crate) const PROCESSING_TASK_REQUIRED: &str = "处理任务不能为空";

    pub(crate) const OPERATION_RECORD_REQUIRED: &str = "操作记录不能为空";

    pub(crate) const TERMINAL_EVIDENCE_REQUIRED: &str = "解决任务必须提供终态证据";

    pub(crate) const RESOLUTION_EVIDENCE_TOO_LONG: &str = "解决证据过长";

    pub(crate) const EVIDENCE_SET_TOO_LONG: &str = "证据引用汇总过长";
}

pub(crate) mod prepared_inbox {
    use crate::Error;

    pub(crate) fn handle_disallowed() -> Error {
        Error::ValidationError("已处理回写不得携带错误分类或尝试摘要".into())
    }

    pub(crate) fn prepare_invalid() -> Error {
        Error::ValidationError("标记失败必须提供错误分类".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn organization_required() -> Error {
        Error::ValidationError("包含下级时必须提供组织筛选".into())
    }

    pub(crate) fn scope_revision_invalid() -> Error {
        Error::ValidationError("范围版本非法".into())
    }
}

pub(crate) mod supplier_callback {
    use crate::Error;

    pub(crate) fn product_catalog_duplicate() -> Error {
        Error::ConflictError("商品目录同步进度不可跳过或重复处理，请刷新状态".into())
    }

    pub(crate) fn product_catalog_mismatch() -> Error {
        Error::ValidationError("商品目录同步通知内容不一致，请稍后重试".into())
    }

    pub(crate) fn product_catalog_missing() -> Error {
        Error::ValidationError("目标尚无商品目录基础数据，请先同步目录".into())
    }

    pub(crate) fn product_catalog_unavailable() -> Error {
        Error::ValidationError("该同步通知不属于商品目录更新，无法处理".into())
    }

    pub(crate) fn product_handle_conflict() -> Error {
        Error::ConflictError("商品提示已处理".into())
    }

    pub(crate) const RECEIVED_NORMALIZE_REQUIRED_TEXT: &str = "推送证据密文不能为空";
    pub(crate) fn refresh_hints_iter_any_invalid() -> Error {
        Error::ValidationError("推送仍包含未应用的非订单变化".into())
    }

    pub(crate) fn result_quantity_invalid() -> Error {
        Error::ValidationError("订单同步结果数量无效，请核对后重试".into())
    }

    pub(crate) const SUPPLIER_CALLBACK_NORMALIZE_REQUIRED_TEXT: &str = "推送证据超限";
    pub(crate) fn supplier_invalid() -> Error {
        Error::ValidationError("供应商推送接收意图无效".into())
    }
}

pub(crate) mod supplier_credential {
    use crate::Error;

    pub(crate) fn authorization_claimed_conflict() -> Error {
        Error::ConflictError("原授权领取身份缺失".into())
    }

    pub(crate) const AUTHORIZATION_CONFLICT: &str = "授权发送期限已到，禁止兑换";
    pub(crate) const AUTHORIZATION_EVENT_INDEX_CONFLICT: &str = "原授权操作历史或所有者不匹配";
    pub(crate) fn authorization_sent_conflict() -> Error {
        Error::ConflictError("原授权发送身份缺失".into())
    }

    pub(crate) const AUTHORIZATION_SOURCE_CONFLICT: &str = "原刷新或授权仍在发送期限内，禁止并发授权";
    pub(crate) const AUTHORIZED_UID_FINGERPRINT_AS_DEREF_IS_SOME_AND_CONFLICT: &str =
        "京东返回账号身份与原授权不一致";
    pub(crate) const AUTHORIZED_UID_FINGERPRINT_UID_CONFLICT: &str =
        "京东响应缺少原授权已确认的账号身份，需继续核实";
    pub(crate) fn binding_mismatch() -> Error {
        Error::ConflictError("技术凭据与原账号或应用绑定不一致".into())
    }

    pub(crate) fn binding_not_found() -> Error {
        Error::NotFound("原技术凭据不存在或绑定不符".into())
    }

    pub(crate) fn changed_revision_changed() -> Error {
        Error::ConflictError("技术凭据版本或刷新所有者已变化，请查询原结果".into())
    }

    pub(crate) const CLAIM_REFRESH_INVALID: &str = "刷新租期超限";
    pub(crate) fn claimed_conflict() -> Error {
        Error::ConflictError("技术凭据没有原领取身份".into())
    }

    pub(crate) fn code_unavailable() -> Error {
        Error::Internal("技术凭据无法编码为存储格式".into())
    }

    pub(crate) const COMPLETE_AUTHORIZATION_CONFLICT: &str = "原授权候选身份缺失";
    pub(crate) const CONTAINS_CLAIM_LEASE_SECONDS_INVALID: &str = "刷新租期或原操作身份无效";
    pub(crate) fn data_invalid() -> Error {
        Error::ConflictError("原技术凭据元数据无效或已停用".into())
    }

    pub(crate) const DEADLINE_INVALID: &str = "授权租期超限";
    pub(crate) const END_CONFIGURATION_CONFLICT: &str = "原授权操作尚未结束或配置已更新，请刷新状态";
    pub(crate) fn expires_at_now_invalid() -> Error {
        Error::ValidationError("技术凭据密文或授权有效期无效".into())
    }

    pub(crate) fn import_disallowed() -> Error {
        Error::ConflictError("原技术凭据正在刷新或需要明确重新授权，不能普通导入覆盖".into())
    }

    pub(crate) fn import_required() -> Error {
        Error::ConflictError("页面授权凭据必须由原账号重新核验授权，不能直接导入覆盖".into())
    }

    pub(crate) const INVALIDATE_REFRESH_CONFLICT: &str = "原刷新不允许标记授权失效";
    pub(crate) const LEASE_UNTIL_NOW_CONFLICT: &str = "原刷新领取已到期，不能发送";
    pub(crate) const LIMIT_HANDLE_BLOCKED: &str = "授权操作历史已达上限，需受控处理";
    pub(crate) const LOCKED_IS_SOME_AND_ORIGINAL_CONFLICT: &str = "原凭据账号身份未核实或与候选账号不一致";
    pub(crate) const LOGIN_CONFLICT: &str = "本次重新授权操作不可更换核验凭证或登录信息，请刷新后重试";
    pub(crate) const MARK_AUTHORIZATION_EXCHANGE_SENT_CONFLICT: &str = "授权兑换没有有效的原发送身份";
    pub(crate) const MARK_AUTHORIZATION_SENT_CONFLICT: &str = "授权没有有效的原领取";
    pub(crate) const MARK_REFRESH_SENT_CONFLICT: &str = "原刷新没有有效的未发送领取";
    pub(crate) const MATCHES_REFRESH_LEASE_UNTIL_CONFLICT: &str = "原刷新已发送或领取无效，不能释放";
    pub(crate) const NUMBER_TOKEN_CONFLICT: &str = "授权操作编号已被令牌配置使用";
    pub(crate) const REAUTHORIZATION_SOURCE_CONFLICT: &str =
        "原授权未到期、刷新仍在发送期限内或不需要重新授权";
    pub(crate) const REJECT_AUTHORIZATION_CONFLICT: &str = "授权未得到可安全释放候选身份的明确拒绝";
    pub(crate) const REQUIRE_REPLAY_REVISION_CONFLICT: &str =
        "本次授权操作不可更换账号、原版本或核验凭证，请刷新后重试";
    pub(crate) const RESTORE_CONFLICT: &str = "恢复授权时请补充新授权信息与核验凭证";
    pub(crate) const RESTORE_LIMIT_BLOCKED: &str = "技术凭据授权恢复历史已达上限，需受控归档后处理";
    pub(crate) const RETRY_REQUIRED: &str = "必须明确登记新的授权，不能将重试当作重新授权";
    pub(crate) fn revision_changed() -> Error {
        Error::ConflictError("技术凭据版本已变化，请查询原结果后处理".into())
    }

    pub(crate) fn revision_conflict() -> Error {
        Error::ConflictError("技术凭据版本已达到存储边界".into())
    }

    pub(crate) fn revision_duplicate() -> Error {
        Error::ConflictError("技术凭据已存在或所见版本缺失，不能隐式覆盖或新建".into())
    }

    pub(crate) const REVISION_INVALID: &str = "授权租期或所见版本无效";
    pub(crate) fn revision_missing() -> Error {
        Error::ConflictError("原授权缺少所见版本".into())
    }

    pub(crate) fn revision_out_of_range() -> Error {
        Error::ValidationError("技术凭据版本超出存储边界".into())
    }

    pub(crate) const REVISION_REQUIRED: &str = "原凭据授权必须指定所见版本";
    pub(crate) const REVISION_RESTORE_DISALLOWED: &str = "首次授权不能携带原版本或冒充原授权恢复";
    pub(crate) const SAVE_RESULT_DISALLOWED: &str = "原刷新不允许保存成功结果";
    pub(crate) fn sent_conflict() -> Error {
        Error::ConflictError("技术凭据没有原发送身份".into())
    }

    pub(crate) fn service_time_conflict() -> Error {
        Error::ConflictError("服务器时间早于原技术凭据操作，请先核实时间".into())
    }

    pub(crate) const STATUS_CHANGED: &str = "原授权状态已变化";
    pub(crate) const SUPPLIER_CREDENTIAL_CONFLICT: &str = "授权领取已到期，禁止发送";
    pub(crate) fn supplier_credential_time_invalid() -> Error {
        Error::ValidationError("技术凭据时间无效".into())
    }

    pub(crate) const TIME_INVALID: &str = "技术凭据时间无效";
    pub(crate) const TOKEN_CONFIGURATION_DISALLOWED: &str = "同一令牌配置操作不能更换内容或操作人";
    pub(crate) const TOKEN_CONFIGURATION_INVALID: &str = "令牌配置所见版本无效";
    pub(crate) const TOKEN_RECORD_NOT_FOUND: &str = "原令牌记录不存在，请刷新状态";
    pub(crate) const TOKEN_SAVE_DISALLOWED: &str = "原授权未登记令牌兑换发送，不能保存结果";
    pub(crate) const VALUE_LEN_BYTES_INVALID: &str = "授权账号核验信息无效，请重新核对";
    pub(crate) fn value_trim_len_invalid() -> Error {
        Error::ValidationError("凭据标识或操作信息无效，请核对后重试".into())
    }
}

pub(crate) mod supplier_message {
    use crate::Error;

    pub(crate) const DEFER_APPLICATION_NORMALIZE_REQUIRED_TEXT: &str = "错误码不能为空";
    pub(crate) fn supplier_connection_owner_mismatch() -> Error {
        Error::ConflictError("供应商消息账号或连接归属冲突".into())
    }

    pub(crate) fn supplier_disallowed() -> Error {
        Error::BusinessLogicError("供应商消息不允许重新执行业务补查".into())
    }

    pub(crate) fn supplier_handle_disallowed() -> Error {
        Error::BusinessLogicError("供应商消息处理状态不允许此操作".into())
    }

    pub(crate) fn supplier_invalid() -> Error {
        Error::ValidationError("供应商消息刷新意图无效".into())
    }

    pub(crate) const SUPPLIER_MESSAGE_NORMALIZE_REQUIRED_TEXT: &str = "错误码过长";
    pub(crate) fn validate_data_supplier_invalid() -> Error {
        Error::ValidationError("供应商消息身份或证据长度无效".into())
    }
}

pub(crate) mod supplier_message_consumer {
    use crate::Error;

    pub(crate) fn supplier_binding_invalid() -> Error {
        Error::ValidationError("供应商消息账号绑定无效".into())
    }

    pub(crate) fn supplier_conflict() -> Error {
        Error::ConflictError("供应商消息消费资格已失效".into())
    }
}

pub(crate) mod task_decision {
    use crate::Error;

    pub(crate) fn ensure_direct_version_revision_changed() -> Error {
        Error::ConflictError("差异决定版本已变化，请刷新后重试".into())
    }

    pub(crate) fn error_action_fact_requires_eligible_state() -> Error {
        Error::BusinessLogicError(
            "只有确认原操作没有产生结果，且此类失败允许重新处理时才能继续，请先查询原操作结果".into(),
        )
    }

    pub(crate) fn evidence_refs_invalid() -> Error {
        Error::ValidationError("终态对账必须提供证据引用".into())
    }

    pub(crate) fn is_open_latest_conflict() -> Error {
        Error::ConflictError("对账差异已形成正式结论".into())
    }

    pub(crate) fn load_difference_not_found() -> Error {
        Error::NotFound("对账差异不存在".into())
    }

    pub(crate) fn quantity_limit_limit_exceeded() -> Error {
        Error::ValidationError("证据引用数量超过上限".into())
    }

    pub(crate) fn reason_revision_must_be_positive() -> Error {
        Error::ValidationError("原因注册表版本必须大于 0".into())
    }

    pub(crate) fn result_required() -> Error {
        Error::ValidationError("关联补偿必须提供补偿结果证据".into())
    }

    pub(crate) fn revision_changed() -> Error {
        Error::ConflictError("对账差异业务版本已变化".into())
    }

    pub(crate) fn revision_must_be_positive() -> Error {
        Error::ValidationError("证据策略版本必须大于 0".into())
    }

    pub(crate) fn summary_len_invalid() -> Error {
        Error::ValidationError("动作证据摘要过长".into())
    }

    pub(crate) fn task_conflict() -> Error {
        Error::ConflictError("集成错误任务已终结".into())
    }

    pub(crate) fn task_not_found() -> Error {
        Error::NotFound("集成错误任务不存在".into())
    }

    pub(crate) fn task_required() -> Error {
        Error::ValidationError("完成任务必须提供终态证据引用".into())
    }

    pub(crate) fn task_revision_changed() -> Error {
        Error::ConflictError("错误任务业务版本已变化".into())
    }
}

//! 按业务能力管理的错误文案。

pub(crate) mod approval;

pub(crate) mod approval_cancellation {
    use crate::Error;

    pub(crate) fn approval_mismatch() -> Error {
        Error::ConflictError("审批取消结构化事实与终态不一致".into())
    }
}

pub(crate) mod approval_copy {
    use crate::Error;

    pub(crate) fn accounts_iter_any_invalid() -> Error {
        Error::ValidationError("抄送人不存在、已停用或不是内部账号，请重新选择".into())
    }

    pub(crate) const AUTHORIZED_RECEIPT_UNSUPPORTED_DEPLOYMENT: &str = "抄送授权阶段已失效";
    pub(crate) fn configuration_invalid() -> Error {
        Error::ValidationError("最多配置 54 条抄送规则".into())
    }

    pub(crate) fn configuration_restricted() -> Error {
        Error::ValidationError("同一抄送时机只能配置一次".into())
    }

    pub(crate) fn id_len_invalid() -> Error {
        Error::ValidationError("抄送人身份无效".into())
    }

    pub(crate) const MODEL_RESOURCE_APPROVAL_COPY_UNSUPPORTED_DEPLOYMENT: &str = "抄送授权模型不匹配";
    pub(crate) fn node_invalid() -> Error {
        Error::ValidationError("抄送节点不属于当前流程".into())
    }

    pub(crate) const PREDICATE_INVALID: &str = "抄送仅提供真实收件人事实";
    pub(crate) fn prepare_configuration_invalid() -> Error {
        Error::ValidationError("每条抄送规则须配置 1 至 50 人".into())
    }

    pub(crate) const SCOPE_INVALID: &str = "抄送不继承当前业务单据范围";
}

pub(crate) mod approval_integration {
    use crate::Error;

    pub(crate) const ACQUIRE_LEASE_NORMALIZE_REQUIRED_TEXT: &str = "租约持有者不能为空";
    pub(crate) const AMOUNT_REQUIRED: &str = "该单据类型必须冻结金额合计";
    pub(crate) const APPROVAL_END_INVALID: &str = "前次审批未结束或重新提交版本未递增";
    pub(crate) const APPROVAL_EXCEEDED: &str = "审批材料超过100个";
    pub(crate) const APPROVAL_FILE_INVALID: &str = "同一审批材料存在不同文件版本";
    pub(crate) fn approval_instance_mismatch() -> Error {
        Error::ValidationError("审批实例授权模型不匹配".into())
    }

    pub(crate) const APPROVAL_INTEGRATION_INVALID: &str = "租约尚未到期";
    pub(crate) const APPROVAL_INTEGRATION_NORMALIZE_REQUIRED_TEXT: &str = "租约持有者过长";
    pub(crate) const ERROR_CATEGORY_TOO_LONG: &str = "错误分类过长";
    pub(crate) const APPROVAL_INVALID: &str = "审批单据展示内容过多，请精简后重试";
    pub(crate) const APPROVAL_INVOICING_OUT_OF_RANGE: &str = "审批开票资料超出允许范围";
    pub(crate) const APPROVAL_MISMATCH: &str = "审批单据类型与当前单据不一致，请刷新后重试";
    pub(crate) const APPROVAL_RECORD_MISMATCH: &str = "审批单据与当前记录不一致，请刷新后重试";
    pub(crate) const APPROVAL_RECORD_SUBMISSION_MISMATCH: &str =
        "审批记录与提交时的单据资料不一致，请联系审批管理员核对";
    pub(crate) const APPROVAL_REVISION_CHANGED: &str = "审批单据版本已变化，请刷新后重试";
    pub(crate) const APPROVAL_REVISION_EXCEEDED: &str = "审批关联销售资料超过100个版本";
    pub(crate) const APPROVAL_REVISION_INVALID: &str = "审批关联销售版本身份无效";
    pub(crate) const APPROVAL_SUBMISSION_MISMATCH: &str = "前次审批与当前提交对象不一致";
    pub(crate) const APPROVAL_TOO_LONG: &str = "审批单据展示文本过长，请精简后重试";
    pub(crate) const APPROVER_REQUIRED: &str = "审批人显示名不能为空";
    pub(crate) const APPROVER_TOO_LONG: &str = "审批人显示名过长";
    pub(crate) const ENSURE_RETRYABLE_INVALID: &str = "已投递消息不得再次取得";
    pub(crate) const KEY_REQUIRED: &str = "去重键不能为空";
    pub(crate) const KEY_TOO_LONG: &str = "去重键过长";
    pub(crate) const MARK_DELIVERED_REQUIRES_ELIGIBLE_STATE: &str = "只有投递中的消息可以标记成功";
    pub(crate) const MARK_FAILURE_INVALID: &str = "投递尝试次数溢出";
    pub(crate) const MARK_FAILURE_NORMALIZE_REQUIRED_TEXT: &str = "错误分类不能为空";
    pub(crate) const MARK_FAILURE_REQUIRES_ELIGIBLE_STATE: &str = "只有投递中的消息可以记录失败";
    pub(crate) const NAME_REQUIRED: &str = "单据类型名称不能为空";
    pub(crate) const NAME_TOO_LONG: &str = "单据类型名称过长";
    pub(crate) const NEXT_ATTEMPT_AT_INVALID: &str = "没有更多退避间隔";
    pub(crate) const NODE_NAME_REQUIRED: &str = "节点名称不能为空";
    pub(crate) const NODE_NAME_TOO_LONG: &str = "节点名称过长";
    pub(crate) const NORMALIZE_RECIPIENTS_NORMALIZE_REQUIRED_TEXT: &str = "收件人不能为空";
    pub(crate) const NOTIFICATION_OUTBOX_INVALID: &str = "死信消息不得再次取得";
    pub(crate) const NOTIFICATION_OUTBOX_NORMALIZE_REQUIRED_TEXT: &str = "收件人过长";
    pub(crate) fn organization_approver_required() -> Error {
        Error::ValidationError("单据组织或审批人不能为空".into())
    }

    pub(crate) const QUANTITY_REQUIRED: &str = "该单据类型必须冻结数量合计";
    pub(crate) const RECIPIENT_USER_IDS_INVALID: &str = "收件人不能为空";
    pub(crate) const RECORD_RESUBMISSION_SUBMISSION_REQUIRED: &str = "驳回后重新提交必须填写说明";
    pub(crate) const SUBMISSION_DISALLOWED: &str = "重新提交说明不能超过1000字";
    pub(crate) const SUBMISSION_MISMATCH: &str = "重新提交人与冻结提交身份不一致";
    pub(crate) const SUBMISSION_MISSING: &str = "重新提交缺少冻结展示资料";
    pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
    pub(crate) const SUBMISSION_TOO_LONG: &str = "提交人过长";
    pub(crate) const TIME_INVALID: &str = "尚未到达下次尝试时间";
    pub(crate) const TIME_REQUIRED: &str = "租约截止必须晚于当前时间";
}

pub(crate) mod approval_progress {
    use crate::Error;

    pub(crate) fn approval_instance_not_found() -> Error {
        Error::NotFound("审批实例不存在".into())
    }

    pub(crate) fn revision_invalid() -> Error {
        Error::ValidationError("查看版本无效，请刷新审批进度后重试".into())
    }
}

pub(crate) mod authorization {
    use crate::Error;

    pub(crate) const APPROVAL_INSTANCE_MAPPING_UNSUPPORTED: &str = "审批实例映射不支持该事实";
    pub(crate) const APPROVAL_INSTANCE_MISSING: &str = "审批实例当前执行缺失";
    pub(crate) const APPROVAL_INSTANCE_SOURCE_INVALID: &str = "审批实例没有来源映射";
    pub(crate) const APPROVAL_NODE_INVALID: &str = "审批节点执行不属于精确实例";
    pub(crate) fn approval_permission_conflict() -> Error {
        Error::ConflictError("审批查看权限与实际分派人员不符，请联系管理员核对".into())
    }

    pub(crate) fn approval_read_invalid() -> Error {
        Error::ValidationError("该审批类型不产生订单读取授权".into())
    }

    pub(crate) const APPROVAL_SUBMISSION_MISMATCH: &str = "审批单据与当前提交版本不一致，请刷新后重试";
    pub(crate) const APPROVAL_TASK_MISMATCH: &str = "当前审批任务责任或冻结身份不一致";
    pub(crate) const APPROVAL_TASK_MISSING: &str = "审批任务缺少当前执行";
    pub(crate) const APPROVAL_TASK_NOT_FOUND: &str = "审批任务实例不存在";
    pub(crate) const DECISION_TASK_APPROVAL_TASK_MISSING: &str = "审批任务缺少精确执行引用";
    pub(crate) const DECISION_TASK_APPROVAL_TASK_NOT_FOUND: &str = "审批任务执行不存在";
    pub(crate) const SUBMISSION_APPROVAL_MISSING: &str = "缺少提交审批时的单据资料，请联系审批管理员核对";
}

pub(crate) mod bpm {
    use crate::Error;

    pub(crate) fn approval_mismatch() -> Error {
        Error::ValidationError("审批进展授权模型不匹配".into())
    }

    pub(crate) const DUPLICATE_PUBLISHED_DEFINITION_STATUS: &str =
        "duplicate published definition catalog status";
    pub(crate) const DUPLICATE_DRAFT_DEFINITION_STATUS: &str = "duplicate draft definition catalog status";
    pub(crate) const RETIRED_DEFINITION_IN_CATALOG: &str = "retired definition in catalog projection";
    pub(crate) const DUPLICATE_PUBLISHED_DEFINITION: &str = "duplicate published definition";
    pub(crate) const DYNAMIC_APPROVAL_ASSIGNMENT: &str = "dynamic approval assignment";
    pub(crate) const APPROVAL_ROUTE_NODE_LIMIT: &str = "approval route node limit";
}

pub(crate) mod document_registry {
    use crate::Error;

    pub(crate) const APPROVAL_BINDING_CONTEXT_DISALLOWED: &str = "审批运行动作不得携带定义绑定上下文";
    pub(crate) const APPROVAL_BINDING_DISALLOWED: &str = "审批绑定动作不得携带运行实例上下文";
    pub(crate) const APPROVAL_BINDING_DUPLICATE: &str = "审批绑定已存在";
    pub(crate) const APPROVAL_BINDING_INVALID: &str = "审批绑定动作版本上下文无效";
    pub(crate) const APPROVAL_BINDING_MISMATCH: &str = "审批绑定期望版本不匹配";
    pub(crate) const APPROVAL_BINDING_OVERFLOW: &str = "审批绑定版本溢出";
    pub(crate) const APPROVAL_BINDING_REQUIRED: &str = "审批绑定动作必须提供结构化绑定上下文";
    pub(crate) const APPROVAL_CONTEXT_DISALLOWED: &str = "非审批动作不得携带审批上下文";
    pub(crate) const APPROVAL_CONTEXT_REQUIRED: &str = "审批运行动作必须提供结构化审批上下文";
    pub(crate) const APPROVAL_DEFINITION_REVISION_REQUIRED: &str = "审批定义版本必须从 1 开始";
    pub(crate) const APPROVAL_MISMATCH: &str = "无审批单据注册类型与业务实体不一致";
    pub(crate) const APPROVAL_START_REQUIRED: &str = "审批轮次必须从 1 开始";
    pub(crate) const APPROVAL_WRITE_DISALLOWED: &str = "无审批单据不得写入审批绑定";
    pub(crate) const BINDING_APPROVAL_DEFINITION_APPROVAL_NOT_BOUND_DISALLOWED: &str =
        "未绑定审批定义的单据不能启动审批";
    pub(crate) const BINDING_APPROVAL_DEFINITION_NOT_BOUND: &str = "尚未绑定审批定义";
    pub(crate) fn business_document_detail_with_not_found() -> Error {
        Error::NotFound("单据注册不存在".into())
    }

    pub(crate) const CONSTRUCT_NORMALIZE_REQUIRED_TEXT: &str = "操作者不能为空";
    pub(crate) const CREATE_TIME_UNAVAILABLE: &str = "创建时间无法表示为编号分配时间";
    pub(crate) const DATA_FROM_DOCUMENT_ID_TO_DOCUMENT_ID_INVALID: &str = "单据不能与自己建立关系";
    pub(crate) const ENSURE_NO_APPROVAL_REGISTRATION_APPROVAL_BINDING_DISALLOWED: &str =
        "无审批单据注册行不得预置审批绑定";
    pub(crate) fn mapping_not_found() -> Error {
        Error::NotFound("外部身份映射不存在".into())
    }

    pub(crate) const NUMBER_RESTRICTED: &str = "单据编号只能分配一次";
    pub(crate) const PARTICIPANT_NAME_REQUIRED: &str = "参与人名称不能为空";
    pub(crate) const PARTICIPANT_NAME_TOO_LONG: &str = "参与人名称过长";
    pub(crate) const PARTICIPANT_USER_REQUIRED: &str = "参与人用户ID不能为空";
    pub(crate) const PARTICIPANT_USER_TOO_LONG: &str = "参与人用户ID过长";
    pub(crate) fn read_transaction_required() -> Error {
        Error::ValidationError("单据注册管理读取必须使用快照事务".into())
    }

    pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
    pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
    pub(crate) fn record_transaction_required() -> Error {
        Error::Internal("参与记录必须使用活动事务".into())
    }

    pub(crate) fn staff_required() -> Error {
        Error::ValidationError("人员不能为空，请重新选择".into())
    }

    pub(crate) fn value_failed() -> Error {
        Error::Internal("历史参与修订号损坏".into())
    }

    pub(crate) const WORKFLOW_ACTION_NORMALIZE_REQUIRED_TEXT: &str = "操作者过长";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn order_approval_source_missing() -> Error {
        Error::Internal("订单审批缺少权威来源".into())
    }

    pub(crate) fn approval_contract_failed() -> Error {
        Error::Internal("审批合同材料读取授权未装配".into())
    }

    pub(crate) const APPROVAL_OBJECT_INVALID: &str = "审批升级对象读取未接线，已按安全策略拒绝";
    pub(crate) fn approval_read_failed() -> Error {
        Error::Internal("审批读取授权事件未装配".into())
    }

    pub(crate) fn approval_scope_failed() -> Error {
        Error::Internal("审批范围事实未装配".into())
    }

    pub(crate) fn approval_source_failed() -> Error {
        Error::Internal("审批来源读取授权未装配".into())
    }

    pub(crate) fn approval_source_readiness_approval_read_failed() -> Error {
        Error::Internal("审批读取授权就绪检查未装配".into())
    }

    pub(crate) const CLOSE_FAILED: &str = "W29 关闭适配未接线";
    pub(crate) fn command_invalid() -> Error {
        Error::ValidationError("工作流审计动作或命令身份无效".into())
    }

    pub(crate) const FULFILLMENT_FAILED: &str = "履约责任适配未接线";
    pub(crate) const MATCHES_ITEM_BUSINESS_OBJECT_TYPE_FAILED: &str = "集成改派适配未接线";
    pub(crate) fn object_number_required() -> Error {
        Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
    }

    pub(crate) const OBJECT_VERSION_CONFLICT: &str = "业务对象";
    pub(crate) fn persist_attempt_failed() -> Error {
        Error::Internal("工作流尝试审计端口未接线".into())
    }

    pub(crate) fn persist_failed() -> Error {
        Error::Internal("审计端口未接线".into())
    }

    pub(crate) fn supplier_failed() -> Error {
        Error::Internal("供应商申请业务确认资格未装配".into())
    }

    pub(crate) fn supplier_read_failed() -> Error {
        Error::Internal("供应商申请读取范围未装配".into())
    }

    pub(crate) const TASK_CLOSE_FAILED: &str = "异常任务关闭功能尚未接入，请联系管理员核对";
    pub(crate) fn task_object_failed() -> Error {
        Error::Internal("任务对象范围授权未装配".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn load_registered_document_not_found() -> Error {
        Error::NotFound("业务单据未注册".into())
    }

    pub(crate) const NUMBER_REQUIRED: &str = "单据编号不能为空";
    pub(crate) const NUMBER_TOO_LONG: &str = "单据编号过长";
    pub(crate) const OBJECT_REQUIRED: &str = "业务对象ID不能为空";
    pub(crate) const OBJECT_TOO_LONG: &str = "业务对象ID过长";
    pub(crate) const ORGANIZATION_REQUIRED: &str = "责任组织不能为空";
    pub(crate) const ORGANIZATION_TOO_LONG: &str = "责任组织过长";
    pub(crate) const ROLE_REQUIRED: &str = "责任角色不能为空";
    pub(crate) const ROLE_TOO_LONG: &str = "责任角色过长";
}

pub(crate) mod work_item;

pub(crate) mod work_item_command {
    use crate::Error;

    pub(crate) fn command_invalid() -> Error {
        Error::Internal("业务命令收据格式无效".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同提交，请重新发起操作".into())
    }
}

pub(crate) mod stock_adjustment;

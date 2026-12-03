//! 按业务能力管理的错误文案。

pub(crate) mod order_to_cash {
    use crate::Error;

    pub(crate) const ACCEPTANCE_READ_NOT_FOUND: &str = "目标账号不存在、已失效或不具备销售验收读取与执行资格";
    pub(crate) fn contract_not_found_or_inaccessible() -> Error {
        Error::NotFound("合同不存在或无权查看".into())
    }

    pub(crate) fn contract_restricted() -> Error {
        Error::BusinessLogicError("只能补录当前已生效合同".into())
    }

    pub(crate) fn contract_revision_changed() -> Error {
        Error::ConflictError("所选合同版本已变化，请刷新后重试".into())
    }

    pub(crate) fn contract_revision_conflict() -> Error {
        Error::ConflictError("所选合同版本已不是当前可用版本，请刷新后重新选择".into())
    }

    pub(crate) fn contract_revision_invalid() -> Error {
        Error::ValidationError("合同版本不属于所选合同".into())
    }

    pub(crate) fn contract_revision_missing() -> Error {
        Error::ConflictError("缺少所选合同版本，请刷新后重试".into())
    }

    pub(crate) fn contract_revision_not_found() -> Error {
        Error::NotFound("合同版本不存在".into())
    }

    pub(crate) fn contract_revision_owner_mismatch() -> Error {
        Error::ConflictError("合同版本归属或结算主体已变化，请刷新后重试".into())
    }

    pub(crate) fn contract_sales_order_disallowed() -> Error {
        Error::ValidationError("无合同销售单不得指定合同版本".into())
    }

    pub(crate) fn contract_sales_order_required() -> Error {
        Error::ValidationError("无合同销售单必须选择客户".into())
    }

    pub(crate) fn contract_sales_order_selection_required() -> Error {
        Error::ValidationError("无合同销售单必须选择我方结算主体".into())
    }

    pub(crate) fn contract_sales_order_settlement_required() -> Error {
        Error::ValidationError("无合同销售单的结算主体必须填写在约定条款中".into())
    }

    pub(crate) fn contract_settlement_mismatch() -> Error {
        Error::ConflictError("合同当前结算主体与所选版本不一致，请刷新后重试".into())
    }

    pub(crate) fn contract_submission_unavailable() -> Error {
        Error::BusinessLogicError("合同当前不可用于新销售提交".into())
    }

    pub(crate) fn create_mismatch() -> Error {
        Error::Internal("销售建单幂等收据与创建人不一致".into())
    }

    pub(crate) fn customer_create_blocked() -> Error {
        Error::BusinessLogicError("客户已停用，禁止创建新销售单".into())
    }

    pub(crate) fn customer_inquiry_required() -> Error {
        Error::ValidationError("销售客户必须与询价客户一致".into())
    }

    pub(crate) fn delete_not_found() -> Error {
        Error::ValidationError("销售建单凭证不存在或已删除".into())
    }

    pub(crate) fn handle_task_mismatch() -> Error {
        Error::ConflictError("待处理的供给分配任务与当前销售责任范围不一致，请刷新后核对".into())
    }

    pub(crate) const HANDOVER_SALES_ORDER_FAILED: &str = "销售交接幂等收据缺失";
    pub(crate) fn inquiry_source_disallowed() -> Error {
        Error::ValidationError("询价来源只适用于实物与服务销售，不能同时使用选品方案来源".into())
    }

    pub(crate) fn line_handle_conflict() -> Error {
        Error::ConflictError("同一销售明细组存在多条待处理的供给分配任务，请联系管理员核对".into())
    }

    pub(crate) fn line_invalid() -> Error {
        Error::ValidationError("销售明细行数过多，请分单处理".into())
    }

    pub(crate) const NUMBER_MISSING: &str = "缺少本次操作编号，请重新打开当前页面后再办理";
    pub(crate) fn order_to_cash_number_missing() -> Error {
        Error::ValidationError("缺少本次操作编号，请重新打开当前页面后再办理".into())
    }

    pub(crate) const OWNER_APPROVER_DISALLOWED: &str =
        "拟交接的负责人是当前审批人，不能同时负责提交和审批，请另选负责人";
    pub(crate) const OWNER_BLOCKED: &str = "目标已是当前负责人，无需交接";
    pub(crate) fn party_name_invalid() -> Error {
        Error::ValidationError("主体不存在或已停用，请重新选择".into())
    }

    pub(crate) const PREPARE_HANDOVER_ORDER_SALES_ORDER_REVISION_CHANGED: &str =
        "销售单责任或版本已变化，请刷新后重试";
    pub(crate) const READ_SALES_ORDER_FORBIDDEN: &str =
        "接收人无权读取交接后的销售单，请核对数据范围和个人上限";
    pub(crate) const REASON_REQUIRED: &str = "交接原因不能为空";
    pub(crate) const RECEIPT_RESULT_INVALID: &str = "销售交接回执结果种类无效";
    pub(crate) fn replay_creation_with_executor_receipt_result_invalid() -> Error {
        Error::Internal("销售建单回执结果种类无效".into())
    }

    pub(crate) fn revalidate_sales_order_revision_changed() -> Error {
        Error::ConflictError("销售单责任或版本已变化，请刷新后重试".into())
    }

    pub(crate) fn revision_missing() -> Error {
        Error::ConflictError("主体缺少有效资料版本".into())
    }

    pub(crate) fn revision_not_found() -> Error {
        Error::ConflictError("主体资料版本不存在或归属不一致".into())
    }

    pub(crate) fn sales_order_approval_changed() -> Error {
        Error::ConflictError("销售单的审批状态已变化，未能提交审批，请刷新后核对".into())
    }

    pub(crate) fn sales_order_approval_conflict() -> Error {
        Error::ConflictError("卡券销售单请从统一审批待办办理".into())
    }

    pub(crate) fn sales_order_approval_workflow_conflict() -> Error {
        Error::ConflictError("该销售单没有可用的审批流程，请联系管理员核对流程后再提交".into())
    }

    pub(crate) fn sales_order_approval_workflow_mismatch() -> Error {
        Error::ConflictError("销售单的审批流程版本不一致，请联系管理员核对".into())
    }

    pub(crate) fn sales_order_binding_required() -> Error {
        Error::Internal("销售单必须绑定已发布定义".into())
    }

    pub(crate) fn sales_order_contract_changed() -> Error {
        Error::ConflictError("销售单合同或版本已变化，请刷新后重试".into())
    }

    pub(crate) fn sales_order_contract_disallowed() -> Error {
        Error::ConflictError("不能移除销售单合同".into())
    }

    pub(crate) fn sales_order_create_unsupported() -> Error {
        Error::ConflictError("卡券销售单不支持单独创建审批待办，请从销售单提交审批".into())
    }

    pub(crate) fn sales_order_customer_not_found() -> Error {
        Error::NotFound("销售单客户不存在，无法形成应收".into())
    }

    pub(crate) fn sales_order_line_unavailable() -> Error {
        Error::ValidationError("销售单没有明细，无法启动审批".into())
    }

    pub(crate) fn sales_order_missing() -> Error {
        Error::Internal("销售建单幂等收据对应销售单缺失".into())
    }

    pub(crate) fn sales_order_not_found_or_inaccessible() -> Error {
        Error::NotFound("销售单不存在或无权操作".into())
    }

    pub(crate) fn sales_order_revision_changed() -> Error {
        Error::ConflictError("销售单版本已变化，请刷新后重试".into())
    }

    pub(crate) fn sales_order_settlement_missing() -> Error {
        Error::ValidationError("销售单缺少结算主体，请补全后再提交审批".into())
    }

    pub(crate) fn sales_order_submission_not_found() -> Error {
        Error::BusinessLogicError("找不到销售单提交时的归属信息，请联系销售经办人核对".into())
    }

    pub(crate) fn sales_order_withdraw_conflict() -> Error {
        Error::ConflictError("销售单没有可撤回的提交版本".into())
    }

    pub(crate) fn sales_proposal_not_found_or_inaccessible() -> Error {
        Error::NotFound("销售方案不存在或无权查看".into())
    }

    pub(crate) fn selection_contract_required() -> Error {
        Error::ValidationError("有关同时必须选择合同版本".into())
    }

    pub(crate) fn settlement_required() -> Error {
        Error::ValidationError("我方结算主体必须是启用的我方公司".into())
    }

    pub(crate) fn submission_command_missing() -> Error {
        Error::Internal("销售提交启动收据缺少领域命令结果".into())
    }

    pub(crate) const SUBMISSION_MISSING: &str = "销售提交幂等收据对应快照缺失";
    pub(crate) const SUBMISSION_OBJECT_MISMATCH: &str = "销售提交幂等收据与业务对象不一致";
    pub(crate) const SUBMISSION_RECEIPT_INVALID: &str = "销售提交回执结果种类无效";
    pub(crate) fn task_key_missing() -> Error {
        Error::Internal("供给分配任务缺少责任键".into())
    }

    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) fn working_copy_not_found() -> Error {
        Error::NotFound("工作副本不存在".into())
    }

    pub(crate) fn working_copy_owner_mismatch() -> Error {
        Error::ConflictError("工作副本归属已变化".into())
    }

    pub(crate) fn replay_conflict(action: &str) -> Error {
        let message = match action {
            "sales_order.create" => "本次操作编号已用于另一张销售单的创建，请核对原建单记录",
            "sales_order.submit" => "本次操作编号已用于另一项销售提交，请核对原提交记录",
            "sales_order.handover" => "本次操作编号已用于另一项销售交接，请核对原交接记录",
            _ => "本次操作编号已用于另一项销售操作，请核对原办理记录",
        };
        Error::ConflictError(message.to_string())
    }

    pub(crate) const ORDER_APPROVAL_DEFINITION_MISSING: &str = "销售单绑定的审批定义不存在";
}

pub(crate) mod sales_change {
    use crate::Error;

    pub(crate) fn adapter_from_spec_sales_change_approval_changed() -> Error {
        Error::Internal("销售变更单审批适配器登记不完整".into())
    }

    pub(crate) fn approval_binding_changed() -> Error {
        Error::ConflictError("无有效审批绑定的销售变更单不得提交".into())
    }

    pub(crate) fn approval_submission_record_changed() -> Error {
        Error::ConflictError("原销售变更的审批提交记录不完整，请先查看审批状态，不要重复提交".into())
    }

    pub(crate) fn cancel_change_stage_sales_change_changed() -> Error {
        Error::NotFound("销售变更单不存在或无权操作".into())
    }

    pub(crate) fn invoicing_amount_changed() -> Error {
        Error::ConflictError("销售变更后的可开票金额不足以覆盖已有申请，请先处理占用额度的开票申请".into())
    }

    pub(crate) fn line_changed() -> Error {
        Error::ValidationError("销售变更明细行数过多，请减少明细后再保存".into())
    }

    pub(crate) fn line_quantity_changed() -> Error {
        Error::ValidationError("销售变更明细没有数量，无法启动审批".into())
    }

    pub(crate) fn sales_change_approval_changed() -> Error {
        Error::ValidationError("该销售变更单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn sales_change_approval_status_changed() -> Error {
        Error::ConflictError("销售变更单的审批状态已变化，未能提交审批，请刷新后核对".into())
    }

    pub(crate) fn sales_change_approval_workflow_changed() -> Error {
        Error::ConflictError("销售变更单的审批流程版本不一致，请联系管理员核对".into())
    }

    pub(crate) fn sales_change_binding_changed() -> Error {
        Error::Internal("销售变更单必须绑定已发布定义".into())
    }

    pub(crate) fn sales_change_changed() -> Error {
        Error::NotFound("销售变更单不存在".into())
    }

    pub(crate) const SALES_CHANGE_CHANGED_NOT_FOUND_OR_INACCESSIBLE: &str = "销售变更单不存在或无权操作";
    pub(crate) fn sales_change_line_changed() -> Error {
        Error::ValidationError("销售变更单没有明细，无法启动审批".into())
    }

    pub(crate) fn sales_change_settlement_changed() -> Error {
        Error::ValidationError("销售变更单缺少结算主体，请补充后再提交".into())
    }

    pub(crate) fn sales_order_base_revision_not_found() -> Error {
        Error::NotFound("销售单基准版本不存在".into())
    }

    pub(crate) fn sales_order_current_revision_changed() -> Error {
        Error::ConflictError("销售单当前版本已变化，请重新核对变更基准".into())
    }

    pub(crate) fn source_sales_order_not_found() -> Error {
        Error::NotFound("来源销售单不存在".into())
    }

    pub(crate) const SUBMISSION_APPROVAL_NOT_FOUND: &str =
        "找不到销售变更原先提交审批的单据内容，请联系管理员核对";

    pub(crate) const CHANGE_APPROVAL_DEFINITION_MISSING: &str = "销售变更单绑定的审批定义不存在";
}

pub(crate) mod sales_inquiry {
    use crate::Error;

    pub(crate) fn attachment_not_found() -> Error {
        Error::Forbidden("内部附件不存在或不可使用".into())
    }

    pub(crate) fn customer_name_missing() -> Error {
        Error::BusinessLogicError("客户主体缺少有效名称".into())
    }

    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("客户不存在或当前不可选用".into())
    }

    pub(crate) fn fee_duplicate() -> Error {
        Error::ValidationError("费用分摊身份重复".into())
    }

    pub(crate) fn fee_invalid() -> Error {
        Error::ValidationError("费用分摊须为 1 至 100 项".into())
    }

    pub(crate) fn import_source_missing() -> Error {
        Error::ValidationError("导入来源文件及行号缺失或过长".into())
    }

    pub(crate) fn import_supplier_invalid() -> Error {
        Error::ValidationError("每次须导入 1 至 1000 条供应商回复".into())
    }

    pub(crate) fn inquiry_command_failed() -> Error {
        Error::Internal("询价销售命令分派错误".into())
    }

    pub(crate) const INQUIRY_COMMAND_MISSING: &str = "询价命令回执缺少冻结状态";
    pub(crate) fn inquiry_command_receipt_missing() -> Error {
        Error::Internal("询价命令回执缺少冻结结果".into())
    }

    pub(crate) fn inquiry_fee_blocked() -> Error {
        Error::BusinessLogicError("仅可向本询价关联的生效销售分摊费用".into())
    }

    pub(crate) const INQUIRY_FEE_CHANGED: &str = "询价费用或可用余额已变化，请重新查询";
    pub(crate) const INQUIRY_FEE_MISSING: &str = "询价费用快照缺失";
    pub(crate) const INQUIRY_FEE_SOURCE_NOT_FOUND: &str = "询价费用来源不存在或不适用";
    pub(crate) fn inquiry_not_found_or_inaccessible() -> Error {
        Error::NotFound("询价不存在或无权查看".into())
    }

    pub(crate) fn inquiry_permission_forbidden() -> Error {
        Error::Forbidden("当前账号不具备此次询价操作所需的全部权限，请联系管理员".into())
    }

    pub(crate) fn inquiry_procurement_blocked() -> Error {
        Error::BusinessLogicError("询价责任采购账号已失效".into())
    }

    pub(crate) fn inquiry_procurement_failed() -> Error {
        Error::Internal("询价采购命令分派错误".into())
    }

    pub(crate) fn inquiry_product_disallowed() -> Error {
        Error::Forbidden("当前已不负责该询价商品，不能发起新一轮报价".into())
    }

    pub(crate) fn inquiry_product_disallowed_exceeded() -> Error {
        Error::ValidationError("询价商品行不能超过 200 行".into())
    }

    pub(crate) const INQUIRY_RESULT_MISSING: &str = "询价接受结果缺少费用快照";
    pub(crate) fn inquiry_scope_out_of_range() -> Error {
        Error::Internal("询价反馈轮次超出范围".into())
    }

    pub(crate) fn inquiry_task_changed() -> Error {
        Error::ConflictError("询价任务责任或版本已变化，请刷新".into())
    }

    pub(crate) fn inquiry_task_mismatch() -> Error {
        Error::ConflictError("询价任务与当前询价需求或责任范围不一致，请刷新后重试".into())
    }

    pub(crate) fn inquiry_task_missing() -> Error {
        Error::ConflictError("询价任务缺少当前责任人".into())
    }

    pub(crate) fn inquiry_task_not_found_or_inaccessible() -> Error {
        Error::NotFound("当前询价任务不存在或无权操作".into())
    }

    pub(crate) fn key_chars_count_invalid() -> Error {
        Error::ValidationError("操作号不能为空且不得超过 256 字符".into())
    }

    pub(crate) fn procurement_configuration_not_found() -> Error {
        Error::ValidationError("采购责任配置中的人员不存在或已停用，请维护配置后重新提交".into())
    }

    pub(crate) fn procurement_inquiry_blocked() -> Error {
        Error::BusinessLogicError("目标采购已负责本询价其他任务，请保持一人一组责任行".into())
    }

    pub(crate) fn procurement_inquiry_disallowed() -> Error {
        Error::ValidationError("采购询价任务不能使用其他资源权限".into())
    }

    pub(crate) const PROCUREMENT_INQUIRY_INVALID: &str = "请从采购询价页面办理此操作";
    pub(crate) fn query_exceeded() -> Error {
        Error::BusinessLogicError("关联销售超过单次查询限制".into())
    }

    pub(crate) fn record_inquiry_conflict() -> Error {
        Error::ConflictError("原办理记录不属于当前询价，请核对所选询价单".into())
    }

    pub(crate) fn record_inquiry_unavailable() -> Error {
        Error::ConflictError("无法确认原办理记录与本次询价操作相符，请先核对询价进度".into())
    }

    pub(crate) fn renew_work_inquiry_task_changed() -> Error {
        Error::ConflictError("询价需求或任务已变化，请从采购询价列表刷新后重试".into())
    }

    pub(crate) const REPLAY_RECEIPT_RECORD_INQUIRY_CONFLICT: &str =
        "原办理记录不属于当前询价，请核对所选询价单";
    pub(crate) fn request_requirement_version_inquiry_conflict() -> Error {
        Error::ConflictError("报价表对应的需求或反馈轮次已变化，请重新生成报价表".into())
    }

    pub(crate) fn require_customer_customer_not_found() -> Error {
        Error::NotFound("客户主体不存在".into())
    }

    pub(crate) fn sales_inquiry_customer_not_found() -> Error {
        Error::BusinessLogicError("客户主体修订不存在".into())
    }

    pub(crate) const SALES_INQUIRY_INVALID: &str = "请从销售询价页面办理此操作";
    pub(crate) fn sales_inquiry_resource_invalid() -> Error {
        Error::ValidationError("销售询价访问器收到其他资源权限".into())
    }

    pub(crate) fn sales_order_not_found() -> Error {
        Error::NotFound("关联销售单不存在".into())
    }

    pub(crate) fn sku_product_not_found() -> Error {
        Error::ValidationError("商品不存在或当前不可选用，SKU 版本或单位已失效".into())
    }
}

pub(crate) mod sales_inquiry_access {
    pub(crate) const INQUIRY_SOURCE_INVALID: &str = "询价未登记来源关系";
    pub(crate) const PROCUREMENT_INQUIRY_INVALID: &str = "采购询价没有来源映射";
    pub(crate) const QUERY_INQUIRY_UNSUPPORTED: &str = "当前查询条件不支持此询价授权范围，请调整后重试";
    pub(crate) const QUERY_PROCUREMENT_UNSUPPORTED: &str =
        "当前查询条件不支持此采购询价授权范围，请调整后重试";
}

pub(crate) mod sales_selection {
    use crate::Error;

    pub(crate) fn accepted_forbidden() -> Error {
        Error::Forbidden("访问密码有误，请核对后重新输入".into())
    }

    pub(crate) fn input_selection_forbidden() -> Error {
        Error::Forbidden("请先输入选品访问密码".into())
    }

    pub(crate) fn owner_organization_required() -> Error {
        Error::ValidationError("销售负责人与业务组织必填".into())
    }

    pub(crate) fn password_hash_failed() -> Error {
        Error::Internal("密码设置失败".into())
    }

    pub(crate) fn password_hash_invalid() -> Error {
        Error::ValidationError("访问密码须为8至64个字符".into())
    }

    pub(crate) fn public_access_failed() -> Error {
        Error::Internal("密码设置暂不可用".into())
    }

    pub(crate) fn public_unlock_failed() -> Error {
        Error::Internal("密码验证失败".into())
    }

    pub(crate) const READ_CUSTOMER_NOT_FOUND: &str = "未能读取所选客户资料，请刷新后重新选择客户";
    pub(crate) fn request_blocked() -> Error {
        Error::BusinessLogicError("请求过于频繁，请稍后重试".into())
    }

    pub(crate) fn sales_selection_failed() -> Error {
        Error::Internal("密码验证暂不可用".into())
    }

    pub(crate) const SAVE_SELECTION_SELECTION_PREPARE_FAILED: &str = "未能保存选品图片，请重新准备选品资料";
    pub(crate) fn selection_booklet_forbidden() -> Error {
        Error::Forbidden("选品册尚未设置访问密码，请联系业务员".into())
    }

    pub(crate) fn selection_booklet_not_found_or_inaccessible() -> Error {
        Error::NotFound("选品册不存在或无权查看".into())
    }

    pub(crate) const SELECTION_IMAGE_UNAVAILABLE: &str = "选品图片暂无法打开，请刷新后重新查看";
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn customer_not_found_or_inaccessible() -> Error {
        Error::NotFound("客户不存在或无权查看".into())
    }

    pub(crate) fn sales_order_not_found() -> Error {
        Error::NotFound("销售单不存在".into())
    }

    pub(crate) fn submission_unavailable() -> Error {
        Error::ValidationError("无法确认提交人账号，请重新登录后再提交".into())
    }
}

pub(crate) mod test_data {
    use crate::Error;

    pub(crate) fn invalid_order_numbers() -> Error {
        Error::ValidationError("每批请输入 1 至 20 个有效的销售单号".into())
    }

    pub(crate) fn invalid_reason() -> Error {
        Error::ValidationError("请填写隔离原因，最多 200 字".into())
    }

    pub(crate) fn preview_changed() -> Error {
        Error::ConflictError("单据或关联记录已变化，请重新预览".into())
    }

    pub(crate) fn restore_changed() -> Error {
        Error::ConflictError("隔离记录已变化，请刷新并核对批次".into())
    }

    pub(crate) fn batch_missing() -> Error {
        Error::NotFound("找不到该隔离批次".into())
    }

    pub(crate) fn chain_too_large() -> Error {
        Error::ValidationError("关联记录过多，请减少本批销售单后重试".into())
    }

    pub(crate) fn invalid_chain() -> Error {
        Error::ConflictError("关联记录缺少有效标识，请核对原单".into())
    }
}

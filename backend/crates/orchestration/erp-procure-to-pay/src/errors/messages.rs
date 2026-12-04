//! 按业务能力管理的错误文案。

pub(crate) mod procure_to_pay {
    use crate::Error;

    pub(crate) fn approval_binding_changed() -> Error {
        Error::ConflictError("无有效审批绑定的采购变更单不得提交".into())
    }

    pub(crate) const APPROVAL_INSTANCE_MISSING: &str = "审批实例缺少当前执行";
    pub(crate) const APPROVAL_TASK_STATUS_CONFLICT: &str = "当前审批任务状态不完整，请刷新后核对或联系管理员";
    pub(crate) fn arrangement_task_procurement_effective_revision_missing() -> Error {
        Error::ConflictError("采购生效版本缺失".into())
    }

    pub(crate) fn base_revision_not_found() -> Error {
        Error::NotFound("基准版本不存在".into())
    }

    pub(crate) fn build_purchase_change_snapshot_procurement_line_changed() -> Error {
        Error::ValidationError("采购变更明细行数过多，请减少明细后再办理".into())
    }

    pub(crate) fn collection_supplier_mismatch() -> Error {
        Error::BusinessLogicError("收款供应商或付款条件与本轮询价费用依据不一致，请重新确认".into())
    }

    pub(crate) fn collection_supplier_not_found() -> Error {
        Error::ValidationError("收款供应商不存在，请先建立供应商档案".into())
    }

    pub(crate) const CURRENT_LINES_SOURCE_SALES_ORDER_MISSING: &str = "来源销售单缺少当前版本";
    pub(crate) fn draft_submission_not_found() -> Error {
        Error::NotFound("草稿提交不存在".into())
    }

    pub(crate) const END_MISSING: &str = "取消计划缺少结束执行";
    pub(crate) fn enrich_change_lines_with_current_sales_revision_source_sales_order_not_found() -> Error {
        Error::NotFound("来源销售单不存在".into())
    }

    pub(crate) fn fee_conflict() -> Error {
        Error::ConflictError("该费用行已确认发生，请刷新后查看".into())
    }

    pub(crate) fn fee_invalid() -> Error {
        Error::ValidationError("请上传费用发生凭证".into())
    }

    pub(crate) fn fee_not_found() -> Error {
        Error::NotFound("费用行不存在".into())
    }

    pub(crate) fn fee_tax_rate_missing() -> Error {
        Error::BusinessLogicError("费用行缺少进项税率".into())
    }

    pub(crate) const GUARD_CHANGE_START_PROCUREMENT_CHANGE_ORDER_CHANGED: &str =
        "采购变更单的审批状态已变化，未能提交审批，请刷新后核对";
    pub(crate) fn inquiry_fee_delete_disallowed() -> Error {
        Error::ValidationError("询价费用行不能删除，请通过金额调整保留来源".into())
    }

    pub(crate) fn inquiry_fee_disallowed() -> Error {
        Error::ValidationError("询价费用的原询价来源和所属销售单不能更换，请核对费用明细".into())
    }

    pub(crate) fn inquiry_fee_missing() -> Error {
        Error::BusinessLogicError("本轮询价费用缺少已确认的收款依据".into())
    }

    pub(crate) fn inquiry_fee_source_conflict() -> Error {
        Error::ConflictError("本操作号已用于其他询价费用来源".into())
    }

    pub(crate) fn inquiry_fee_source_disallowed() -> Error {
        Error::ValidationError("询价费用来源不能移除".into())
    }

    pub(crate) fn inquiry_missing() -> Error {
        Error::Forbidden("当前账号缺少完整询价操作资格".into())
    }

    pub(crate) fn inquiry_procurement_blocked() -> Error {
        Error::BusinessLogicError("询价责任采购账号已失效".into())
    }

    pub(crate) fn inquiry_procurement_disallowed() -> Error {
        Error::ValidationError("询价采购资格不能使用其他资源权限".into())
    }

    pub(crate) fn line_generate_missing() -> Error {
        Error::BusinessLogicError("电子交付明细缺少销售分配，无法生成交付草稿".into())
    }

    pub(crate) const NUMBER_PROCUREMENT_CONFLICT: &str = "本次操作编号已用于其他采购提交，请核对原提交记录";
    pub(crate) fn number_purchase_order_conflict() -> Error {
        Error::ConflictError("本次操作编号已用于其他采购单创建，请核对原建单记录".into())
    }

    pub(crate) fn payment_changed() -> Error {
        Error::ConflictError("付款安排已变化，请刷新查看申请进度".into())
    }

    pub(crate) fn payment_task_not_found() -> Error {
        Error::NotFound("付款安排任务不存在".into())
    }

    pub(crate) fn payment_update_conflict() -> Error {
        Error::ConflictError("付款安排已更新，请刷新后重新安排".into())
    }

    pub(crate) const PERSIST_CANCEL_RUNTIME_REVISION_INVALID: &str = "取消后执行版本非法";
    pub(crate) fn persist_formalized_order_write_purchase_order_not_found() -> Error {
        Error::NotFound("采购单不存在".into())
    }

    pub(crate) fn prepare_submit_source_not_found() -> Error {
        Error::NotFound("业务单据未注册".into())
    }

    pub(crate) const PROCUREMENT_APPROVAL_SUBMISSION_CHANGED: &str =
        "原采购变更的审批提交记录不完整，请先查看审批状态，不要重复提交";
    pub(crate) fn procurement_approval_submission_changed_not_found() -> Error {
        Error::NotFound("采购变更审批提交不存在".into())
    }

    pub(crate) fn procurement_batch_index_out_of_range() -> Error {
        Error::ValidationError("采购批次审计事件索引超出计划".into())
    }

    pub(crate) fn procurement_batch_out_of_range() -> Error {
        Error::ValidationError("采购批次审计事件序号超出可用范围".into())
    }

    pub(crate) fn procurement_change_order_approval_changed() -> Error {
        Error::Internal("采购变更单审批适配器登记不完整".into())
    }

    pub(crate) fn procurement_change_order_binding_changed_required() -> Error {
        Error::Internal("采购变更单必须绑定已发布定义".into())
    }

    pub(crate) fn procurement_change_order_changed() -> Error {
        Error::ValidationError("该采购变更单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn procurement_change_order_changed_not_found() -> Error {
        Error::NotFound("采购变更单不存在".into())
    }

    pub(crate) fn procurement_change_order_line_changed_unavailable() -> Error {
        Error::ValidationError("采购变更单没有明细，无法启动审批".into())
    }

    pub(crate) fn procurement_change_order_sales_order_changed_missing() -> Error {
        Error::ValidationError("采购变更单关联的销售单缺少结算主体，请补充后再提交".into())
    }

    pub(crate) fn procurement_changed() -> Error {
        Error::ConflictError("采购责任规则或相关基础资料已变化，请重新提交审批".into())
    }

    pub(crate) fn procurement_create_not_found() -> Error {
        Error::Internal("采购创建幂等收据引用的采购单不存在".into())
    }

    pub(crate) fn procurement_draft_already_submitted() -> Error {
        Error::ConflictError("当前采购草稿已提交并锁定，请刷新查看最新状态".into())
    }

    pub(crate) fn procurement_draft_failed() -> Error {
        Error::Internal("采购草稿保存收据版本超前".into())
    }

    pub(crate) fn procurement_draft_mismatch() -> Error {
        Error::Internal("采购草稿作废收据与当前状态不一致".into())
    }

    pub(crate) fn procurement_effective_revision_conflict() -> Error {
        Error::ConflictError("采购依据中的生效版本不属于所选销售单，请核对来源销售单".into())
    }

    pub(crate) fn procurement_effective_revision_missing() -> Error {
        Error::ConflictError("原采购生效版本缺失".into())
    }

    pub(crate) fn procurement_fee_duplicate() -> Error {
        Error::ValidationError("采购费用明细重复，请核对后再提交".into())
    }

    pub(crate) const PROCUREMENT_HANDLE_CONFLICT: &str = "采购依据已处理，请刷新后查看";
    pub(crate) fn procurement_inquiry_changed() -> Error {
        Error::ValidationError("采购变更不能添加原单以外的询价费用来源，请另建费用采购".into())
    }

    pub(crate) fn procurement_line_changed() -> Error {
        Error::ValidationError("采购变更明细没有数量，无法启动审批".into())
    }

    pub(crate) fn procurement_owner_changed() -> Error {
        Error::ConflictError("采购负责人授权策略已变化，请重新提交审批".into())
    }

    pub(crate) fn procurement_owner_conflict() -> Error {
        Error::ConflictError("采购负责人授权策略正在变化，请重试".into())
    }

    pub(crate) fn procurement_owner_missing() -> Error {
        Error::ConflictError("采购负责人缺失，无法安排付款跟进".into())
    }

    pub(crate) fn procurement_payment_conflict() -> Error {
        Error::ConflictError("采购付款主体与采购依据中的销售结算主体不符，请核对来源销售单".into())
    }

    pub(crate) fn procurement_payment_restricted() -> Error {
        Error::Forbidden("只能安排本人负责的采购付款跟进".into())
    }

    pub(crate) fn procurement_query_failed() -> Error {
        Error::ValidationError("采购责任预览查询状态异常，请刷新页面后重试".into())
    }

    pub(crate) fn procurement_receipt_changed() -> Error {
        Error::Internal("采购变更回执缺少业务对象".into())
    }

    pub(crate) fn procurement_record_conflict() -> Error {
        Error::ConflictError("原采购建单记录不属于当前经办人，请核对建单记录".into())
    }

    pub(crate) fn procurement_record_not_found() -> Error {
        Error::ConflictError("找不到该采购采用专项报价的记录，请先核对原采购单再提交".into())
    }

    pub(crate) fn procurement_scope_not_found() -> Error {
        Error::ConflictError("找不到原采购采用专项报价时的有效范围，请联系采购经办人核对".into())
    }

    pub(crate) fn procurement_status_changed() -> Error {
        Error::ValidationError("采购责任预览过程中页面状态已变化，请刷新后重试".into())
    }

    pub(crate) fn procurement_submission_changed() -> Error {
        Error::ConflictError("采购变更的原提交记录与送审单据内容不符，请联系管理员核对".into())
    }

    pub(crate) const PROCUREMENT_SUBMISSION_MISMATCH: &str = "采购提交幂等回执与领域结果事实不一致";
    pub(crate) fn procurement_submission_not_found() -> Error {
        Error::ConflictError("找不到采购变更原先提交审批的单据内容，请联系管理员核对".into())
    }

    pub(crate) const PROCUREMENT_SUBMISSION_OBJECT_MISMATCH: &str = "采购提交幂等收据与业务对象不一致";
    pub(crate) const PROCUREMENT_SUBMISSION_PURCHASE_ORDER_NOT_FOUND: &str =
        "采购提交幂等收据引用的采购单不存在";
    pub(crate) const PROCUREMENT_SUBMISSION_RECEIPT_NOT_FOUND: &str =
        "采购提交幂等回执引用的不可变提交不存在";
    pub(crate) fn procurement_unit_price_conflict() -> Error {
        Error::ConflictError("专项采购的单价或税率与原报价不符，请按已采用的报价填写".into())
    }

    pub(crate) const PROCUREMENT_UPDATE_CONFLICT: &str = "采购依据已更新，请刷新后重新登记";
    pub(crate) fn procurement_write_failed() -> Error {
        Error::Internal("采购正式化写入计划已消费".into())
    }

    pub(crate) fn procurement_write_missing() -> Error {
        Error::Internal("采购正式化写入计划缺少采购结果".into())
    }

    pub(crate) fn product_changed() -> Error {
        Error::ConflictError("销售商品行已变化，请重新核对交付安排".into())
    }

    pub(crate) fn purchase_line_invalid() -> Error {
        Error::ValidationError("采购明细行数过多，请分单处理".into())
    }

    pub(crate) fn purchase_line_quantity_unavailable() -> Error {
        Error::ValidationError("采购明细没有数量，无法启动审批".into())
    }

    pub(crate) fn purchase_order_approval_changed() -> Error {
        Error::ConflictError("采购单的审批状态已变化，未能提交审批，请刷新后核对".into())
    }

    pub(crate) fn purchase_order_approval_failed() -> Error {
        Error::Internal("采购单审批适配器登记不完整".into())
    }

    pub(crate) fn purchase_order_approval_submission_missing() -> Error {
        Error::ConflictError("采购单缺少当前审批提交".into())
    }

    pub(crate) fn purchase_order_approval_unsupported() -> Error {
        Error::ValidationError("该采购单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn purchase_order_approval_workflow_conflict() -> Error {
        Error::ConflictError("该采购单没有可用的审批流程，请联系管理员核对流程后再提交".into())
    }

    pub(crate) fn purchase_order_binding_required() -> Error {
        Error::Internal("采购单必须绑定已发布定义".into())
    }

    pub(crate) fn purchase_order_effective_revision_missing() -> Error {
        Error::BusinessLogicError("采购单缺少当前生效版本".into())
    }

    pub(crate) fn purchase_order_fee_blocked() -> Error {
        Error::BusinessLogicError("采购单生效后才能确认费用发生".into())
    }

    pub(crate) fn purchase_order_generate_invalid() -> Error {
        Error::ValidationError("采购单尚未生成采购单号，请刷新后重试".into())
    }

    pub(crate) fn purchase_order_line_unavailable() -> Error {
        Error::ValidationError("采购单没有明细，无法启动审批".into())
    }

    pub(crate) fn purchase_order_missing() -> Error {
        Error::ValidationError("采购单缺少业务部门，请补充后再提交审批".into())
    }

    pub(crate) fn purchase_order_not_effective() -> Error {
        Error::BusinessLogicError("采购单尚未生效，无法刷新入库进度".into())
    }

    pub(crate) const PURCHASE_ORDER_NOT_FOUND: &str = "原采购单不存在";
    pub(crate) fn purchase_order_submission_already_submitted() -> Error {
        Error::ConflictError("采购单已提交或已生效，请勿重复提交".into())
    }

    pub(crate) fn purchase_order_submission_failed() -> Error {
        Error::Internal("采购单提交后丢失".into())
    }

    pub(crate) fn quantity_changed() -> Error {
        Error::ConflictError("供货选项、供货条件或可供数量已变化，请核对选源后再提交".into())
    }

    pub(crate) const QUANTITY_UPDATE_CONFLICT: &str = "可分配供给数量已更新，请刷新后重试";
    pub(crate) fn record_purchase_order_conflict() -> Error {
        Error::ConflictError("原建单记录与当前采购单不符，请核对采购单详情".into())
    }

    pub(crate) fn replay_saved_draft_number_procurement_conflict() -> Error {
        Error::ConflictError("本次操作编号已用于其他采购操作，请核对原办理记录".into())
    }

    pub(crate) const RETURN_CONFLICT: &str = "已登记实际退货，请完成款票处理和采购改单，不能维持原采购金额";
    pub(crate) const REVISION_INVALID: &str = "取消后实例版本非法";
    pub(crate) const SALES_ORDER_CHANGED: &str = "销售单已再次变更，请刷新后重新登记";
    pub(crate) const SALES_ORDER_CURRENT_REVISION_MISSING: &str = "销售单缺少当前版本，无法计算采购剩余量";
    pub(crate) fn sales_order_effective_revision_missing() -> Error {
        Error::BusinessLogicError("销售单缺少当前生效版本".into())
    }

    pub(crate) fn sales_order_not_effective() -> Error {
        Error::ConflictError("关联的销售单尚未生效，请确认销售单生效后再试".into())
    }

    pub(crate) fn sales_order_revision_already_effective() -> Error {
        Error::NotFound("关联的已生效销售单版本不存在，请刷新后核对".into())
    }

    pub(crate) fn sales_order_settlement_already_effective() -> Error {
        Error::ConflictError("关联的已生效销售单缺少我方结算主体名称，请先补充后再试".into())
    }

    pub(crate) fn save_procurement_unavailable() -> Error {
        Error::ConflictError("无法将本次保存与原采购变更记录对应，请刷新后核对保存结果".into())
    }

    pub(crate) fn save_record_conflict() -> Error {
        Error::ConflictError("原保存记录不属于当前采购草稿，请核对所选采购单".into())
    }

    pub(crate) fn scope_quantity_changed() -> Error {
        Error::ConflictError("专项报价采用范围、原价或数量已变化，请重新确认选源".into())
    }

    pub(crate) const SCOPE_WORK_ITEM_CONFLICT: &str =
        "同一责任范围存在多条待办的供给分配任务，请联系管理员核对";
    pub(crate) fn service_line_missing() -> Error {
        Error::BusinessLogicError("线下服务明细缺少销售分配，无法生成服务履约草稿".into())
    }

    pub(crate) fn source_purchase_order_not_found() -> Error {
        Error::NotFound("来源采购单不存在".into())
    }

    pub(crate) fn source_sales_order_current_revision_missing() -> Error {
        Error::BusinessLogicError("来源销售单缺少当前版本".into())
    }

    pub(crate) const SOURCE_SALES_ORDER_MISSING: &str =
        "来源销售单的商品明细缺少规格资料，请核对销售单后再采购";
    pub(crate) const SOURCE_SALES_ORDER_NOT_FOUND: &str = "来源销售单不存在";
    pub(crate) fn start_change_approval_purchase_order_not_found() -> Error {
        Error::NotFound("原采购单不存在".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("提交已审核或已失效，请勿重复生效".into())
    }

    pub(crate) fn submission_not_found() -> Error {
        Error::NotFound("待审核提交不存在".into())
    }

    pub(crate) fn submission_procurement_unavailable() -> Error {
        Error::ConflictError("无法将本次提交与原采购变更记录对应，请先核对审批状态".into())
    }

    pub(crate) fn submission_record_mismatch() -> Error {
        Error::ConflictError("本次选源提交记录与当前操作人或来源销售单不一致，请刷新后重新操作".into())
    }

    pub(crate) const SUBMISSION_UNAVAILABLE: &str = "无法确认提交人账号，请重新登录后再提交";
    pub(crate) fn supplier_line_missing() -> Error {
        Error::BusinessLogicError("供应商直发明细缺少销售分配，无法生成发货草稿".into())
    }

    pub(crate) const TASK_HANDLE_NOT_FOUND: &str = "供给分配任务不存在或不可处理";
    pub(crate) const TASK_NOT_FOUND: &str = "供给分配任务在同步后不存在";
    pub(crate) const TASK_SCOPE_EMPTY: &str = "供给分配任务责任范围为空";
    pub(crate) fn task_status_invalid() -> Error {
        Error::Internal("选源幂等收据中的任务状态非法".into())
    }

    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) fn validate_delivery_sales_order_effective_revision_missing() -> Error {
        Error::ConflictError("销售单缺少生效版本".into())
    }

    pub(crate) fn verify_snapshot_purchase_order_not_found() -> Error {
        Error::NotFound("找不到采购单送审时的资料，请联系管理员核对".into())
    }

    pub(crate) fn void_record_conflict() -> Error {
        Error::ConflictError("原作废记录不属于当前采购草稿，请核对所选采购单".into())
    }

    pub(crate) fn warehouse_configuration_not_configured() -> Error {
        Error::ValidationError("目标仓库未配置合格入库经办人，请先完成仓库责任配置".into())
    }

    pub(crate) fn warehouse_fulfillment_disallowed() -> Error {
        Error::ValidationError("非仓库履约不能指定目标收货仓".into())
    }

    pub(crate) fn warehouse_fulfillment_required() -> Error {
        Error::ValidationError("仓库履约必须先选择目标收货仓".into())
    }

    pub(crate) fn warehouse_invalid() -> Error {
        Error::ValidationError("目标仓库已停用，请重新选择后再创建采购单".into())
    }

    pub(crate) fn warehouse_not_found() -> Error {
        Error::NotFound("目标仓库不存在，请重新选择".into())
    }

    pub(crate) const WITHDRAW_APPROVAL_INSTANCE_CONFLICT: &str = "没有可撤回的审批实例";
    pub(crate) const WITHDRAW_COMMAND_RESTRICTED: &str = "撤回命令身份只能冻结一次";
    pub(crate) const WITHDRAW_UNAVAILABLE: &str = "无法确认撤回人账号，请重新登录后再办理";
    pub(crate) const WORK_ITEM_PROCUREMENT_NOT_FOUND: &str =
        "找不到该供给分配待办原先负责的采购范围，请联系管理员核对";
    pub(crate) const WORK_ITEM_SCOPE_CONFLICT: &str = "该供给分配待办没有对应的责任范围，请联系管理员核对";

    pub(crate) const CHANGE_APPROVAL_DEFINITION_MISSING: &str = "采购变更单绑定的审批定义不存在";
    pub(crate) const ORDER_APPROVAL_DEFINITION_MISSING: &str = "采购单绑定的审批定义不存在";
    pub(crate) const PURCHASE_OWNER_AUTHORIZATION_MISSING: &str =
        "当前采购责任人账号不可用或缺少后续履约权限，请先调整角色后再创建采购单";
    pub(crate) const WAREHOUSE_RECEIVING_OWNER_AUTHORIZATION_MISSING: &str =
        "目标仓库入库经办人账号不可用或权限不足，请先更新仓库责任配置";
}

pub(crate) mod purchase_correspondence {
    pub(crate) const COMMAND_CODE_FAILED: &str = "发件命令编码失败";
    pub(crate) const CONFIGURATION_PROCUREMENT_NOT_CONFIGURED: &str =
        "尚未配置采购邮件服务，请联系系统管理员";
    pub(crate) const PROCUREMENT_RECORD_CONFLICT: &str =
        "已有采购邮件记录与本次发送内容不符，请先核对发件记录";
}

pub(crate) mod purchase_responsibility {
    pub(crate) fn fulfillment_purchase_order_missing() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("履约任务引用的采购单不存在".into())
    }

    pub(crate) fn purchase_responsibility_ineligible() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("已完成或已作废采购单不能变更责任人".into())
    }

    pub(crate) fn purchase_responsibility_mismatch() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError(
            "采购单责任人与当前履约任务责任不一致，请刷新责任事实后重试".into(),
        )
    }

    pub(crate) fn open_purchase_fulfillment_tasks_changed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("采购单开放履约任务已变化，请刷新后重试".into())
    }
}

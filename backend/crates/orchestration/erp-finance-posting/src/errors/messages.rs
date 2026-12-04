//! 按业务能力管理的错误文案。

pub(crate) mod finance_posting {
    use crate::Error;

    pub(crate) const ACCOUNT_COLLECTION_CONFLICT: &str = "所选账户与申请送审时的收款账户不符，请刷新后核对";
    pub(crate) fn account_missing() -> Error {
        Error::ConflictError("原余额执行缺少账户依据".into())
    }

    pub(crate) fn account_not_found() -> Error {
        Error::NotFound("预存款账户不存在".into())
    }

    pub(crate) fn account_supplier_invalid() -> Error {
        Error::ConflictError("预存款账户停用、主体、供应商或币种不符合本次申请".into())
    }

    pub(crate) const APPLY_NOT_FOUND: &str = "留抵余额不存在";
    pub(crate) fn apply_red_invoice_not_found() -> Error {
        Error::NotFound("原蓝票不存在".into())
    }

    pub(crate) fn apply_red_invoice_requires_eligible_state() -> Error {
        Error::BusinessLogicError("只有已登记的蓝票可以被红冲".into())
    }

    pub(crate) fn approval_binding_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的客户回款单不得提交".into())
    }

    pub(crate) const APPROVAL_DEFINITION_MISSING: &str = "申请缺少审批定义";
    pub(crate) const APPROVAL_END_ALREADY_ENDED: &str =
        "该申请的财务审批已结束，不能再从原待办查看完整收款账号";
    pub(crate) const APPROVAL_NODE_MISSING: &str = "启动申请缺少审批节点";
    pub(crate) fn approval_payment_conflict() -> Error {
        Error::ConflictError("审批决定不属于当前付款申请提交版本".into())
    }

    pub(crate) const APPROVAL_RECORD_UNAVAILABLE: &str =
        "原回款审批记录不完整，无法核对是否为同一次提交，请先查看回款单审批状态";
    pub(crate) fn approval_revision_changed() -> Error {
        Error::ConflictError("审批主题版本已变化，请刷新后重试".into())
    }

    pub(crate) const APPROVAL_STATUS_CHANGED: &str = "申请审批启动状态已变化";
    pub(crate) const APPROVAL_WORKFLOW_MISSING: &str = "申请缺少审批流程";
    pub(crate) const ATTACHMENT_NOT_FOUND: &str = "申请附件不存在";
    pub(crate) const ATTACHMENT_UNAVAILABLE: &str = "申请附件已不可用";
    pub(crate) const AUTHORIZE_PAYMENT_RESULT_PAYMENT_NOT_FOUND: &str =
        "找不到原付款对应的获批申请资料，请联系财务核对";
    pub(crate) const AUTHORIZE_PAYMENT_RESULT_PAYMENT_TASK_CHANGED: &str = "原付款任务责任资格已变化";
    pub(crate) const AUTHORIZE_PAYMENT_RESULT_PAYMENT_TASK_NOT_FOUND: &str = "原付款申请任务不存在";
    pub(crate) const AUTHORIZE_REVEAL_TASK_PAYMENT_TASK_NOT_FOUND: &str = "付款申请任务不存在";
    pub(crate) const AUTHORIZE_REVEAL_TASK_REQUIRES_ELIGIBLE_STATE: &str =
        "只有当前付款申请任务责任人可以查看收款账号";
    pub(crate) const AUTHORIZE_TASK_PAYMENT_TASK_NOT_FOUND: &str = "申请付款任务不存在";
    pub(crate) const BANK_RECEIPT_SNAPSHOT_NOT_FOUND: &str = "银行回单不存在";
    pub(crate) const CLOSE_EXECUTION_TASK_TASK_NOT_FOUND: &str = "申请执行任务不存在";
    pub(crate) const COLLECTION_ACCOUNT_CHANGED: &str = "收款账户已变化，请重新核对并提交";
    pub(crate) const COLLECTION_ACCOUNT_CONFLICT: &str = "实际收款账户与申请获批时的账户不符，请核对后再登记";
    pub(crate) const COLLECTION_ACCOUNT_MISSING: &str = "申请缺少批准收款账户";
    pub(crate) const COLLECTION_ACCOUNT_NOT_FOUND: &str = "收款账户不存在";
    pub(crate) const COLLECTION_ACCOUNT_RECORD_CONFLICT: &str =
        "该申请没有送审时的收款账户记录，请联系财务核对";
    pub(crate) const COLLECTION_ACCOUNT_SUPPLIER_CONFLICT: &str = "指定收款账户不属于供应商或已失效";
    pub(crate) const COLLECTION_FORBIDDEN: &str = "当前账号无权查看完整收款账号，请联系有权限的同事";
    pub(crate) fn collection_supplier_not_found() -> Error {
        Error::ValidationError("收款供应商不存在".into())
    }

    pub(crate) fn command_receipt_missing() -> Error {
        Error::Internal("财务登记缺少完整命令回执，请核对原办理结果".into())
    }

    pub(crate) fn command_requested_payable_account_requested_receivable_account_conflict() -> Error {
        Error::ConflictError("红票号码已登记，请核对原登记记录".into())
    }

    pub(crate) const CREATE_REVISION_DISALLOWED: &str = "新申请不能指定已有版本";
    pub(crate) const CURRENT_ASSET_EXPECTED_CONFLICT: &str = "银行回单已变化，请刷新后重试";
    pub(crate) fn customer_approval_changed() -> Error {
        Error::ConflictError("客户回款单的审批状态已变化，未能提交审批，请刷新后核对".into())
    }

    pub(crate) fn customer_approval_conflict() -> Error {
        Error::ConflictError("客户回款须在审批最终通过后自动过账，请先完成审批".into())
    }

    pub(crate) fn customer_approval_failed() -> Error {
        Error::Internal("客户回款单审批适配器登记不完整".into())
    }

    pub(crate) fn customer_approval_unsupported() -> Error {
        Error::ValidationError("该客户回款单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn customer_approval_workflow_conflict() -> Error {
        Error::ConflictError("该客户回款单没有可用的审批流程，请联系管理员核对".into())
    }

    pub(crate) fn customer_approval_workflow_mismatch() -> Error {
        Error::ConflictError("客户回款单的审批流程版本不一致，请联系管理员核对".into())
    }

    pub(crate) fn customer_binding_required() -> Error {
        Error::Internal("客户回款单必须绑定已发布定义".into())
    }

    pub(crate) const CUSTOMER_COMMAND_INVALID: &str = "客户回款命令动作无效";
    pub(crate) const CUSTOMER_NOT_FOUND: &str = "客户回款单不存在";
    pub(crate) const DB_PAYABLE_ACCOUNTS_CONSUME_PAYMENT_REQUEST_CONFLICT: &str = "批准未付额度已变化";
    pub(crate) const ENSURE_BANK_RECEIPT_ASSET_NOT_FOUND: &str = "本次银行回单尚未登记，请核对付款附件";
    pub(crate) const ENSURE_COMPANY_PAYMENT_NOT_FOUND: &str = "我方付款主体不存在或已失效";
    pub(crate) fn ensure_final_approve_posting_requires_pending_approval() -> Error {
        Error::ConflictError("只有审批中的客户回款单可以由最终通过动作过账".into())
    }

    pub(crate) fn ensure_postable_draft_invoice_conflict() -> Error {
        Error::ConflictError("发票已登记，请勿重复提交".into())
    }

    pub(crate) fn evidence_receipt_invoice_file_unavailable() -> Error {
        Error::ValidationError("无法核对本次上传的发票文件，请重新上传".into())
    }

    pub(crate) fn existing_account_id_basis_conflict() -> Error {
        Error::ConflictError("执行组已有其他资金依据，请核实原占用".into())
    }

    pub(crate) fn fee_invalid() -> Error {
        Error::ValidationError("请上传费用凭证".into())
    }

    pub(crate) fn fee_not_found() -> Error {
        Error::NotFound("附加费用不存在".into())
    }

    pub(crate) fn fee_required() -> Error {
        Error::ValidationError("财务费用登记必须有一份可核对真实内容的凭证".into())
    }

    pub(crate) fn fee_sales_order_missing() -> Error {
        Error::Internal("附加费用缺少销售单分配".into())
    }

    pub(crate) fn fee_sales_order_owner_mismatch() -> Error {
        Error::NotFound("附加费用归属销售单不存在".into())
    }

    pub(crate) fn file_missing() -> Error {
        Error::ValidationError("回款凭证缺少文件内容清单".into())
    }

    pub(crate) fn file_required() -> Error {
        Error::ValidationError("回款凭证必须使用本次上传的文件".into())
    }

    pub(crate) fn find_red_idempotent_conflict() -> Error {
        Error::ConflictError("红票号码已登记，请勿重复提交".into())
    }

    pub(crate) fn fulfillment_binding_blocked() -> Error {
        Error::BusinessLogicError("本申请没有已补齐履约资料并绑定该账户的供应商执行组".into())
    }

    pub(crate) const HANDLER_PAYMENT_DISALLOWED: &str = "不能查看其他经办人或付款申请的付款登记结果";
    pub(crate) fn invoice_approval_binding_disallowed() -> Error {
        Error::Internal("发票注册行不得预置审批绑定".into())
    }

    pub(crate) fn invoice_approval_disallowed() -> Error {
        Error::Internal("发票不得注册审批适配器".into())
    }

    pub(crate) const INVOICE_ATTACHMENT_DISALLOWED: &str = "发票附件不能重复";
    pub(crate) const INVOICE_ATTACHMENT_INVALID: &str = "发票附件最多 32 个";
    pub(crate) const INVOICE_ATTACHMENT_NOT_FOUND: &str = "发票附件不存在";
    pub(crate) fn invoice_binding_required() -> Error {
        Error::Internal("发票必须是 NO_APPROVAL，不得绑定流程".into())
    }

    pub(crate) fn invoice_conflict() -> Error {
        Error::ConflictError("发票号码已登记，请勿重复提交".into())
    }

    pub(crate) fn invoice_create_required() -> Error {
        Error::Internal("发票创建必须跳过审批绑定".into())
    }

    pub(crate) fn invoice_create_restricted() -> Error {
        Error::Internal("发票创建只能注册 Invoice 单据".into())
    }

    pub(crate) const INVOICE_FILE_UNAVAILABLE: &str = "无法核对本次上传的发票文件，请重新上传";
    pub(crate) fn invoice_invoicing_not_found() -> Error {
        Error::NotFound("发票关联开票申请不存在".into())
    }

    pub(crate) fn invoice_mismatch() -> Error {
        Error::Internal("发票政策类型不匹配".into())
    }

    pub(crate) const INVOICE_MISSING: &str = "发票过账缺少业务事件引用";
    pub(crate) fn invoice_not_found() -> Error {
        Error::NotFound("发票不存在".into())
    }

    pub(crate) const INVOICE_READ_FAILED: &str = "进项发票回读越过授权读取阶段";
    pub(crate) fn invoice_source_not_found() -> Error {
        Error::NotFound("发票实际来源子账不存在".into())
    }

    pub(crate) fn invoice_task_mismatch() -> Error {
        Error::BusinessLogicError("发票往来主体与当前任务的应收子账不一致".into())
    }

    pub(crate) fn invoice_unit_missing() -> Error {
        Error::ValidationError("发票缺少往来单位，请先补全发票资料".into())
    }

    pub(crate) fn invoice_write_disallowed() -> Error {
        Error::Internal("发票为 NO_APPROVAL，不得写入审批绑定".into())
    }

    pub(crate) fn invoicing_changed() -> Error {
        Error::ConflictError("开票申请额度已变化，请刷新后重新核对".into())
    }

    pub(crate) fn invoicing_command_failed() -> Error {
        Error::Internal("开票申请命令动作未登记".into())
    }

    pub(crate) fn invoicing_forbidden() -> Error {
        Error::Forbidden("当前账号不可办理该开票申请".into())
    }

    pub(crate) fn invoicing_not_found() -> Error {
        Error::NotFound("开票申请不存在".into())
    }

    pub(crate) const INVOICING_RECEIVABLE_MISMATCH: &str = "开票申请与当前销售应收或客户不一致";
    pub(crate) const INVOICING_SUBMISSION_ALREADY_SUBMITTED: &str = "开票申请已提交，请刷新页面查看最新结果";
    pub(crate) fn invoicing_task_already_closed() -> Error {
        Error::Forbidden("当前开票任务已关闭或您不是当前责任人，请刷新工作台后核对".into())
    }

    pub(crate) fn invoicing_task_changed() -> Error {
        Error::ConflictError("开票任务版本已变化，请刷新工作台任务后重试".into())
    }

    pub(crate) const INVOICING_TASK_CONFLICT: &str = "此开票任务没有已批准的申请，请从销售单发起开票申请";
    pub(crate) fn invoicing_task_mismatch() -> Error {
        Error::BusinessLogicError("销项开票任务责任身份与应收子账不一致，请联系管理员修复后重试".into())
    }

    pub(crate) const INVOICING_TASK_MISSING: &str = "开票任务缺少实际分配人";
    pub(crate) fn invoicing_task_not_found() -> Error {
        Error::NotFound("开票任务关联的应收往来子账不存在".into())
    }

    pub(crate) fn invoicing_work_item_restricted() -> Error {
        Error::BusinessLogicError("本次销项开票只能关联当前待办对应的应收账款，请核对所选账款".into())
    }

    pub(crate) fn load_customer_receipt_customer_not_found() -> Error {
        Error::NotFound("客户回款单不存在".into())
    }

    pub(crate) const LOAD_TASK_NOT_FOUND: &str = "财务办理任务不存在";
    pub(crate) const LOAD_WORK_ITEM_NOT_FOUND: &str = "找不到财务待办关联的业务单据，请联系管理员核对";
    pub(crate) fn lock_account_receivable_not_found() -> Error {
        Error::NotFound("销售应收不存在".into())
    }

    pub(crate) const MARK_REQUEST_STARTED_APPROVAL_STATUS_CHANGED: &str = "申请审批状态已变化，请刷新后重试";
    pub(crate) const NUMBER_CONFLICT: &str = "本次操作编号已用于其他抵扣内容，请核对原抵扣记录";
    pub(crate) fn number_fee_conflict() -> Error {
        Error::ConflictError("本次操作编号已用于另一笔附加费用登记，请核对原登记".into())
    }

    pub(crate) fn order_no_duplicate() -> Error {
        Error::ConflictError("回款单号已存在，请刷新后重试".into())
    }

    pub(crate) const ORDERED_ALLOCATION_ACCOUNTS_PAYABLE_NOT_FOUND: &str = "应付往来子账不存在";
    pub(crate) const PAYABLE_NOT_FOUND: &str = "应付分录不存在";
    pub(crate) const PAYABLE_SUPPLIER_NOT_FOUND: &str = "应付子账供应商不存在";
    pub(crate) fn payment_account_owner_mismatch() -> Error {
        Error::ConflictError("批准付款账户或归属已变化，请处理原未付部分并重新申请".into())
    }

    pub(crate) fn payment_purchase_revision_mismatch() -> Error {
        Error::ConflictError("付款申请采购版本与来源单不匹配".into())
    }

    pub(crate) fn payment_purchase_subject_mismatch() -> Error {
        Error::ConflictError("付款申请采购主体与精确销售来源不一致".into())
    }

    pub(crate) fn payment_request_source_paused() -> Error {
        Error::ConflictError(
            "来源销售已减少本采购的商品数量或移除商品，请先让采购经办人处理采购变更，再提交付款申请".into(),
        )
    }

    pub(crate) fn payment_source_sales_order_missing() -> Error {
        Error::ConflictError("付款申请来源销售单不存在".into())
    }

    pub(crate) fn payment_source_sales_revision_missing() -> Error {
        Error::ConflictError("付款申请来源销售版本不存在".into())
    }

    pub(crate) const PAYMENT_APPROVAL_CONFLICT: &str = "原付款与对应申请的审批记录不符，请联系财务核对";
    pub(crate) const PAYMENT_APPROVAL_DISALLOWED: &str = "付款申请人不得审批本人申请";
    pub(crate) const PAYMENT_APPROVAL_UNAVAILABLE: &str =
        "无法确定付款申请的首位审批待办，请联系管理员检查审批流程";
    pub(crate) const PAYMENT_ATTACHMENT_DISALLOWED: &str = "请随本次付款登记上传银行回单，不得引用既有附件";
    pub(crate) const PAYMENT_CHANGED: &str = "付款申请已变化，请刷新后重新核对";
    pub(crate) const PAYMENT_COLLECTION_CONFLICT: &str =
        "原付款与申请获批时的付款主体、收款账户或各采购单的付款金额不符，请联系财务核对";
    pub(crate) const PAYMENT_COMMAND_NOT_FOUND: &str = "付款命令回执引用不存在";
    pub(crate) const PAYMENT_HANDLE_CONFLICT: &str = "当前付款申请没有待处理的付款任务，请刷新后核对状态";
    pub(crate) const PAYMENT_HANDLE_OUT_OF_RANGE: &str = "付款分配合计超出可处理金额，请核对各笔金额";
    pub(crate) const PAYMENT_INVALID: &str = "本次付款只允许一份已批准申请";
    pub(crate) const PAYMENT_MISMATCH: &str = "留抵原付款主体与本申请不一致";
    pub(crate) fn payment_not_found() -> Error {
        Error::NotFound("付款申请不存在".into())
    }

    pub(crate) const PAYMENT_ORDER_DUPLICATE: &str = "付款单号已存在，请刷新后重试";
    pub(crate) fn payment_owner_mismatch() -> Error {
        Error::ConflictError("该付款申请没有归属部门，请先补全申请资料".into())
    }

    pub(crate) fn payment_payable_missing() -> Error {
        Error::Internal("付款过账缺少应付核销结果".into())
    }

    pub(crate) const PAYMENT_PROCUREMENT_CONFLICT: &str = "付款分录不在批准申请采购范围内";
    pub(crate) const PAYMENT_PROCUREMENT_MISSING: &str = "付款申请缺少采购来源";
    pub(crate) fn payment_procurement_not_found() -> Error {
        Error::NotFound("付款申请采购来源不存在".into())
    }

    pub(crate) const PAYMENT_RECORD_CONFLICT: &str = "原付款没有获批申请记录，请联系财务核对";
    pub(crate) fn payment_reservation_changed() -> Error {
        Error::ConflictError("付款申请占用金额已变化，请刷新后重试".into())
    }

    pub(crate) const PAYMENT_RESULT_NOT_FOUND: &str = "原付款结果不存在";
    pub(crate) fn payment_revision_changed() -> Error {
        Error::ConflictError("付款申请版本已变化，请刷新后重试".into())
    }

    pub(crate) const PAYMENT_SALES_ORDER_ALREADY_EFFECTIVE: &str =
        "付款申请关联的已生效销售单不存在，请刷新后核对";
    pub(crate) const PAYMENT_SALES_ORDER_REVISION_ALREADY_EFFECTIVE_NOT_FOUND: &str =
        "付款申请关联的已生效销售单版本不存在，请刷新后核对";
    pub(crate) const PAYMENT_SOURCE_CHANGED: &str =
        "付款申请来源销售单或付款主体已变化，请处理未付申请后重新申请";
    pub(crate) const PAYMENT_SUBMISSION_ALREADY_SUBMITTED: &str = "付款申请已提交";
    pub(crate) const PAYMENT_SUPPLIER_MISMATCH: &str = "实际付款供应商或收款账户与申请不一致";
    pub(crate) const PAYMENT_TASK_CHANGED: &str = "付款任务版本已变化，请刷新后重试";
    pub(crate) const PAYMENT_TASK_FORBIDDEN: &str = "原付款申请任务的当前出纳账号已失效";
    pub(crate) const PAYMENT_TASK_MISSING: &str = "原付款申请任务缺少指定出纳";
    pub(crate) const PAYMENT_TASK_NOT_FOUND: &str = "付款任务不存在";
    pub(crate) fn payment_unsupported() -> Error {
        Error::ValidationError("付款申请不支持此操作，请从申请详情重新选择".into())
    }

    pub(crate) const PAYMENT_WORK_ITEM_NOT_FOUND: &str = "找不到原付款待办对应的申请版本，请联系财务核对";
    pub(crate) const PENDING_ASSETS_CONTAINS_ID_ASSET_ID_INVALID: &str =
        "所选银行回单并非本次上传，请重新上传";
    pub(crate) const POST_ALLOCATION_PAYMENT_NOT_FOUND: &str = "留抵原付款不存在";
    pub(crate) const PREPARE_START_PLAN_PAYMENT_APPROVAL_DISALLOWED: &str =
        "付款申请人不得审批本人申请，请配置合格财务审批人";
    pub(crate) const PROCUREMENT_AMOUNT_CONFLICT: &str = "冲正采购或金额不属于原付款分配";
    pub(crate) const PROCUREMENT_CHANGED: &str = "采购可申请余额已变化，请刷新后重新核对";
    pub(crate) const PROCUREMENT_EFFECTIVE_REVISION_NOT_FOUND: &str = "采购生效版本不存在";
    pub(crate) fn procurement_invalid() -> Error {
        Error::ValidationError("采购执行组过多，请分组核查后执行余额".into())
    }

    pub(crate) fn procurement_payable_disallowed() -> Error {
        Error::ValidationError("销项红票不能指定采购应付".into())
    }

    pub(crate) const PROCUREMENT_PAYABLE_FAILED: &str =
        "采购应付余额异常，请先处理已生效的金额调整和未付占用后再试";
    pub(crate) const PROCUREMENT_PAYABLE_FORBIDDEN: &str =
        "当前账号无权为该采购应付款发起申请，请联系有权限的同事";
    pub(crate) const PROCUREMENT_PAYABLE_MISMATCH: &str = "分录与所选采购应付不一致";
    pub(crate) const PROCUREMENT_PAYABLE_NOT_FOUND: &str = "采购应付不存在";
    pub(crate) const PROCUREMENT_PAYMENT_INVALID: &str = "所选采购跨我方付款主体，请按主体分组分别申请";
    pub(crate) const PROCUREMENT_PAYMENT_REQUIRED: &str = "采购付款主体必须为有效的我方公司";
    pub(crate) const PROCUREMENT_PAYMENT_RESTRICTED: &str = "只能对已生效采购发起付款申请";
    pub(crate) const PROCUREMENT_REVISION_CHANGED: &str =
        "采购正式版本或付款主体已变化，请处理未付部分并重新申请";
    pub(crate) const PROCUREMENT_SOURCE_CHANGED: &str =
        "批准采购来源或可付余额已变化，请处理未付部分并重新申请";
    pub(crate) const PROCUREMENT_SUPPLIER_MISMATCH: &str =
        "采购供应商、生效金额与应付账款不一致，请核对后重试";
    pub(crate) fn product_amount_must_equal() -> Error {
        Error::ConflictError("本批商品金额与运费合计不等于批准预算，请核对金额".into())
    }

    pub(crate) const PUBLISH_INVOICING_CONFLICT: &str = "请先发布开票申请审批流程";
    pub(crate) const PUBLISH_PAYMENT_CONFLICT: &str = "尚未发布付款申请审批流程，请联系管理员设置";
    pub(crate) const PUBLISH_PROCUREMENT_CONFLICT: &str = "请先发布采购付款申请审批流程";
    pub(crate) const PURCHASE_ORDER_RECORD_NOT_FOUND: &str =
        "找不到该采购单生效时的记录，请联系采购经办人核对";
    pub(crate) const READ_CHANGED: &str = "银行回单读取资格已变化，请刷新后重试";
    pub(crate) fn read_invoicing_forbidden() -> Error {
        Error::Forbidden("当前账号无权读取开票申请的来源销售单".into())
    }

    pub(crate) fn read_source_forbidden() -> Error {
        Error::Forbidden("无权读取该回款的完整资金来源".into())
    }

    pub(crate) const READ_TASK_DISALLOWED: &str = "不能读取其他任务的抵扣结果";
    pub(crate) fn receipt_missing() -> Error {
        Error::Internal("财务登记回执缺少成本事实".into())
    }

    pub(crate) fn receipt_reservation_missing() -> Error {
        Error::Internal("原余额执行回执缺少可核实的资金占用".into())
    }

    pub(crate) fn receivable_customer_mismatch() -> Error {
        Error::ConflictError("应收客户与来源销售单不一致".into())
    }

    pub(crate) fn receivable_disallowed() -> Error {
        Error::ValidationError("进项红票不能指定销售应收".into())
    }

    pub(crate) fn receivable_not_found() -> Error {
        Error::NotFound("应收子账不存在".into())
    }

    pub(crate) fn receivable_record_conflict() -> Error {
        Error::ConflictError("应收记录引用的销售版本不属于该销售单，请联系财务核对".into())
    }

    pub(crate) fn receivable_source_required() -> Error {
        Error::ConflictError("卡券应收必须按来源销售单当前生效的内容登记，请刷新后核对".into())
    }

    pub(crate) fn record_invoice_execution_invoicing_task_not_found() -> Error {
        Error::NotFound("销项开票执行任务不存在".into())
    }

    pub(crate) const RECORD_PAYMENT_CONFLICT: &str = "原操作记录不属于这份付款申请，请核对申请和办理记录";
    pub(crate) const RECORD_PAYMENT_EXECUTION_ACCOUNT_MISSING: &str = "批准申请缺少账户";
    pub(crate) const REGISTERED_VIEW_INVOICE_MISSING: &str = "进项发票回读缺少授权执行边界";
    pub(crate) const REJECT_APPROVAL_REVISION_CHANGED: &str = "审批主题版本已变化，请刷新后重试";
    pub(crate) const REJECT_CLIENT_PAYMENT_PROCUREMENT_PAYABLE_CONFLICT: &str =
        "旧采购应付直付入口已停止，请从已批准付款申请登记付款";
    pub(crate) fn reject_legacy_payment_reveal_procurement_payable_conflict() -> Error {
        Error::ConflictError("旧采购应付直付入口已停止，请先提交并批准采购付款申请".into())
    }

    pub(crate) const REOPEN_TASK_PAYMENT_CHANGED: &str = "原付款申请执行责任已变化，请先处理任务资格后冲正";
    pub(crate) fn replay_record_payment_conflict() -> Error {
        Error::ConflictError("原预存款支付记录不属于这份付款申请，请核对申请和支付记录".into())
    }

    pub(crate) fn replay_task_not_found() -> Error {
        Error::NotFound("原余额执行任务不存在".into())
    }

    pub(crate) const REQUIRE_ALLOCATION_SOURCES_WRITE_OFF_SOURCE_NOT_FOUND: &str = "核销来源子账不存在";
    pub(crate) fn require_entry_task_not_found() -> Error {
        Error::NotFound("财务办理任务不存在".into())
    }

    pub(crate) const RESERVATION_AMOUNT_CHANGED: &str = "批准占用金额已变化";
    pub(crate) fn reservation_conflict() -> Error {
        Error::ConflictError("执行组已有资金占用，请查询原执行结果".into())
    }

    pub(crate) const RESTORE_RESERVATION_UNAVAILABLE: &str = "冲正后无法恢复原批准占用，请处理申请";
    pub(crate) fn result_len_invalid() -> Error {
        Error::ValidationError("本次余额执行组超过一千项，请按批准来源分组执行".into())
    }

    pub(crate) fn result_status_failed() -> Error {
        Error::ValidationError("回款结果核验状态异常，请刷新页面后重试".into())
    }

    pub(crate) const RETRY_INVALID: &str = "请刷新申请后重试";
    pub(crate) const REVISION_DISALLOWED: &str = "新建申请不能指定已有版本";
    pub(crate) const REVISION_INVALID: &str = "请提供申请版本";
    pub(crate) fn sales_order_owner_mismatch() -> Error {
        Error::NotFound("成本归属销售单不存在".into())
    }

    pub(crate) fn save_draft_disallowed() -> Error {
        Error::ValidationError("保存草稿不得改变原单身份或往来主体".into())
    }

    pub(crate) fn save_file_invalid() -> Error {
        Error::ValidationError("每笔回款最多保存 32 个凭证文件".into())
    }

    pub(crate) fn selection_supplier_invalid() -> Error {
        Error::ValidationError("原申请未选择供应商预存款方式".into())
    }

    pub(crate) const SOURCE_FAILED: &str = "申请来源超限";
    pub(crate) fn source_payable_not_found() -> Error {
        Error::NotFound("来源应付不存在".into())
    }

    pub(crate) const SOURCE_PROCUREMENT_CONFLICT: &str =
        "来源销售已减量或移除本采购的商品，采购依据处理完成前暂停付款";
    pub(crate) const SOURCE_PROCUREMENT_NOT_FOUND: &str = "来源采购不存在";
    pub(crate) fn source_purchase_order_not_found() -> Error {
        Error::NotFound("来源采购单不存在".into())
    }

    pub(crate) const SOURCE_SALES_ORDER_DISALLOWED: &str = "不能更换申请来源销售单";
    pub(crate) fn source_sales_order_not_found() -> Error {
        Error::NotFound("来源销售单不存在".into())
    }

    pub(crate) const START_SUBMISSION_ALREADY_SUBMITTED: &str = "申请已提交，请刷新查看结果";
    pub(crate) const SUBMISSION_ALREADY_SUBMITTED: &str = "申请已提交，请刷新后重试";
    pub(crate) fn submission_draft_missing() -> Error {
        Error::ValidationError("提交已有回款草稿时缺少回款单据信息，请刷新后重试".into())
    }

    pub(crate) fn submission_draft_revision_missing() -> Error {
        Error::ValidationError("提交已有回款草稿时缺少版本信息，请刷新页面核对后再试".into())
    }

    pub(crate) const SUBMISSION_PAYMENT_INVALID: &str = "本次提交与当前打开的付款申请不符，请重新选择申请";
    pub(crate) const SUBMISSION_RECORD_CONFLICT: &str = "原回款提交记录与当前回款单不符，请核对办理记录";
    pub(crate) const SUBMISSION_RESULT_FAILED: &str = "批量申请提交结果不完整";
    pub(crate) fn submission_unavailable() -> Error {
        Error::ValidationError("无法确认提交人账号，请重新登录后再提交".into())
    }

    pub(crate) fn supplier_blocked() -> Error {
        Error::BusinessLogicError("供应商执行已发送或停止，请先核实原资金结果".into())
    }

    pub(crate) fn supplier_fulfillment_conflict() -> Error {
        Error::ConflictError("这批供应商履约不在原申请获批的采购范围内，请核对申请".into())
    }

    pub(crate) fn supplier_fulfillment_missing() -> Error {
        Error::BusinessLogicError("这批供应商履约尚无已批准的预算，请核对付款申请".into())
    }

    pub(crate) fn supplier_fulfillment_owner_mismatch() -> Error {
        Error::ConflictError("供应商履约使用的对接账号与获批的预存款账户归属不符，请核对账户".into())
    }

    pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商不存在";
    pub(crate) const SUPPLIER_PAYMENT_DISALLOWED: &str = "供应商付款为 NO_APPROVAL，不得写入审批绑定";
    pub(crate) const SUPPLIER_PAYMENT_ORDER_NOT_FOUND: &str = "供应商付款单不存在";
    pub(crate) const SYNC_TASK_PAYMENT_TASK_NOT_FOUND: &str = "申请付款任务不存在";
    pub(crate) fn target_requires_eligible_state() -> Error {
        Error::Forbidden("只有当前任务责任人可以揭示收款账号".into())
    }

    pub(crate) fn task_forbidden() -> Error {
        Error::Forbidden("原余额执行任务不属于当前出纳".into())
    }

    pub(crate) fn task_invoicing_conflict() -> Error {
        Error::ConflictError("此任务没有已批准的开票申请".into())
    }

    pub(crate) const TASK_NOT_FOUND: &str = "原任务不存在";
    pub(crate) const TASK_PAYMENT_CONFLICT: &str = "此任务没有当前有效的已批准付款申请";
    pub(crate) const TASK_REVISION_INVALID: &str = "任务版本无效";
    pub(crate) const TASK_SOURCE_NOT_FOUND: &str = "财务任务来源不存在";
    pub(crate) fn tax_amount_status_mismatch() -> Error {
        Error::Internal("红票净税额状态不一致".into())
    }

    pub(crate) fn unique_insert_id_invalid() -> Error {
        Error::ValidationError("回款凭证不能重复".into())
    }

    pub(crate) const UPDATE_INVOICE_REQUEST_RECEIVABLE_NOT_FOUND: &str = "销售应收不存在";
    pub(crate) const VALIDATE_SUPPLIER_PARTIES_SUPPLIER_BLOCKED: &str = "禁止跨供应商收票";
    pub(crate) const WORK_ITEM_INVALID: &str = "当前待办与所办财务事项不符，请重新选择待办";
    pub(crate) const WORK_ITEM_MISMATCH: &str = "当前待办类型与所办财务事项不匹配，请从对应待办发起操作";
    pub(crate) const WORK_ITEM_NOT_FOUND: &str = "当前财务待办关联的业务单据不存在或信息不匹配，请刷新后核对";
    pub(crate) const WORK_ITEM_PAYMENT_DISALLOWED: &str = "不能从当前待办查看此付款申请的完整收款账号";
    pub(crate) const WORK_ITEM_SOURCE_UNAVAILABLE: &str =
        "无法核对财务待办关联的业务来源，请联系管理员检查待办设置";
    pub(crate) const WORK_ITEM_UNAVAILABLE: &str = "无法核对财务待办关联的单据，请联系管理员检查待办设置";
    pub(crate) const WORK_ITEM_UNSUPPORTED: &str = "当前待办不支持此项财务操作，请从对应待办办理";
    pub(crate) fn write_off_disallowed() -> Error {
        Error::BusinessLogicError("已冲正回款不能再核销".into())
    }

    pub(crate) fn write_off_invalid() -> Error {
        Error::ValidationError("禁止跨往来主体核销".into())
    }

    pub(crate) fn write_off_receivable_not_found() -> Error {
        Error::ValidationError("核销应收分录不存在".into())
    }

    pub(crate) fn write_off_selection_restricted() -> Error {
        Error::ValidationError("核销只能选择正向应收分录".into())
    }

    pub(crate) const WRITE_OFF_SOURCE_NOT_FOUND: &str = "核销来源分录不存在";

    pub(crate) const RECEIPT_APPROVAL_DEFINITION_MISSING: &str = "客户回款单绑定的审批定义不存在";
}

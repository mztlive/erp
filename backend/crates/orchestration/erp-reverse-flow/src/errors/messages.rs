//! 按业务能力管理的错误文案。

pub(crate) mod reverse_flow {
    use crate::Error;

    pub(crate) fn acceptance_disallowed() -> Error {
        Error::BusinessLogicError("售后单已确认红字或留仓处置，不能再登记入仓验收".into())
    }

    pub(crate) fn acceptance_line_disallowed() -> Error {
        Error::ValidationError("仓储验收明细不能重复提交同一行".into())
    }

    pub(crate) fn acceptance_work_item_incomplete() -> Error {
        Error::BusinessLogicError("当前售后单仍有未完成的仓储验收待办，不能执行采购退回".into())
    }

    pub(crate) fn action_expected_invalid() -> Error {
        Error::ValidationError("单据与驳回动作不匹配".into())
    }

    pub(crate) fn approval_amount_missing() -> Error {
        Error::BusinessLogicError("售后单缺少已审批红字金额".into())
    }

    pub(crate) fn approval_binding_customer_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的客户退款单不得提交".into())
    }

    pub(crate) fn approval_binding_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的付款冲正单不得提交".into())
    }

    pub(crate) fn approval_binding_handle_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的销售售后处理单不得提交".into())
    }

    pub(crate) fn approval_binding_purchase_return_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的采购退货单不得提交".into())
    }

    pub(crate) fn approval_binding_submission_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的回款冲正单不得提交".into())
    }

    pub(crate) fn approval_binding_supplier_disallowed() -> Error {
        Error::ConflictError("无有效审批绑定的供应商退款单不得提交".into())
    }

    pub(crate) fn approval_handle_blocked() -> Error {
        Error::BusinessLogicError("审批中的销售售后处理单请先撤回审批后再作废".into())
    }

    pub(crate) fn approval_submission_record_conflict() -> Error {
        Error::ConflictError("原审批提交记录与当前退款或冲正单不符，请核对办理记录".into())
    }

    pub(crate) fn approval_supplier_conflict() -> Error {
        Error::ConflictError("请关联已审批并过账且有供应商确认凭据的采购退货单".into())
    }

    pub(crate) fn approval_unsupported() -> Error {
        Error::ValidationError("该回款冲正单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn assign_no_physical_purchase_return_arrange_task_purchase_order_not_found() -> Error {
        Error::NotFound("原采购单不存在".into())
    }

    pub(crate) fn assign_purchase_order_not_found() -> Error {
        Error::NotFound("找不到原采购单".into())
    }

    pub(crate) const AUTHORIZED_CUSTOMER_REFUND_CUSTOMER_NOT_FOUND: &str = "客户不存在";
    pub(crate) const BATCH_RETURN_UNSUPPORTED: &str = "电子交付批次仅支持拒收、短少或退货处理类型";
    pub(crate) fn binding_publish_required() -> Error {
        Error::Internal("回款冲正单必须绑定已发布定义".into())
    }

    pub(crate) const CLOSE_REASON_REQUIRED: &str = "关闭原因不能为空";
    pub(crate) const CLOSE_REASON_TOO_LONG: &str = "关闭原因过长";
    pub(crate) fn command_receipt_actor_id_actor_forbidden() -> Error {
        Error::Forbidden("当前账号不能复用其他账号的操作号".into())
    }

    pub(crate) const CONFIRM_CASE_PURCHASE_SOURCE_RETURN_LINE_FAILED: &str = "至少提供一条异常或退货明细";
    pub(crate) fn confirm_sales_order_not_found() -> Error {
        Error::NotFound("原销售单不存在".into())
    }

    pub(crate) fn create_missing() -> Error {
        Error::Internal("缺少拆单创建审计序号".into())
    }

    pub(crate) const CREATE_SUBMISSION_FAILED: &str = "逆向创建提交审计资源类型不受支持";
    pub(crate) fn customer_acceptance_incomplete() -> Error {
        Error::BusinessLogicError("补发或重做尚未完成客户重新验收".into())
    }

    pub(crate) const CUSTOMER_ACCEPTANCE_INVALID: &str = "关联的客户验收单不属于当前销售单";
    pub(crate) const CUSTOMER_ACCEPTANCE_NOT_FOUND: &str = "关联的客户验收单不存在";
    pub(crate) fn customer_acceptance_permission_invalid_missing() -> Error {
        Error::BusinessLogicError(
            "销售责任人账号无效或缺少客户验收完整操作权限，请先调整角色或责任配置".into(),
        )
    }

    pub(crate) const CUSTOMER_ACCEPTANCE_REQUIRED: &str = "关联的客户验收单必须处于已过账状态";
    pub(crate) fn customer_line_missing() -> Error {
        Error::ValidationError("客户直退缺少明细".into())
    }

    pub(crate) fn customer_not_found() -> Error {
        Error::NotFound("原客户回款不存在".into())
    }

    pub(crate) const CUSTOMER_REFUND_COMMIT_SOURCE_CUSTOMER_REFUND_DISALLOWED: &str =
        "原回款未关联经营客户，不能退款";
    pub(crate) fn customer_refund_disallowed() -> Error {
        Error::BusinessLogicError("原回款未关联经营客户，不能退款".into())
    }

    pub(crate) fn customer_refund_exceeded() -> Error {
        Error::ConflictError("累计客户退款（含审批中）金额超过原回款剩余可退余额".into())
    }

    pub(crate) fn customer_refund_missing() -> Error {
        Error::ValidationError("客户退款单缺少往来主体，请补充后再提交".into())
    }

    pub(crate) fn customer_refund_not_found() -> Error {
        Error::NotFound("客户退款单不存在".into())
    }

    pub(crate) fn customer_refund_required() -> Error {
        Error::Internal("客户退款单必须绑定已发布定义".into())
    }

    pub(crate) fn customer_refund_unsupported() -> Error {
        Error::ValidationError("该客户退款单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn customer_selection_invalid() -> Error {
        Error::ValidationError("客户直退须选择原发货批次".into())
    }

    pub(crate) fn customer_selection_shipment_invalid() -> Error {
        Error::ValidationError("客户直退须选择原发货明细".into())
    }

    pub(crate) fn customer_supplier_batch_invalid() -> Error {
        Error::ValidationError("客户直退须关联本单的供应商直发批次".into())
    }

    pub(crate) const CUSTOMER_SUPPLIER_BLOCKED: &str = "客户直退供应商请从关联售后单的采购直退任务发起";
    pub(crate) fn customer_supplier_invalid() -> Error {
        Error::ValidationError("客户直退须关联供应商直发批次".into())
    }

    pub(crate) const CUSTOMER_SUPPLIER_PROCUREMENT_BLOCKED: &str =
        "客户直退供应商请通过售后单的采购直退任务确认收货并提交审批";
    pub(crate) fn customer_task_not_found() -> Error {
        Error::NotFound("客户直退任务不存在".into())
    }

    pub(crate) fn draft_unsupported() -> Error {
        Error::ValidationError("该单据不支持财务草稿编辑".into())
    }

    pub(crate) fn ensure_completable_handle_approval_disallowed() -> Error {
        Error::BusinessLogicError("销售售后处理单尚未审批通过，不能结案".into())
    }

    pub(crate) fn ensure_reship_preconditions_handle_approval_disallowed() -> Error {
        Error::BusinessLogicError("销售售后处理单尚未审批通过，不能执行补发或重做".into())
    }

    pub(crate) fn ensure_reship_preconditions_requires_eligible_state() -> Error {
        Error::ValidationError("只有处置方式为「补发/重做」的处理单可以执行补发".into())
    }

    pub(crate) fn fulfillment_line_quantity_mismatch() -> Error {
        Error::Internal("拆单组与履约明细数量不一致".into())
    }

    pub(crate) fn fulfillment_record_invalid() -> Error {
        Error::ValidationError("所选履约记录不属于当前验收明细，请核对后重新选择".into())
    }

    pub(crate) fn guard_sales_order_source_sales_order_not_found() -> Error {
        Error::NotFound("来源销售单不存在".into())
    }

    pub(crate) const HANDLE_APPROVAL_ALREADY_VOIDED: &str =
        "关联的销售售后处理单尚未审批通过或已作废，不能关联采购退货单";
    pub(crate) fn handle_approval_disallowed() -> Error {
        Error::BusinessLogicError("销售售后处理单尚未审批通过，不能执行仓储退货验收".into())
    }

    pub(crate) fn handle_approval_unsupported() -> Error {
        Error::ValidationError("该销售售后处理单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) const HANDLE_BINDING_REQUIRED: &str = "销售售后处理单必须绑定已发布审批定义";
    pub(crate) fn handle_changed() -> Error {
        Error::ConflictError("原售后处理单已变更，请刷新后核对".into())
    }

    pub(crate) const HANDLE_CUSTOMER_BLOCKED: &str = "关联售后处理单未进入客户直退采购流转";
    pub(crate) fn handle_forbidden() -> Error {
        Error::Forbidden("当前账号无权处理该销售售后单".into())
    }

    pub(crate) const HANDLE_LINE_MISSING: &str = "关联售后处理单缺少直退明细";
    pub(crate) const HANDLE_LINE_MISSING_DISALLOWED: &str = "销售售后处理单缺少明细，不能终审生效";
    pub(crate) const HANDLE_NOT_FOUND: &str = "关联的销售售后处理单不存在";
    pub(crate) const HANDLE_ORDER_NO_MISMATCH: &str = "所选销售售后处理单与单号不一致，请核对后重试";
    pub(crate) const HANDLE_PURCHASE_ORDER_INVALID: &str = "关联的销售售后处理单不属于本采购单对应的销售单";
    pub(crate) fn handle_purchase_order_mismatch() -> Error {
        Error::ConflictError("售后处理单与原采购单不匹配".into())
    }

    pub(crate) fn handle_settlement_missing() -> Error {
        Error::ValidationError("销售售后处理单缺少结算主体，请补充后再提交".into())
    }

    pub(crate) fn handle_supplier_blocked() -> Error {
        Error::BusinessLogicError("历史直退处理单须先核对供应商收货及关联采购退货结案记录".into())
    }

    pub(crate) fn handler_handle_disallowed() -> Error {
        Error::BusinessLogicError("当前售后单存在其他经办人名下的待处理任务，不能直接退回".into())
    }

    pub(crate) fn keep_in_warehouse_void_purchase_return_disallowed() -> Error {
        Error::BusinessLogicError("已关联非作废采购退货单，不能确认留仓自售".into())
    }

    pub(crate) fn line_acceptance_disallowed() -> Error {
        Error::BusinessLogicError("当前售后单已有明细发生入库验收或补发执行，不能执行采购退回".into())
    }

    pub(crate) const LINE_AMOUNT_DISALLOWED: &str = "明细拟红字冲减金额不能为负数";
    pub(crate) fn line_approval_out_of_range() -> Error {
        Error::ValidationError("售后明细行数过多，超出审批支持上限，请拆分后提交".into())
    }

    pub(crate) fn line_failed() -> Error {
        Error::BusinessLogicError("仍有异常明细尚未完成补发/重做，不能结案".into())
    }

    pub(crate) fn line_failed_not_found() -> Error {
        Error::NotFound("异常明细行不存在".into())
    }

    pub(crate) const LINE_PROCUREMENT_REQUIRED: &str = "明细的原采购来源必须与本售后单已确认的来源一致";
    pub(crate) fn line_quantity_invalid() -> Error {
        Error::ValidationError("分批继续等待后续包裹时，本次至少须有一条明细实退数量大于 0；若不再等待后续包裹，请取消勾选以完结少收验收".into())
    }

    pub(crate) fn line_return_disallowed() -> Error {
        Error::BusinessLogicError("已有明细完成仓储退货验收，不能作废本处理单".into())
    }

    pub(crate) fn line_void_disallowed() -> Error {
        Error::BusinessLogicError("已有明细发生补发/重做，不能作废本处理单".into())
    }

    pub(crate) fn load_customer_responsible_org_id_customer_not_found() -> Error {
        Error::NotFound("客户不存在".into())
    }

    pub(crate) fn load_payment_reversal_context_payment_not_found() -> Error {
        Error::NotFound("原付款不存在".into())
    }

    pub(crate) fn load_receipt_reversal_context_not_found() -> Error {
        Error::NotFound("原回款不存在".into())
    }

    pub(crate) fn match_source_source_shipment_not_found() -> Error {
        Error::ValidationError("来源发货单不存在".into())
    }

    pub(crate) fn organization_id_trim_invalid() -> Error {
        Error::ValidationError("回款冲正单缺少往来主体，请补充后再提交".into())
    }

    pub(crate) const PAYABLE_AMOUNT_DISALLOWED: &str = "行拟红字应付冲减金额不能为负数";
    pub(crate) fn payment_approval_unsupported() -> Error {
        Error::ValidationError("该付款冲正单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) fn payment_binding_required() -> Error {
        Error::Internal("付款冲正单必须绑定已发布定义".into())
    }

    pub(crate) fn payment_missing() -> Error {
        Error::ValidationError("付款冲正单缺少往来主体，请补充后再提交".into())
    }

    pub(crate) fn payment_missing_disallowed() -> Error {
        Error::ConflictError("原付款缺少我方付款主体，不能转留抵".into())
    }

    pub(crate) fn payment_not_found() -> Error {
        Error::NotFound("付款冲正单不存在".into())
    }

    pub(crate) fn payment_procurement_mismatch() -> Error {
        Error::ConflictError("原付款与采购的付款主体不一致".into())
    }

    pub(crate) fn payment_purchase_order_conflict() -> Error {
        Error::ConflictError("本笔原付款在该采购单上的剩余可退金额不足（含审批中占用）".into())
    }

    pub(crate) fn payment_reversal_commit_source_supplier_payment_not_found() -> Error {
        Error::NotFound("原供应商付款不存在".into())
    }

    pub(crate) fn persist_customer_refund_draft_not_found() -> Error {
        Error::NotFound("原财务单据不存在".into())
    }

    pub(crate) fn persist_purchase_return_order_purchase_return_not_found() -> Error {
        Error::NotFound("采购退货单不存在".into())
    }

    pub(crate) fn persist_receipt_reversal_not_found() -> Error {
        Error::NotFound("回款冲正单不存在".into())
    }

    pub(crate) fn persist_sales_return_case_sales_return_handle_not_found() -> Error {
        Error::NotFound("销售退货处理单不存在".into())
    }

    pub(crate) const POST_CONFIRMED_DIRECT_SALES_CREDIT_APPROVAL_AMOUNT_MISSING: &str =
        "售后单缺少已审批红字金额";
    pub(crate) fn post_purchase_debit_purchase_return_payment_blocked() -> Error {
        Error::BusinessLogicError(
            "采购退货会形成超付款，请提供供应商确认依据（可在审批前或本次退货出库时补充）".into(),
        )
    }

    pub(crate) fn prepare_batch_drafts_invalid() -> Error {
        Error::ValidationError("至少提供一个售后拆单组".into())
    }

    pub(crate) fn procurement_blocked() -> Error {
        Error::BusinessLogicError(
            "历史直退单的原采购减量或款票结清依据不足，请核对原采购版本及财务记录".into(),
        )
    }

    pub(crate) const PROCUREMENT_CUSTOMER_BLOCKED: &str = "采购直退须关联客户直退供应商的退货退款售后单";
    pub(crate) fn procurement_disallowed() -> Error {
        Error::BusinessLogicError("当前售后单已发生红字过账或采购/留仓处置，不能执行采购退回".into())
    }

    pub(crate) fn procurement_handle_duplicate() -> Error {
        Error::ConflictError("本采购已存在关联此售后处理单的退货单或审批流程，请从退货单继续办理".into())
    }

    pub(crate) fn procurement_payable_not_found() -> Error {
        Error::NotFound("采购应付不存在".into())
    }

    pub(crate) const PROCUREMENT_REASON_DISALLOWED: &str = "采购退回原因不能超过512个字符";
    pub(crate) const PROCUREMENT_REASON_REQUIRED: &str = "采购退回原因不能为空";
    pub(crate) const PROCUREMENT_SALES_ORDER_MISMATCH: &str = "采购直退与关联售后单的原销售单不一致";
    pub(crate) fn procurement_shipment_exceeded() -> Error {
        Error::ConflictError("申请退回量超过原采购已发货且尚未退回的数量".into())
    }

    pub(crate) fn procurement_source_mismatch() -> Error {
        Error::ValidationError("拆单组的原采购来源与所选履约明细不一致，请刷新后重新选择".into())
    }

    pub(crate) fn procurement_work_item_blocked() -> Error {
        Error::BusinessLogicError("当前售后单没有可由采购退回的待办任务，请刷新后核对".into())
    }

    pub(crate) fn procurement_work_item_forbidden() -> Error {
        Error::Forbidden("当前账号不是该售后单采购退回待办的责任人，请联系对应经办人处理".into())
    }

    pub(crate) const PRODUCT_SELECTION_RESTRICTED: &str =
        "电子交付没有实物商品，退回路线只能选择「不发生实物退回」";
    pub(crate) fn purchase_line_invalid() -> Error {
        Error::ValidationError("一张直退售后单最多关联 100 条采购明细，请分单登记".into())
    }

    pub(crate) const PURCHASE_LINE_PURCHASE_RETURN_DISALLOWED: &str =
        "同一采购明细不能在单张采购退货单中重复出现";
    pub(crate) const PURCHASE_LINE_REVISION_NOT_FOUND: &str = "原采购明细版本不存在";
    pub(crate) fn purchase_line_unavailable() -> Error {
        Error::ConflictError("无法定位对应的当前采购明细，请核对原采购单".into())
    }

    pub(crate) fn purchase_order_customer_invalid() -> Error {
        Error::ValidationError("请按原采购单分别登记客户直退".into())
    }

    pub(crate) fn purchase_order_inventory_restricted() -> Error {
        Error::ValidationError("同一原采购单或自有库存只能包含在一个拆单组中".into())
    }

    pub(crate) const PURCHASE_ORDER_NOT_FOUND: &str = "原采购单不存在";
    pub(crate) fn purchase_order_owner_missing() -> Error {
        Error::BusinessLogicError("原采购单缺少负责人，请先分配采购负责人".into())
    }

    pub(crate) fn purchase_order_procurement_incomplete() -> Error {
        Error::BusinessLogicError("关联采购单尚有未完成的历史采购依据更新，请核对相关减量和款票记录".into())
    }

    pub(crate) const PURCHASE_ORDER_PROCUREMENT_UPDATE_INCOMPLETE: &str =
        "关联采购单尚有未完成的历史采购依据更新，请核对相关减量和款票记录";
    pub(crate) const PURCHASE_ORDER_PURCHASE_RETURN_AMOUNT_NOT_EFFECTIVE_DISALLOWED: &str =
        "原采购单尚未生效，不能计算采购退货参考金额";
    pub(crate) const PURCHASE_ORDER_PURCHASE_RETURN_NOT_EFFECTIVE: &str =
        "原采购单尚未生效，不能操作采购退货单";
    pub(crate) fn purchase_order_purchase_return_required() -> Error {
        Error::ValidationError("留抵必须关联采购单或采购退货单".into())
    }

    pub(crate) const PURCHASE_ORDER_RETURN_INCOMPLETE: &str =
        "关联采购单尚有未完成的退货退款或红票待办，不能手动结案";
    pub(crate) fn purchase_order_return_not_effective() -> Error {
        Error::BusinessLogicError("原采购单尚未生效，无法办理无实物退货".into())
    }

    pub(crate) const PURCHASE_ORDER_WAREHOUSE_MISSING: &str =
        "该采购单尚无仓库合格入库记录（例如供应商直发单），不能创建公司仓退供应商单";
    pub(crate) const PURCHASE_RETURN_APPROVAL_BLOCKED: &str =
        "直退或无实物采购退货须在审批前登记供应商确认依据";
    pub(crate) fn purchase_return_approval_mismatch() -> Error {
        Error::ConflictError("采购退货确认依据与审批时不一致，请重新提交".into())
    }

    pub(crate) const PURCHASE_RETURN_APPROVAL_MISSING: &str = "采购退货单缺少已审批红字金额";
    pub(crate) fn purchase_return_approval_unsupported() -> Error {
        Error::ValidationError("该采购退货单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) const PURCHASE_RETURN_BINDING_REQUIRED: &str = "采购退货单必须绑定已发布审批定义";
    pub(crate) const PURCHASE_RETURN_BLOCKED: &str = "采购退货单按红字过账及款票进度自动结案";
    pub(crate) fn purchase_return_incomplete() -> Error {
        Error::BusinessLogicError("关联的采购退货单尚未完成结案，不能结案".into())
    }

    pub(crate) const PURCHASE_RETURN_LINE_INVALID: &str = "采购退货明细不属于原采购单当前生效版本";
    pub(crate) const PURCHASE_RETURN_LINE_MISSING: &str = "公司仓采购退货明细缺少出库仓库";
    pub(crate) const PURCHASE_RETURN_LINE_MISSING_DISALLOWED: &str = "采购退货单缺少明细，不能终审生效";
    pub(crate) const PURCHASE_RETURN_LINE_MISSING_UNAVAILABLE: &str = "采购退货单缺少明细行，无法执行出库";
    pub(crate) fn purchase_return_line_out_of_range() -> Error {
        Error::ValidationError("采购退货明细行数过多，超出审批支持上限，请拆分后提交".into())
    }

    pub(crate) const PURCHASE_RETURN_NOT_FOUND: &str = "采购退货单不存在";
    pub(crate) const PURCHASE_RETURN_PAYMENT_BLOCKED: &str =
        "采购退货会形成超付款，请填写供应商确认依据后提交审批";
    pub(crate) fn purchase_return_procurement_incomplete() -> Error {
        Error::BusinessLogicError("关联的公司仓采购退货单尚未完成出库与采购结算结案，不能结案".into())
    }

    pub(crate) fn purchase_return_quantity_out_of_range() -> Error {
        Error::BusinessLogicError("采购退货可退数量超出范围".into())
    }

    pub(crate) fn purchase_return_quantity_scope_out_of_range() -> Error {
        Error::BusinessLogicError("采购退货累计数量超出范围".into())
    }

    pub(crate) fn purchase_return_quantity_unavailable() -> Error {
        Error::BusinessLogicError("采购退货数量无法唯一归属当前采购拆分明细".into())
    }

    pub(crate) const PURCHASE_RETURN_RETURN_BLOCKED: &str = "公司仓采购退货须关联退公司仓的退货退款售后单";
    pub(crate) const PURCHASE_RETURN_RETURN_DISALLOWED: &str = "关联售后单的采购退货不能更换退货方式";
    pub(crate) const PURCHASE_RETURN_RETURN_REFUND_BLOCKED: &str =
        "无实物采购退货须关联无实物退回的退货退款售后单";
    pub(crate) fn purchase_return_revision_changed() -> Error {
        Error::ConflictError("采购退货单版本已变化，请刷新后重试".into())
    }

    pub(crate) fn purchase_return_settlement_missing() -> Error {
        Error::ValidationError("采购退货单缺少结算主体，请补充后再提交".into())
    }

    pub(crate) fn purchase_return_source_mismatch() -> Error {
        Error::ConflictError("采购退货单与来源采购不一致".into())
    }

    pub(crate) fn purchase_return_void_disallowed() -> Error {
        Error::BusinessLogicError("已关联有效采购退货单，不能作废本处理单".into())
    }

    pub(crate) fn quantity_limit_limit_exceeded() -> Error {
        Error::ValidationError("拆单审计事件数量超出上限".into())
    }

    pub(crate) fn reconcile_return_finance_purchase_order_not_found() -> Error {
        Error::NotFound("采购单不存在".into())
    }

    pub(crate) fn refund_approval_exceeded() -> Error {
        Error::ConflictError(
            "累计退款（含审批中与已冲正）金额超过原付款金额，请核对原付款剩余可退余额".into(),
        )
    }

    pub(crate) fn refund_customer_required() -> Error {
        Error::BusinessLogicError("退款客户必须与原回款客户一致".into())
    }

    pub(crate) fn refund_record_blocked() -> Error {
        Error::BusinessLogicError("历史售后单现有销售减量、减额及已过账关联退款记录不足以覆盖退货金额".into())
    }

    pub(crate) fn refund_supplier_mismatch() -> Error {
        Error::BusinessLogicError("退款供应商与来源采购应付不一致".into())
    }

    pub(crate) fn refund_transaction_missing() -> Error {
        Error::Internal("退款冲正驳回缺少运行时事务".into())
    }

    pub(crate) fn refund_unsupported() -> Error {
        Error::ValidationError("单据不支持退款冲正驳回".into())
    }

    pub(crate) fn replay_persisted_payment_reversal_not_found() -> Error {
        Error::NotFound("冲正单不存在".into())
    }

    pub(crate) fn require_commit_source_refund_unsupported() -> Error {
        Error::ValidationError("当前单据不支持此项退款或冲正操作，请核对单据类型".into())
    }

    pub(crate) fn reship_sales_return_case_source_record_not_found() -> Error {
        Error::NotFound("来源电子交付记录不存在".into())
    }

    pub(crate) fn result_missing() -> Error {
        Error::Internal("批量建单缺少结果引用".into())
    }

    pub(crate) const RETURN_ACCEPTANCE_BLOCKED: &str = "请先完成售后退货验收及红字金额确认";
    pub(crate) const RETURN_CREATE_DISALLOWED: &str = "售后退货已确认留仓自售，不能再创建关联采购退货单";
    pub(crate) fn return_handle_blocked() -> Error {
        Error::BusinessLogicError("退货处理单按红字过账、款票与退货处置进度自动结案".into())
    }

    pub(crate) fn return_handle_failed() -> Error {
        Error::NotFound("销售异常/退货处理单不存在".into())
    }

    pub(crate) fn return_handle_invalid() -> Error {
        Error::ValidationError("只有退货路线为「退公司仓」的处理单需要执行仓储验收".into())
    }

    pub(crate) fn return_line_blocked() -> Error {
        Error::BusinessLogicError("请先完成全部退货明细的仓储验收".into())
    }

    pub(crate) const RETURN_LINE_FAILED: &str = "异常或退货明细不属于当前销售单生效版本";
    pub(crate) fn return_line_incomplete() -> Error {
        Error::BusinessLogicError("仍有退货明细尚未完成仓储退货验收，不能结案".into())
    }

    pub(crate) fn return_line_not_found() -> Error {
        Error::NotFound("退货明细行不存在".into())
    }

    pub(crate) fn return_purchase_order_blocked() -> Error {
        Error::BusinessLogicError("当前售后退货无关联采购单或实收数量为零，无需办理留仓处置".into())
    }

    pub(crate) fn return_purchase_order_product_blocked() -> Error {
        Error::BusinessLogicError("无实物退货须关联原采购单当前有效的商品明细".into())
    }

    pub(crate) fn return_refund_must_be_positive() -> Error {
        Error::BusinessLogicError(
            "退货退款金额必须大于零且不超过应收超收额及原回款可退余额（含审批中占用）".into(),
        )
    }

    pub(crate) fn return_submission_conflict() -> Error {
        Error::ConflictError("退货登记提交标识已使用，请刷新后核对结果".into())
    }

    pub(crate) fn revision_submission_not_found() -> Error {
        Error::ConflictError("找不到与原单据版本相符的冲正提交记录，请先核对当前审批状态".into())
    }

    pub(crate) fn sales_order_effective_revision_conflict() -> Error {
        Error::ConflictError("原销售单没有生效版本".into())
    }

    pub(crate) fn sales_order_effective_revision_missing() -> Error {
        Error::NotFound("原销售单缺少生效版本".into())
    }

    pub(crate) const SALES_ORDER_EFFECTIVE_REVISION_UNAVAILABLE: &str =
        "原销售单没有生效版本，无法登记履约异常或退货";
    pub(crate) const SALES_ORDER_NOT_FOUND: &str = "原销售单不存在";
    pub(crate) const SALES_ORDER_VOID_NOT_EFFECTIVE: &str =
        "原销售单尚未生效或已作废，无法登记履约异常或退货";
    pub(crate) fn sales_return_customer_blocked() -> Error {
        Error::BusinessLogicError("销售退货红字过账后才能办理客户退款".into())
    }

    pub(crate) fn sales_return_handle_failed() -> Error {
        Error::NotFound("关联的销售退货/异常处理单不存在".into())
    }

    pub(crate) const SALES_RETURN_HANDLE_NOT_FOUND: &str = "销售退货处理单不存在";
    pub(crate) fn sales_return_handle_void_failed_already_voided() -> Error {
        Error::BusinessLogicError("关联的销售退货/异常处理单已作废，不能关联客户退款".into())
    }

    pub(crate) fn sales_return_procurement_blocked() -> Error {
        Error::BusinessLogicError("请从销售退货/售后单发起直退，再由采购核实并提交采购退货单".into())
    }

    pub(crate) fn sales_return_receivable_not_found() -> Error {
        Error::BusinessLogicError("关联销售退货单未找到对应应收子账".into())
    }

    pub(crate) fn sales_return_refund_mismatch() -> Error {
        Error::BusinessLogicError("关联的销售退货单与退款客户不一致".into())
    }

    pub(crate) fn sales_return_return_disallowed() -> Error {
        Error::BusinessLogicError("关联的销售退货单当前不能办理退货退款".into())
    }

    pub(crate) fn sales_return_sales_order_not_found() -> Error {
        Error::NotFound("关联销售退货单对应的销售单不存在".into())
    }

    pub(crate) fn selection_return_invalid() -> Error {
        Error::ValidationError("请选择实际发生拒收、短少或退货的原交付批次".into())
    }

    pub(crate) const SELECTION_SUPPLIER_DISALLOWED: &str =
        "短少未实际发出实物，不能选择退公司仓或直退供应商，请选择「不发生实物退回」";
    pub(crate) const SERVICE_BATCH_UNSUPPORTED: &str = "线下服务批次仅支持服务不通过、短少或退货处理类型";
    pub(crate) fn service_fulfillment_disallowed() -> Error {
        Error::ValidationError("服务履约不能关联实物发货单".into())
    }

    pub(crate) const SERVICE_PRODUCT_RESTRICTED: &str =
        "线下服务没有实物商品，退回路线只能选择「不发生实物退回」";
    pub(crate) fn service_source_missing() -> Error {
        Error::ValidationError("服务重做缺少来源记录".into())
    }

    pub(crate) const SHIPMENT_BATCH_DISALLOWED: &str =
        "公司仓发货批次不能选择「直退供应商」，请选择「退公司仓」或「不发生实物退回」";
    pub(crate) fn shipment_batch_exceeded() -> Error {
        Error::ValidationError("申请退回量超过原发货批次的有效发货量".into())
    }

    pub(crate) fn shipment_batch_missing() -> Error {
        Error::ValidationError("原发货批次缺少采购来源".into())
    }

    pub(crate) const SHIPMENT_BATCH_UNSUPPORTED: &str = "实物发货批次仅支持拒收、短少或退货处理类型";
    pub(crate) fn shipment_disallowed() -> Error {
        Error::ValidationError("电子交付不能关联实物发货单".into())
    }

    pub(crate) fn shipment_line_not_found() -> Error {
        Error::ValidationError("原发货明细不存在".into())
    }

    pub(crate) fn sku_line_missing() -> Error {
        Error::ValidationError("销售明细缺少有效商品 SKU，无法执行仓发补发".into())
    }

    pub(crate) fn sku_line_product_missing_unavailable() -> Error {
        Error::ValidationError("销售明细缺少有效商品 SKU，无法执行退货入仓登记".into())
    }

    pub(crate) const SKU_PURCHASE_LINE_MISSING: &str =
        "原采购明细不是商品行（缺少 SKU），无法执行仓库退货出库";
    pub(crate) const SOURCE_FULFILLMENT_UNSUPPORTED: &str =
        "暂不支持所选来源履约类型，请重新选择交货记录后再试";
    pub(crate) const SOURCE_PAYABLE_MISSING: &str = "留抵缺少来源应付";
    pub(crate) fn source_procurement_not_found() -> Error {
        Error::NotFound("来源采购不存在".into())
    }

    pub(crate) fn source_record_missing() -> Error {
        Error::ValidationError("电子交付重做缺少来源记录".into())
    }

    pub(crate) fn source_record_not_found() -> Error {
        Error::ValidationError("所选来源电子交付记录不存在，请刷新后重新选择".into())
    }

    pub(crate) fn source_return_changed() -> Error {
        Error::ConflictError("来源或退货结果已变化，请重新核对采购方案".into())
    }

    pub(crate) const SOURCE_SALES_ORDER_NOT_FOUND: &str = "来源销售单不存在";
    pub(crate) fn source_service_fulfillment_not_found() -> Error {
        Error::NotFound("来源服务履约记录不存在".into())
    }

    pub(crate) fn source_service_not_found() -> Error {
        Error::ValidationError("所选来源服务履约记录不存在，请刷新后重新选择".into())
    }

    pub(crate) fn source_shipment_invalid() -> Error {
        Error::ValidationError("来源发货单不属于当前销售单".into())
    }

    pub(crate) fn source_shipment_mismatch() -> Error {
        Error::ValidationError("来源发货单与发货批次不匹配".into())
    }

    pub(crate) fn source_shipment_not_found() -> Error {
        Error::ValidationError("所选来源发货记录不存在，请刷新后重新选择".into())
    }

    pub(crate) fn submission_line_disallowed() -> Error {
        Error::ValidationError("一次补发提交中不能重复包含同一条异常明细".into())
    }

    pub(crate) fn submission_record_missing() -> Error {
        Error::ConflictError("原提交记录缺少当时的单据版本，请刷新后先核对审批状态".into())
    }

    pub(crate) fn submission_unavailable() -> Error {
        Error::ValidationError("无法确认提交人账号，请重新登录后再提交".into())
    }

    pub(crate) fn submit_batch_drafts_failed() -> Error {
        Error::Internal("缺少拆单送审审计序号".into())
    }

    pub(crate) const SUPPLIER_CREATE_DISALLOWED: &str =
        "关联无实物售后单已确认免向供应商追偿，不能再创建或提交采购退货单";
    pub(crate) const SUPPLIER_LINE_REQUIRED: &str = "公司仓退供应商时每条明细必须指定出库仓库";
    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商不存在".into())
    }

    pub(crate) const SUPPLIER_PAYMENT_NOT_FOUND: &str = "原供应商付款不存在";
    pub(crate) fn supplier_procurement_missing() -> Error {
        Error::ValidationError("原供应商直发单缺少采购来源，无法执行直发补发".into())
    }

    pub(crate) fn supplier_receiving_disallowed() -> Error {
        Error::BusinessLogicError("供应商已确认直退收货，不能作废本处理单".into())
    }

    pub(crate) fn supplier_refund_missing() -> Error {
        Error::ValidationError("供应商退款单缺少往来主体，请补充后再提交".into())
    }

    pub(crate) fn supplier_refund_not_found() -> Error {
        Error::NotFound("供应商退款单不存在".into())
    }

    pub(crate) fn supplier_refund_required() -> Error {
        Error::Internal("供应商退款单必须绑定已发布定义".into())
    }

    pub(crate) fn supplier_refund_unsupported() -> Error {
        Error::ValidationError("该供应商退款单不支持此审批操作，请从对应审批待办办理".into())
    }

    pub(crate) const SUPPLIER_RETURN_DISALLOWED: &str = "供应商已确认收到直退货物，不能再修改退货方式或明细";
    pub(crate) fn system_generate_invalid() -> Error {
        Error::ValidationError("多组拆单由系统生成售后单号，请清除自定义单号".into())
    }

    pub(crate) fn task_changed() -> Error {
        Error::ConflictError("直退任务已变更，请刷新后重试".into())
    }

    pub(crate) fn task_source_missing() -> Error {
        Error::Internal("直退任务缺少来源售后单".into())
    }

    pub(crate) fn validation_purchase_order_missing() -> Error {
        Error::Internal("已校验的拆单组缺少采购单".into())
    }

    pub(crate) fn void_disallowed() -> Error {
        Error::BusinessLogicError("售后单已确认红字或留仓处置，不能作废".into())
    }

    pub(crate) fn void_purchase_return_disallowed() -> Error {
        Error::BusinessLogicError("已关联非作废采购退货单，不能确认免向供应商追偿".into())
    }

    pub(crate) fn void_purchase_return_procurement_disallowed() -> Error {
        Error::BusinessLogicError("当前售后单已关联未作废且未驳回的采购退货单，不能执行采购退回".into())
    }

    pub(crate) fn warehouse_required() -> Error {
        Error::ValidationError("仓发补发必须指定出库仓库".into())
    }

    pub(crate) const RECOVERY_WAIVER_WITHOUT_PURCHASE_ORDER: &str =
        "当前售后单无关联原采购单，无需确认免供应商追偿";
    pub(crate) const PURCHASE_RETURN_REQUIRES_ORDER: &str = "当前售后单无关联原采购单，不能执行采购异常退回";
    pub(crate) const PAYMENT_REVERSAL_REQUIRES_POSTED_PAYMENT: &str = "只有已过账的供应商付款才能发起冲正";
    pub(crate) const SUPPLIER_REFUND_REQUIRES_POSTED_PAYMENT: &str = "只有已过账的供应商付款才能发起退款";
    pub(crate) const RECEIPT_REVERSAL_REQUIRES_POSTED_RECEIPT: &str = "只有已过账的客户回款才能发起冲正";

    pub(crate) fn approval_definition_missing(document: &str) -> String {
        format!("{document}绑定的审批定义不存在")
    }
}

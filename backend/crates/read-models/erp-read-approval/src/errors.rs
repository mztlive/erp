use erp_workflow::DocumentType;

use crate::Error;

pub(crate) fn approval_creator_invalid() -> Error {
    Error::Internal("强业务对象不可变创建人缺失或非法".into())
}

pub(crate) fn approval_document_id_invalid() -> Error {
    Error::ValidationError("未选中有效单据，请从单据列表重新打开".into())
}

pub(crate) fn approval_instance_model_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理必须绑定完整实例模型".into())
}

pub(crate) fn approval_responsible_org_invalid() -> Error {
    Error::Internal("强业务对象责任组织缺失或非法".into())
}

pub(crate) fn approval_source_document_unavailable() -> erp_identity::Error {
    erp_identity::Error::ValidationError("暂时无法查看关联的审批单据，请联系管理员核对审批管理设置".into())
}

pub(crate) fn approval_source_identity_invalid() -> Error {
    Error::Internal("强业务授权来源主键缺失或非法".into())
}

pub(crate) fn approval_source_model_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批来源必须是完整对象模型".into())
}

pub(crate) fn approval_source_reference_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理来源引用未登记".into())
}

pub(crate) fn approval_source_relation_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理来源关系未登记".into())
}

pub(crate) fn approval_source_resource_invalid() -> Error {
    Error::Internal("强业务授权来源资源缺失或非法".into())
}

pub(crate) fn approval_upgrade_subject_changed() -> Error {
    Error::ConflictError("单据已发生变更，请刷新后核对再调整审批流程".into())
}

pub(crate) fn approval_upgrade_subject_type_invalid() -> Error {
    Error::Internal("NO_APPROVAL 类型通过了审批绑定升级政策门禁".into())
}

pub(crate) fn business_facts_query_id_mismatch() -> Error {
    Error::Internal("强业务对象主键与查询主键不一致".into())
}

pub(crate) fn business_facts_version_invalid() -> Error {
    Error::Internal("强业务对象版本非法".into())
}

pub(crate) fn customer_refund_authorization_source_ambiguous() -> Error {
    Error::ValidationError("客户退款必须具有唯一真实授权来源".into())
}

pub(crate) fn customer_refund_customer_missing() -> Error {
    Error::NotFound("客户退款单所属客户不存在".into())
}

pub(crate) fn customer_refund_receivable_entry_missing() -> Error {
    Error::NotFound("客户退款来源应收分录不存在".into())
}

pub(crate) fn document_not_found(document: &str) -> Error {
    Error::NotFound(format!("{}不存在", document))
}

pub(crate) fn draft_approval_upgrade_blocked(document: DocumentType) -> Error {
    Error::ConflictError(format!(
        "{}不是尚未提交过的草稿，不能更换审批流程，请查看原审批记录",
        document.label()
    ))
}

pub(crate) fn fresh_subject_id_mismatch() -> Error {
    Error::Internal("Fresh 强业务对象主键不一致".into())
}

pub(crate) fn payment_reversal_original_payment_missing() -> Error {
    Error::NotFound("付款冲正单原付款不存在".into())
}

pub(crate) fn payment_reversal_supplier_missing() -> Error {
    Error::NotFound("付款冲正单原付款供应商不存在".into())
}

pub(crate) fn purchase_change_source_purchase_missing() -> Error {
    Error::NotFound("采购变更单来源采购单不存在".into())
}

pub(crate) fn purchase_change_source_sales_missing() -> Error {
    Error::NotFound("采购变更单来源销售单不存在".into())
}

pub(crate) fn purchase_order_source_sales_missing() -> Error {
    Error::NotFound("采购单来源销售单不存在".into())
}

pub(crate) fn purchase_return_source_purchase_missing() -> Error {
    Error::NotFound("采购退货单来源采购单不存在".into())
}

pub(crate) fn purchase_return_source_sales_missing() -> Error {
    Error::NotFound("采购退货单来源销售单不存在".into())
}

pub(crate) fn purchase_source_requires_goods_or_service_sale(target: &str) -> Error {
    Error::ValidationError(format!("{} 的来源销售单必须是实物及服务销售单", target))
}

pub(crate) fn receipt_reversal_original_receipt_missing() -> Error {
    Error::NotFound("回款冲正单原回款不存在".into())
}

pub(crate) fn sales_business_type_unmapped() -> Error {
    Error::Internal("销售单业务性质映射不完整".into())
}

pub(crate) fn sales_change_not_found() -> Error {
    Error::NotFound("销售变更单不存在".into())
}

pub(crate) fn sales_change_source_order_not_found() -> Error {
    Error::NotFound("销售变更单来源销售单不存在".into())
}

pub(crate) fn sales_document_type_mismatch(requested: &str, actual: &str) -> Error {
    Error::ValidationError(format!(
        "当前打开的是{}入口，这张单据属于{}，请从对应的销售单列表重新打开",
        requested, actual
    ))
}

pub(crate) fn sales_return_not_found() -> Error {
    Error::NotFound("销售退货处理单不存在".into())
}

pub(crate) fn sales_return_source_order_not_found() -> Error {
    Error::NotFound("销售退货处理单来源销售单不存在".into())
}

pub(crate) fn stock_adjustment_not_found() -> Error {
    Error::NotFound("库存调整单不存在".into())
}

pub(crate) fn submitted_invoice_approval_upgrade_blocked(document: DocumentType) -> Error {
    Error::ConflictError(format!(
        "{}提交时已确定审批流程，提交后不能更换，请查看原审批记录",
        document.label()
    ))
}

pub(crate) fn supplier_refund_authorization_source_ambiguous() -> Error {
    Error::ValidationError("供应商退款必须具有唯一真实授权来源".into())
}

pub(crate) fn supplier_refund_payable_entry_missing() -> Error {
    Error::NotFound("供应商退款来源应付分录不存在".into())
}

pub(crate) fn supplier_refund_supplier_missing() -> Error {
    Error::NotFound("供应商退款单所属供应商不存在".into())
}

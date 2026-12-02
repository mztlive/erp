use super::Error;

impl Error {
    pub(crate) fn account_query_limit(receivable: bool) -> Self {
        Self::ValidationError(format!(
            "{}查询超过上限，请收窄组织或负责人条件",
            if receivable { "应收" } else { "应付" }
        ))
    }

    pub(crate) fn actual_payment_source_mismatch() -> Self {
        Self::ConflictError("实际付款记录与付款申请批准来源不一致".into())
    }

    pub(crate) fn allocation_action_invalid() -> Self {
        Self::Internal("核销分配动作非法".into())
    }

    pub(crate) fn allocation_page_projection_missing() -> Self {
        Self::Internal("进项分配分页投影缺失".into())
    }

    pub(crate) fn bank_receipt_not_found() -> Self {
        Self::NotFound("银行回单不存在".into())
    }

    pub(crate) fn cost_allocation_created_at_missing() -> Self {
        Self::Internal("成本分配缺少持久化创建时间".into())
    }

    pub(crate) fn cost_allocation_query_limit() -> Self {
        Self::ValidationError("成本分配超过查询上限，请收窄业务条件".into())
    }

    pub(crate) fn cost_not_visible() -> Self {
        Self::NotFound("成本不存在或无权查看".into())
    }

    pub(crate) fn cost_query_limit() -> Self {
        Self::ValidationError("成本查询超过上限，请指定供应商或成本类型".into())
    }

    pub(crate) fn cost_sales_source_missing() -> Self {
        Self::ValidationError("成本入口没有销售来源".into())
    }

    pub(crate) fn cost_source_document_filter_unsupported() -> Self {
        Self::ValidationError("当前只能读取成本分配，不能按整笔来源单据筛选".into())
    }

    pub(crate) fn customer_receipt_query_limit() -> Self {
        Self::ValidationError("回款查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn allocation_source_not_found() -> Self {
        Self::NotFound("分配来源不存在".into())
    }

    pub(crate) fn finance_command_result_unavailable() -> Self {
        Self::ValidationError("暂时无法查看本次财务处理结果，请打开原单据核对当前状态，勿重复操作".into())
    }

    pub(crate) fn financial_file_not_downloadable() -> Self {
        Self::NotFound("财务文件不存在或无权下载".into())
    }

    pub(crate) fn fulfillment_receipt_unavailable() -> Self {
        Self::ValidationError("暂时无法查看履约回单，请从原履约单据重新打开".into())
    }

    pub(crate) fn funds_detail_changed() -> Self {
        Self::ConflictError("资金明细在读取期间发生变化，请刷新账户后重试".into())
    }

    pub(crate) fn funds_document_not_visible() -> Self {
        Self::NotFound("资金单据不存在或无权查看".into())
    }

    pub(crate) fn funds_query_limit() -> Self {
        Self::ValidationError("资金查询超过上限，请收窄业务条件".into())
    }

    pub(crate) fn funds_query_snapshot_missing() -> Self {
        Self::ValidationError("资金查询快照缺失".into())
    }

    pub(crate) fn funds_root_access_proof_missing() -> Self {
        Self::ValidationError("缺少资金根查询凭证".into())
    }

    pub(crate) fn funds_sales_source_model_mismatch() -> Self {
        Self::ValidationError("资金销售来源模型错配".into())
    }

    pub(crate) fn input_invoice_query_limit() -> Self {
        Self::ValidationError("收票查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn invoice_amount_query_expired() -> Self {
        Self::ValidationError("本次开票金额查询已失效，请刷新销售单后重新查看".into())
    }

    pub(crate) fn invoice_amount_query_unavailable() -> Self {
        Self::ValidationError("暂时无法查询可开票金额，请从销售单详情重新打开开票申请".into())
    }

    pub(crate) fn invoice_amount_scope_unavailable() -> Self {
        Self::ValidationError("暂时无法确认可查看的开票金额，请从销售单详情重新打开开票申请".into())
    }

    pub(crate) fn invoice_file_not_downloadable() -> Self {
        Self::NotFound("发票文件不存在或无权下载".into())
    }

    pub(crate) fn invoice_not_found() -> Self {
        Self::NotFound("发票不存在".into())
    }

    pub(crate) fn invoice_page_projection_missing() -> Self {
        Self::Internal("发票分页投影缺失".into())
    }

    pub(crate) fn invoice_query_limit() -> Self {
        Self::ValidationError("发票查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn invoice_request_not_found() -> Self {
        Self::NotFound("开票申请不存在".into())
    }

    pub(crate) fn invoice_request_query_limit() -> Self {
        Self::ValidationError("开票申请查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn invoice_summary_access_missing() -> Self {
        Self::Internal("发票汇总资格缺失".into())
    }

    pub(crate) fn party_current_name_revision_missing() -> Self {
        Self::NotFound("企业主体缺少当前名称版本".into())
    }

    pub(crate) fn party_name_revision_not_found() -> Self {
        Self::NotFound("企业主体名称版本不存在".into())
    }

    pub(crate) fn party_not_found() -> Self {
        Self::NotFound("企业主体不存在".into())
    }

    pub(crate) fn payable_account_not_found() -> Self {
        Self::NotFound("应付往来子账不存在".into())
    }

    pub(crate) fn payment_actual_receipt_file_missing() -> Self {
        Self::ConflictError("付款申请实际付款回单不存在".into())
    }

    pub(crate) fn payment_approval_definition_mismatch() -> Self {
        Self::ConflictError("付款申请审批定义与冻结版本不一致".into())
    }

    pub(crate) fn payment_approval_materials_mismatch() -> Self {
        Self::ConflictError("付款申请的审批资料与本次提交内容不一致，请核对提交资料".into())
    }

    pub(crate) fn payment_candidate_purchase_revision_missing() -> Self {
        Self::ConflictError("付款申请候选采购版本不存在".into())
    }

    pub(crate) fn payment_duplicate_sales_material_mismatch() -> Self {
        Self::ConflictError("付款申请同一销售版本冻结材料不一致".into())
    }

    pub(crate) fn payment_frozen_purchase_preview_mismatch() -> Self {
        Self::ConflictError("付款申请冻结采购预览与精确来源不一致".into())
    }

    pub(crate) fn payment_frozen_sales_preview_mismatch() -> Self {
        Self::ConflictError("付款申请冻结销售预览与精确来源不一致".into())
    }

    pub(crate) fn payment_full_read_identity_ambiguous() -> Self {
        Self::Internal("付款完整读取资格身份不唯一".into())
    }

    pub(crate) fn payment_material_not_downloadable() -> Self {
        Self::NotFound("付款申请材料不存在或无权下载".into())
    }

    pub(crate) fn payment_purchase_revision_mismatch() -> Self {
        Self::ConflictError("付款申请采购版本与来源单不匹配".into())
    }

    pub(crate) fn payment_purchase_subject_mismatch() -> Self {
        Self::ConflictError("付款申请采购主体与精确销售来源不一致".into())
    }

    pub(crate) fn payment_receipt_file_not_found() -> Self {
        Self::NotFound("付款回单不存在".into())
    }

    pub(crate) fn payment_request_attachment_missing() -> Self {
        Self::ConflictError("付款申请附件不存在".into())
    }

    pub(crate) fn payment_request_binding_identity_mismatch() -> Self {
        Self::ConflictError("付款申请与审批登记身份不一致".into())
    }

    pub(crate) fn payment_request_candidate_limit() -> Self {
        Self::ValidationError("付款申请候选超过上限，请选择供应商".into())
    }

    pub(crate) fn payment_request_count_overflow() -> Self {
        Self::Internal("付款申请总数超过范围".into())
    }

    pub(crate) fn payment_request_entry_total_overflow() -> Self {
        Self::ConflictError("付款申请分录汇总溢出".into())
    }

    pub(crate) fn payment_request_not_visible() -> Self {
        Self::NotFound("付款申请不存在或无权查看".into())
    }

    pub(crate) fn payment_request_payee_account_changed() -> Self {
        Self::ConflictError("付款申请收款账户已变化，请关闭余款后重新申请".into())
    }

    pub(crate) fn payment_request_payee_account_missing() -> Self {
        Self::ConflictError("付款申请收款账户不存在".into())
    }

    pub(crate) fn payment_request_payee_account_not_frozen() -> Self {
        Self::ConflictError("付款申请未冻结收款账户".into())
    }

    pub(crate) fn payment_request_payment_record_limit() -> Self {
        Self::ValidationError("付款申请实际付款记录超过读取上限".into())
    }

    pub(crate) fn payment_request_purchase_source_missing() -> Self {
        Self::ValidationError("付款申请缺少采购来源".into())
    }

    pub(crate) fn payment_request_query_limit() -> Self {
        Self::ValidationError("付款申请查询超过上限，请收窄筛选".into())
    }

    pub(crate) fn payment_request_supplier_missing() -> Self {
        Self::ConflictError("付款申请供应商不存在".into())
    }

    pub(crate) fn payment_request_task_not_found() -> Self {
        Self::NotFound("付款申请任务不存在".into())
    }

    pub(crate) fn payment_request_task_submission_mismatch() -> Self {
        Self::ConflictError("付款申请任务不属于当前提交版本".into())
    }

    pub(crate) fn payment_request_task_version_changed() -> Self {
        Self::ConflictError("付款申请任务版本已变化".into())
    }

    pub(crate) fn payment_scope_count_mismatch() -> Self {
        Self::Internal("付款范围头信息与完整计数不一致".into())
    }

    pub(crate) fn payment_source_entry_balance_invalid() -> Self {
        Self::ConflictError("付款申请来源分录余额异常".into())
    }

    pub(crate) fn payment_source_payable_missing() -> Self {
        Self::ConflictError("付款申请来源应付不存在".into())
    }

    pub(crate) fn payment_source_purchase_missing() -> Self {
        Self::ConflictError("付款申请来源采购不存在".into())
    }

    pub(crate) fn payment_source_sales_access_missing() -> Self {
        Self::Forbidden("缺少销售来源计划".into())
    }

    pub(crate) fn payment_source_sales_order_missing() -> Self {
        Self::ConflictError("付款申请来源销售单不存在".into())
    }

    pub(crate) fn payment_source_sales_revision_missing() -> Self {
        Self::ConflictError("付款申请来源销售版本不存在".into())
    }

    pub(crate) fn payment_source_scope_projection_mismatch() -> Self {
        Self::Internal("付款来源聚合与正式裁剪规则不一致".into())
    }

    pub(crate) fn payment_submission_approval_missing() -> Self {
        Self::ConflictError("付款申请缺少本次提交的审批实例".into())
    }

    pub(crate) fn payment_submission_not_visible() -> Self {
        Self::NotFound("付款申请历史提交不存在或无权查看".into())
    }

    pub(crate) fn payment_task_reader_not_responsible() -> Self {
        Self::Forbidden("仅当前审批人或付款任务责任人可读取任务材料".into())
    }

    pub(crate) fn pending_funds_limit() -> Self {
        Self::BusinessLogicError("账户待处理资金记录超过读取上限，请先分批核实原记录".into())
    }

    pub(crate) fn profit_loss_cost_allocation_limit() -> Self {
        Self::ValidationError("成本分配超过 100000 条，请缩小范围".into())
    }

    pub(crate) fn profit_loss_sales_revision_missing() -> Self {
        Self::ConflictError("销售单缺少匹配的正式版本，无法生成盈亏".into())
    }

    pub(crate) fn purchase_candidate_count_overflow() -> Self {
        Self::Internal("可申请采购单总数超过范围".into())
    }

    pub(crate) fn purchase_effective_revision_not_found() -> Self {
        Self::NotFound("采购生效版本不存在".into())
    }

    pub(crate) fn purchase_fulfillment_source_not_found() -> Self {
        Self::NotFound("采购履约来源不存在".into())
    }

    pub(crate) fn purchase_fulfillment_task_not_visible() -> Self {
        Self::NotFound("采购履约任务不存在或无权查看".into())
    }

    pub(crate) fn purchase_historical_payment_subject_mismatch() -> Self {
        Self::ConflictError("采购历史付款主体不一致".into())
    }

    pub(crate) fn purchase_historical_total_overflow() -> Self {
        Self::ConflictError("采购历史金额汇总溢出".into())
    }

    pub(crate) fn purchase_payable_unavailable() -> Self {
        Self::NotFound("采购应付信息暂不可用".into())
    }

    pub(crate) fn purchase_payment_terms_source_mismatch() -> Self {
        Self::ConflictError("采购付款条件来源不匹配".into())
    }

    pub(crate) fn purchase_payment_terms_unavailable() -> Self {
        Self::ConflictError("采购付款条件暂不可用".into())
    }

    pub(crate) fn purchase_reversal_exceeds_effective_payment() -> Self {
        Self::ConflictError("采购历史冲正超过有效付款".into())
    }

    pub(crate) fn purchase_settlement_payment_missing() -> Self {
        Self::ConflictError("采购核销关联付款不存在".into())
    }

    pub(crate) fn query_text_too_long() -> Self {
        Self::ValidationError("查询条件不能超过 200 个字符".into())
    }

    pub(crate) fn receipt_approval_submission_mismatch() -> Self {
        Self::ConflictError("回款审批实例与原单提交版本不一致".into())
    }

    pub(crate) fn receipt_source_scope_projection_mismatch() -> Self {
        Self::Internal("回款来源聚合与正式裁剪规则不一致".into())
    }

    pub(crate) fn receivable_account_not_found() -> Self {
        Self::NotFound("应收往来子账不存在".into())
    }

    pub(crate) fn receivable_invoice_not_found() -> Self {
        Self::NotFound("应收账户引用的发票不存在".into())
    }

    pub(crate) fn receivable_receipt_not_found() -> Self {
        Self::NotFound("应收账户引用的回款单不存在".into())
    }

    pub(crate) fn receivable_sales_order_not_accessible() -> Self {
        Self::NotFound("应收账户来源销售单不存在或无权访问".into())
    }

    pub(crate) fn receivable_sales_order_not_found() -> Self {
        Self::NotFound("应收账户来源销售单不存在".into())
    }

    pub(crate) fn receivable_source_effective_revision_missing() -> Self {
        Self::BusinessLogicError("来源销售单缺少当前正式版本".into())
    }

    pub(crate) fn receivable_source_revision_not_found() -> Self {
        Self::NotFound("应收来源版本不存在或不匹配".into())
    }

    pub(crate) fn sales_effective_date_missing() -> Self {
        Self::ConflictError("销售单缺少生效日期".into())
    }

    pub(crate) fn sales_fee_order_not_visible() -> Self {
        Self::NotFound("销售单不存在或无权查看附加费用".into())
    }

    pub(crate) fn sales_receivable_not_found() -> Self {
        Self::NotFound("销售应收不存在".into())
    }

    pub(crate) fn sales_revision_revenue_mismatch() -> Self {
        Self::ConflictError("销售版本表头与明细收入不一致".into())
    }

    pub(crate) fn source_sales_current_revision_not_found() -> Self {
        Self::NotFound("来源销售单当前正式版本不存在".into())
    }

    pub(crate) fn source_sales_effective_revision_mismatch() -> Self {
        Self::ConflictError("来源销售单生效版本不匹配".into())
    }

    pub(crate) fn statistic_amount_overflow() -> Self {
        Self::ValidationError("统计金额超出范围".into())
    }

    pub(crate) fn submitted_payment_frozen_definition_missing() -> Self {
        Self::ConflictError("已提交付款申请缺少冻结审批定义".into())
    }

    pub(crate) fn submitted_payment_registration_missing() -> Self {
        Self::ConflictError("已提交付款申请缺少审批登记".into())
    }

    pub(crate) fn supplier_default_payee_ambiguous() -> Self {
        Self::BusinessLogicError(
            "供应商有多个默认收款账户，无法确定收款账户，请先在供应商资料中保留一个默认账户".into(),
        )
    }

    pub(crate) fn supplier_default_payee_missing() -> Self {
        Self::BusinessLogicError("供应商尚未设置默认收款账户，请联系供应商资料维护人员补齐后再付款".into())
    }

    pub(crate) fn supplier_not_found() -> Self {
        Self::NotFound("供应商不存在".into())
    }

    pub(crate) fn supplier_payment_detail_assembly_failed() -> Self {
        Self::Internal("供应商付款详情装配失败".into())
    }

    pub(crate) fn supplier_payment_not_found() -> Self {
        Self::NotFound("供应商付款单不存在".into())
    }

    pub(crate) fn supplier_payment_query_limit() -> Self {
        Self::ValidationError("付款查询超过上限，请收窄组织或负责人条件".into())
    }

    pub(crate) fn unsupported_financial_source_type() -> Self {
        Self::ValidationError("不支持的财务来源类型".into())
    }

    pub(crate) fn whole_funds_model_unknown() -> Self {
        Self::ValidationError("未知完整资金模型".into())
    }

    pub(crate) fn whole_invoice_download_forbidden() -> Self {
        Self::Forbidden("当前仅可查看部分核销份额，不能下载整张发票文件".into())
    }

    pub(crate) fn whole_receipt_download_forbidden() -> Self {
        Self::Forbidden("当前仅可查看部分核销份额，不能下载整笔回款凭证".into())
    }

    pub(crate) fn profit_loss_period_basis_invalid() -> Self {
        Self::ValidationError("请选择销售单生效日口径".into())
    }

    pub(crate) fn profit_loss_coverage_filter_invalid() -> Self {
        Self::ValidationError("请在成本筛选中选择「已覆盖」「未覆盖」或「全部」".into())
    }

    pub(crate) fn profit_loss_group_unsupported() -> Self {
        Self::ValidationError("不支持该盈亏分组".into())
    }

    pub(crate) fn profit_loss_pagination_invalid() -> Self {
        Self::ValidationError("分页参数无效".into())
    }

    pub(crate) fn profit_loss_query_expired() -> Self {
        Self::ValidationError("当前盈亏报表查询已失效，请从第一页重新查询".into())
    }

    pub(crate) fn profit_loss_attribution_group_invalid() -> Self {
        Self::ValidationError("未选中有效的历史归属分组，请返回盈亏报表重新选择".into())
    }

    pub(crate) fn profit_loss_attribution_identity_invalid() -> Self {
        Self::ValidationError("未选中有效的历史归属人员或组织，请返回盈亏报表重新选择".into())
    }

    pub(crate) fn profit_loss_sort_invalid() -> Self {
        Self::ValidationError("排序参数无效".into())
    }

    pub(crate) fn profit_loss_sort_field_unsupported() -> Self {
        Self::ValidationError("不支持该排序字段".into())
    }

    pub(crate) fn profit_loss_cost_type_invalid() -> Self {
        Self::ValidationError("当前成本类型不在可选范围内，请重新选择费用类别".into())
    }

    pub(crate) fn profit_loss_scope_version_required() -> Self {
        Self::data_scope_changed("无法继续查看盈亏报表的后续页，请从第一页刷新后再翻页")
    }

    pub(crate) fn payment_request_source_paused() -> Self {
        Self::ConflictError(
            "来源销售已减少本采购的商品数量或移除商品，请先让采购经办人处理采购变更，再提交付款申请".into(),
        )
    }
}

pub(crate) fn actual_finance_source_refs_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务实际来源引用不完整".into())
}

pub(crate) fn actual_finance_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知财务实际来源".into())
}

pub(crate) fn finance_root_identity_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少身份".into())
}

pub(crate) fn finance_root_version_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务对象缺少有效版本".into())
}

pub(crate) fn finance_source_identity_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务来源身份非法".into())
}

pub(crate) fn finance_sources_not_loaded() -> erp_identity::Error {
    erp_identity::Error::ValidationError("财务来源集合未读取".into())
}

pub(crate) fn funds_query_resource_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未支持的资金查询资源".into())
}

pub(crate) fn funds_reversal_resource_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金冲正资源".into())
}

pub(crate) fn funds_root_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("资金根不提供该授权事实".into())
}

pub(crate) fn funds_source_projection_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金关联投影".into())
}

pub(crate) fn funds_source_relation_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金来源关系".into())
}

pub(crate) fn funds_source_resource_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("资金来源资源不匹配".into())
}

pub(crate) fn funds_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知资金来源".into())
}

pub(crate) fn invoice_registration_state_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("发票真实登记状态无效".into())
}

pub(crate) fn invoice_result_state_forbidden() -> erp_identity::Error {
    erp_identity::Error::Forbidden("只有已登记或已红冲发票可读取登记结果".into())
}

pub(crate) fn refund_original_entry_not_found() -> erp_identity::Error {
    erp_identity::Error::ValidationError("退款原资金分录不存在".into())
}

pub(crate) fn refund_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知退款来源".into())
}

pub(crate) fn reversal_original_funds_identity_invalid() -> erp_identity::Error {
    erp_identity::Error::ValidationError("冲正原款单身份缺失或无效".into())
}

pub(crate) fn settlement_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("结算单不支持该授权事实".into())
}

pub(crate) fn settlement_source_descendant_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("结算来源不存在下级授权关系".into())
}

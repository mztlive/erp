use super::Error;

impl Error {
    pub(crate) fn approval_history_limit() -> Self {
        Self::ValidationError("审批历史过多，请按单据查看".into())
    }

    pub(crate) fn approval_material_changed() -> Self {
        Self::ConflictError("审批资料已变化，请刷新".into())
    }

    pub(crate) fn approval_sales_submission_missing() -> Self {
        Self::ConflictError("本次审批对应的销售提交不存在，请联系管理员核对".into())
    }

    pub(crate) fn approval_source_unavailable() -> Self {
        Self::NotFound("审批来源不可用".into())
    }

    pub(crate) fn completed_inquiry_records_missing() -> Self {
        Self::NotFound("已处理询价的需求或反馈记录缺失，请联系管理员核对".into())
    }

    pub(crate) fn document_business_org_disabled() -> Self {
        Self::BusinessLogicError("单据业务组织已停用，必须先完成交接".into())
    }

    pub(crate) fn document_business_org_missing() -> Self {
        Self::BusinessLogicError("单据业务组织缺失".into())
    }

    pub(crate) fn fee_feedback_round_invalid() -> Self {
        Self::ValidationError("费用反馈轮次无效".into())
    }

    pub(crate) fn inquiry_fee_attachment_not_readable() -> Self {
        Self::NotFound("询价费用附件不存在或无权读取".into())
    }

    pub(crate) fn inquiry_pagination_invalid() -> Self {
        Self::ValidationError("询价页码须为 1 至 500，搜索内容不能超过 100 字".into())
    }

    pub(crate) fn inquiry_scope_changed() -> Self {
        Self::ConflictError("DATA_SCOPE_CHANGED：询价访问范围已变化，请从第一页刷新".into())
    }

    pub(crate) fn inquiry_task_not_accessible() -> Self {
        Self::NotFound("当前询价任务不存在或无权操作".into())
    }

    pub(crate) fn inquiry_task_scope_or_version_changed() -> Self {
        Self::ConflictError("询价任务责任或版本已变化，请刷新".into())
    }

    pub(crate) fn inquiry_template_product_selection_invalid() -> Self {
        Self::ValidationError("请选择 1 至 1000 个不重复的商品".into())
    }

    pub(crate) fn inquiry_template_products_unavailable(count: usize, details: &str) -> Self {
        Self::ValidationError(format!(
            "有 {count} 个商品无法生成询价模板，本次未下载：{details}{}",
            if count > 5 { "；仅显示前 5 项，请处理后重试" } else { "" }
        ))
    }

    pub(crate) fn locked_contract_not_pdf() -> Self {
        Self::ConflictError("锁定合同正文不是 PDF，请核对归档文件".into())
    }

    pub(crate) fn original_sales_owner_inactive() -> Self {
        Self::BusinessLogicError("首次生效的负责销售已失效".into())
    }

    pub(crate) fn previous_sales_locked_contract_missing() -> Self {
        Self::ConflictError("销售原版本锁定合同不存在".into())
    }

    pub(crate) fn purchase_inquiry_task_permission_mismatch() -> Self {
        Self::ValidationError("采购询价任务不能使用其他资源权限".into())
    }

    pub(crate) fn sales_approval_material_ambiguous() -> Self {
        Self::ConflictError("本次销售提交关联了多份审批材料，请联系管理员核对后再处理".into())
    }

    pub(crate) fn sales_attribution_changed() -> Self {
        Self::ConflictError("销售归属事实已变化，请重新提交生效".into())
    }

    pub(crate) fn sales_change_approval_definition_missing() -> Self {
        Self::ConflictError("销售变更绑定的审批定义不存在".into())
    }

    pub(crate) fn sales_change_base_revision_mismatch() -> Self {
        Self::ConflictError("销售变更基准版本与销售单不匹配".into())
    }

    pub(crate) fn sales_change_command_result_unavailable() -> Self {
        Self::ValidationError("此处无法查看销售变更处理结果，请打开销售变更单核对当前状态".into())
    }

    pub(crate) fn sales_change_current_submission_missing() -> Self {
        Self::ConflictError("销售变更当前提交不存在".into())
    }

    pub(crate) fn sales_change_not_visible() -> Self {
        Self::NotFound("销售变更单不存在或无权查看".into())
    }

    pub(crate) fn sales_change_original_revision_missing() -> Self {
        Self::ConflictError("销售变更原版本不存在".into())
    }

    pub(crate) fn sales_change_query_limit() -> Self {
        Self::ValidationError("销售变更查询超过上限，请收窄原销售单条件".into())
    }

    pub(crate) fn sales_change_submission_content_missing() -> Self {
        Self::ConflictError("销售变更提交来源内容不存在".into())
    }

    pub(crate) fn sales_command_result_unavailable() -> Self {
        Self::ValidationError("暂时无法从此处查看销售处理结果，请打开原销售单核对当前状态，勿重复操作".into())
    }

    pub(crate) fn sales_contract_and_evidence_limit() -> Self {
        Self::ConflictError("销售合同与凭证超过100个文件".into())
    }

    pub(crate) fn sales_detail_actor_required() -> Self {
        Self::Unauthenticated("销售详情必须提供当前账号".into())
    }

    pub(crate) fn sales_effective_attribution_missing() -> Self {
        Self::BusinessLogicError("这张销售单缺少生效时的归属记录，请联系销售经办人核对".into())
    }

    pub(crate) fn sales_evidence_inheritance_ambiguous() -> Self {
        Self::ConflictError("无法确定应沿用哪次销售单的凭证，请联系销售经办人核对历史凭证".into())
    }

    pub(crate) fn sales_evidence_link_changed() -> Self {
        Self::NotFound("销售单凭证关联不存在或已变化".into())
    }

    pub(crate) fn sales_evidence_not_downloadable() -> Self {
        Self::NotFound("销售单凭证不存在或无权下载".into())
    }

    pub(crate) fn sales_export_encoding_failed() -> Self {
        Self::Internal("销售导出列表无法编码".into())
    }

    pub(crate) fn sales_export_source_changed() -> Self {
        Self::ConflictError("销售导出根或合同引用已变化，请重新查询".into())
    }

    pub(crate) fn sales_export_unavailable() -> Self {
        Self::ValidationError("暂时无法导出销售单，请返回销售单列表重新查询后导出".into())
    }

    pub(crate) fn sales_inherited_material_limit() -> Self {
        Self::ConflictError("销售继承材料超过100个文件".into())
    }

    pub(crate) fn sales_inquiry_access_permission_mismatch() -> Self {
        Self::ValidationError("销售询价访问器收到其他资源权限".into())
    }

    pub(crate) fn sales_order_access_permission_mismatch() -> Self {
        Self::ValidationError("销售访问器收到其他资源权限".into())
    }

    pub(crate) fn sales_order_list_unavailable() -> Self {
        Self::ValidationError("暂时无法查看销售单列表，请从第一页重新查询".into())
    }

    pub(crate) fn sales_order_not_actionable() -> Self {
        Self::NotFound("销售单不存在或无权操作".into())
    }

    pub(crate) fn sales_proposal_not_visible() -> Self {
        Self::NotFound("销售方案不存在或无权查看".into())
    }

    pub(crate) fn sales_revision_approval_submission_mismatch() -> Self {
        Self::ConflictError("销售版本与原审批提交不一致".into())
    }

    pub(crate) fn sales_revision_approval_submission_missing() -> Self {
        Self::ConflictError("销售版本原审批提交不存在".into())
    }

    pub(crate) fn sales_revision_change_submission_mismatch() -> Self {
        Self::ConflictError("销售版本与原变更审批提交不一致".into())
    }

    pub(crate) fn sales_submission_approval_mismatch() -> Self {
        Self::ConflictError("销售提交与本次审批资料不一致，请联系管理员核对".into())
    }

    pub(crate) fn sales_submission_contract_missing() -> Self {
        Self::ConflictError("销售提交关联合同不存在".into())
    }

    pub(crate) fn sales_submission_contract_revision_missing() -> Self {
        Self::ConflictError("销售提交锁定的合同版本不存在".into())
    }

    pub(crate) fn sales_submission_line_limit() -> Self {
        Self::ConflictError("销售提交行数超出范围".into())
    }

    pub(crate) fn sales_submission_locked_contract_mismatch() -> Self {
        Self::ConflictError("销售提交与锁定合同的客户或合同关系不匹配".into())
    }

    pub(crate) fn sales_submission_order_missing() -> Self {
        Self::ConflictError("销售提交对应销售单不存在".into())
    }

    pub(crate) fn selection_booklet_not_visible() -> Self {
        Self::NotFound("选品册不存在或无权查看".into())
    }

    pub(crate) fn source_sales_contract_not_pdf() -> Self {
        Self::ConflictError("来源销售锁定合同正文不是 PDF".into())
    }

    pub(crate) fn source_sales_contract_pdf_not_found() -> Self {
        Self::NotFound("来源销售合同 PDF 不存在".into())
    }

    pub(crate) fn source_sales_contract_revision_mismatch() -> Self {
        Self::ConflictError("来源销售与合同版本不匹配".into())
    }

    pub(crate) fn source_sales_deal_lines_incomplete() -> Self {
        Self::ConflictError("来源销售成交明细不完整".into())
    }

    pub(crate) fn source_sales_locked_contract_missing() -> Self {
        Self::ConflictError("来源销售锁定的合同不存在".into())
    }

    pub(crate) fn source_sales_locked_contract_revision_missing() -> Self {
        Self::ConflictError("来源销售锁定的合同版本不存在".into())
    }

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

    pub(crate) fn source_sales_order_missing_conflict() -> Self {
        Self::ConflictError("来源销售单不存在".into())
    }

    pub(crate) fn source_sales_revision_approval_mismatch() -> Self {
        Self::ConflictError("来源销售版本与本次审批资料不一致".into())
    }

    pub(crate) fn timeline_page_size_invalid() -> Self {
        Self::ValidationError("每次读取条数须为 1 至 100".into())
    }

    pub(crate) fn timeline_position_invalid() -> Self {
        Self::ValidationError("时间线位置无效，请刷新后重试".into())
    }

    pub(crate) fn timeline_related_record_limit() -> Self {
        Self::ValidationError("关联记录过多，请按单据查看办理动态".into())
    }
}

pub(crate) fn sales_authorization_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("销售模型不支持该事实维度".into())
}

pub(crate) fn sales_order_source_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("销售单没有来源关系".into())
}

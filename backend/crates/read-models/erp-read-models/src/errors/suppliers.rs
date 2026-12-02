use super::Error;

impl Error {
    pub(crate) fn executed_purchase_line_not_found() -> Self {
        Self::NotFound("原执行采购明细不存在".into())
    }

    pub(crate) fn application_record_not_object() -> Self {
        Self::Internal("申请记录不是对象".into())
    }

    pub(crate) fn authentication_expired() -> Self {
        Self::Unauthenticated("认证已失效".into())
    }

    pub(crate) fn connection_job_not_found() -> Self {
        Self::NotFound("连接后台任务不存在".into())
    }

    pub(crate) fn current_cooperation_revision_missing() -> Self {
        Self::ConflictError("当前正式商务版本缺失".into())
    }

    pub(crate) fn current_cooperation_revision_owner_mismatch() -> Self {
        Self::ConflictError("当前正式商务版本归属异常".into())
    }

    pub(crate) fn current_offering_revision_missing() -> Self {
        Self::ConflictError("当前正式供给版本缺失".into())
    }

    pub(crate) fn current_offering_revision_owner_mismatch() -> Self {
        Self::ConflictError("当前正式供给版本归属异常".into())
    }

    pub(crate) fn existing_offering_revision_missing() -> Self {
        Self::ConflictError("既有供给当前版本缺失".into())
    }

    pub(crate) fn existing_offering_revision_owner_mismatch() -> Self {
        Self::ConflictError("既有供给当前版本归属异常".into())
    }

    pub(crate) fn existing_offering_sku_facts_missing() -> Self {
        Self::ConflictError("既有供给SKU资料缺失".into())
    }

    pub(crate) fn existing_offering_sku_missing() -> Self {
        Self::ConflictError("既有供给SKU不存在".into())
    }

    pub(crate) fn offering_detail_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供给详情，请从供给列表重新打开".into())
    }

    pub(crate) fn offering_list_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供给列表，请从第一页重新查询".into())
    }

    pub(crate) fn offering_not_visible() -> Self {
        Self::NotFound("供给不存在或无权查看".into())
    }

    pub(crate) fn pagination_range_too_wide() -> Self {
        Self::ValidationError("分页范围过大".into())
    }

    pub(crate) fn pending_offering_application_limit() -> Self {
        Self::ValidationError("该供给待确认申请超过100项，请先处理已有申请".into())
    }

    pub(crate) fn portal_application_type_invalid() -> Self {
        Self::Internal("门户申请类型非法".into())
    }

    pub(crate) fn portal_page_size_invalid() -> Self {
        Self::ValidationError("每页条数须为 1 至 100".into())
    }

    pub(crate) fn procurement_impact_quantity_overflow() -> Self {
        Self::Internal("采购影响数量越界".into())
    }

    pub(crate) fn purchase_impact_application_status_unsupported() -> Self {
        Self::ValidationError("采购影响不接受申请状态筛选".into())
    }

    pub(crate) fn purchase_impact_object_limit() -> Self {
        Self::ValidationError("采购提示读取超过一千个对象".into())
    }

    pub(crate) fn purchase_impact_open_fulfillment_limit() -> Self {
        Self::ValidationError("采购未完成履约任务超过影响读取上限".into())
    }

    pub(crate) fn purchase_impact_open_restock_limit() -> Self {
        Self::ValidationError("采购未完成入库作业超过影响读取上限".into())
    }

    pub(crate) fn purchase_impact_source_line_limit() -> Self {
        Self::ValidationError("采购提示选源行超过一万行".into())
    }

    pub(crate) fn purchase_source_hint_limit() -> Self {
        Self::ValidationError("采购选源超过提示读取上限".into())
    }

    pub(crate) fn purchase_source_offering_supplier_mismatch() -> Self {
        Self::Internal("采购正式选源的供应商与供给归属不符".into())
    }

    pub(crate) fn search_text_too_long() -> Self {
        Self::ValidationError("搜索文本过长".into())
    }

    pub(crate) fn settlement_review_task_read_failed() -> Self {
        Self::Internal("正式结算复核任务读取失败".into())
    }

    pub(crate) fn source_catalog_sync_unavailable() -> Self {
        Self::BusinessLogicError("暂时无法读取供应商商品同步设置，请联系管理员核对供应商连接".into())
    }

    pub(crate) fn supplier_application_not_accessible() -> Self {
        Self::NotFound("申请不存在或无权访问".into())
    }

    pub(crate) fn supplier_application_not_visible() -> Self {
        Self::NotFound("申请不存在或无权查看".into())
    }

    pub(crate) fn supplier_application_query_limit() -> Self {
        Self::ValidationError("申请数量超出审核列表范围，请收窄状态或搜索".into())
    }

    pub(crate) fn supplier_application_scope_unavailable() -> Self {
        Self::Forbidden("暂时无法确认当前账号可查看的供应商申请，请联系管理员".into())
    }

    pub(crate) fn supplier_application_status_invalid() -> Self {
        Self::ValidationError("申请状态无效".into())
    }

    pub(crate) fn supplier_catalog_pagination_invalid() -> Self {
        Self::ValidationError("请从第 1 页查询商品，每页可显示 1 至 100 条".into())
    }

    pub(crate) fn supplier_catalog_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供应商商品目录，请从供应商连接详情重新打开".into())
    }

    pub(crate) fn supplier_connection_detail_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供应商连接详情，请从供应商连接列表重新打开".into())
    }

    pub(crate) fn supplier_connection_not_found() -> Self {
        Self::NotFound("连接不存在".into())
    }

    pub(crate) fn supplier_connection_reference_action_invalid() -> Self {
        Self::ValidationError("此处只能选择连接地址或授权凭据，请返回供应商连接设置选择配置类型".into())
    }

    pub(crate) fn supplier_cooperation_unavailable() -> Self {
        Self::BusinessLogicError("供应商商务档案不可用".into())
    }

    pub(crate) fn supplier_fulfillment_detail_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供应商履约详情，请从供应商履约列表重新打开".into())
    }

    pub(crate) fn supplier_fulfillment_order_not_visible() -> Self {
        Self::NotFound("供应商履约订单不存在或无权查看".into())
    }

    pub(crate) fn supplier_logistics_order_mismatch() -> Self {
        Self::ConflictError("供应商物流观察与当前订单不一致".into())
    }

    pub(crate) fn supplier_management_status_invalid() -> Self {
        Self::ValidationError("请选择「启用」或「停用」作为状态筛选条件".into())
    }

    pub(crate) fn supplier_not_visible() -> Self {
        Self::NotFound("供应商不存在或无权查看".into())
    }

    pub(crate) fn supplier_order_task_mismatch() -> Self {
        Self::BusinessLogicError("这条待办不属于当前供应商订单，请从工作台打开对应待办".into())
    }

    pub(crate) fn supplier_party_unavailable() -> Self {
        Self::BusinessLogicError("供应商主体资料不可用".into())
    }

    pub(crate) fn supplier_portal_management_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供应商门户管理资料，请刷新页面后重新打开".into())
    }

    pub(crate) fn supplier_portal_pagination_invalid() -> Self {
        Self::ValidationError("分页大小必须在1至100之间，页码从1开始".into())
    }

    pub(crate) fn supplier_settlement_detail_unavailable() -> Self {
        Self::ValidationError("暂时无法查看供应商结算详情，请从结算列表重新打开".into())
    }

    pub(crate) fn supplier_settlement_not_found() -> Self {
        Self::NotFound("供应商结算单不存在".into())
    }

    pub(crate) fn supplier_settlement_not_visible() -> Self {
        Self::NotFound("供应商结算单不存在或无权查看".into())
    }

    pub(crate) fn supplier_endpoint_reference_options_unavailable() -> Self {
        Self::BusinessLogicError("暂时无法获取连接地址选项，请联系管理员核对供应商连接设置".into())
    }

    pub(crate) fn supplier_credential_reference_options_unavailable() -> Self {
        Self::BusinessLogicError("暂时无法获取授权凭据选项，请联系管理员核对供应商授权设置".into())
    }

    pub(crate) fn supplier_business_profile_reference_options_unavailable() -> Self {
        Self::BusinessLogicError("暂时无法获取商务配置选项，请联系管理员核对供应商设置".into())
    }
}

use crate::Error;

pub(crate) fn accept_failed() -> Error {
    Error::Internal("当前反馈快照缺失".into())
}

pub(crate) fn accepted_feedback_blocked() -> Error {
    Error::BusinessLogicError("需求已变更，必须接受新反馈".into())
}

pub(crate) fn address_quantity_blocked() -> Error {
    Error::BusinessLogicError("新地址数量低于已占用及已消耗数量".into())
}

pub(crate) fn address_quantity_disallowed() -> Error {
    Error::ValidationError("地址数量合计不得少于需求数量".into())
}

pub(crate) fn address_quantity_must_be_positive() -> Error {
    Error::ValidationError("地址数量必须为正且符合单位精度".into())
}

pub(crate) fn address_required() -> Error {
    Error::ValidationError("更换需求行或收件地址必须建立新的配送身份".into())
}

pub(crate) fn address_reservation_disallowed() -> Error {
    Error::BusinessLogicError("地址可供量不得低于已占用及已消耗量".into())
}

pub(crate) fn allocation_ids_insert_allocation_invalid() -> Error {
    Error::ValidationError("配送分配身份重复".into())
}

pub(crate) fn assign_shared_fee_owner_fee_procurement_invalid() -> Error {
    Error::ValidationError("未能确定整单费用责任采购，请检查采购责任配置".into())
}

pub(crate) fn available_fee_fee_disallowed() -> Error {
    Error::BusinessLogicError("零额费用不能新增办理".into())
}

pub(crate) fn close_inquiry_restricted() -> Error {
    Error::BusinessLogicError("只能引用当前已接受且未关闭的询价结果".into())
}

pub(crate) fn delivery_address_inquiry_invalid() -> Error {
    Error::ValidationError("专项报价配送地址不属于本行询价需求".into())
}

pub(crate) fn delivery_address_quantity_blocked() -> Error {
    Error::BusinessLogicError("配送地址可转数量不足".into())
}

pub(crate) fn delivery_address_scope_required() -> Error {
    Error::ValidationError("实物专项报价必须明确配送地址范围".into())
}

pub(crate) fn demand_allocations_invalid() -> Error {
    Error::ValidationError("实物转单必须明确配送分配身份".into())
}

pub(crate) fn draft_source_blocked() -> Error {
    Error::BusinessLogicError("只有销售草稿来源占用允许调整".into())
}

pub(crate) fn ensure_fee_sales_attribution_inquiry_fee_not_found() -> Error {
    Error::NotFound("询价费用不存在".into())
}

pub(crate) fn ensure_version_inquiry_conflict() -> Error {
    Error::ConflictError("询价已发生变化，请刷新后重试".into())
}

pub(crate) fn fee_amount_disallowed() -> Error {
    Error::BusinessLogicError("已发生费用或负金额不能调整".into())
}

pub(crate) fn fee_amount_exceeded() -> Error {
    Error::BusinessLogicError("费用分摊合计超过当前已接受金额".into())
}

pub(crate) fn fee_amount_missing() -> Error {
    Error::BusinessLogicError("费用尚无有效销售金额归属".into())
}

pub(crate) fn fee_available_amount_fee_overflow() -> Error {
    Error::ValidationError("费用分摊余额计算溢出".into())
}

pub(crate) fn fee_disallowed() -> Error {
    Error::BusinessLogicError("已发生或已登记费用不能直接释放".into())
}

pub(crate) fn fee_disallowed_exceeded() -> Error {
    Error::ValidationError("费用不得超过 100 项".into())
}

pub(crate) fn fee_inquiry_blocked() -> Error {
    Error::BusinessLogicError("费用正在重新询价".into())
}

pub(crate) fn fee_line_conflict() -> Error {
    Error::ConflictError("费用办理明细已登记来源".into())
}

pub(crate) fn fee_not_found() -> Error {
    Error::NotFound("已接受费用".into())
}

pub(crate) fn fee_overflow() -> Error {
    Error::ValidationError("费用余额计算溢出".into())
}

pub(crate) fn fee_procurement_blocked() -> Error {
    Error::BusinessLogicError("整单费用须明确责任采购后发布".into())
}

pub(crate) fn fee_procurement_duplicate() -> Error {
    Error::BusinessLogicError("费用重复或超出当前采购责任".into())
}

pub(crate) fn fee_procurement_forbidden() -> Error {
    Error::Forbidden("费用不属于当前责任采购工作".into())
}

pub(crate) fn fee_procurement_invalid() -> Error {
    Error::ValidationError("整单费用责任人须属于本轮责任采购".into())
}

pub(crate) fn fee_procurement_out_of_range() -> Error {
    Error::Forbidden("费用超出当前采购责任范围".into())
}

pub(crate) fn fee_procurement_required() -> Error {
    Error::BusinessLogicError("整单费用必须由明确指定的费用责任采购维护".into())
}

pub(crate) fn fee_product_invalid() -> Error {
    Error::ValidationError("费用商品范围无效或重复".into())
}

pub(crate) fn fee_required() -> Error {
    Error::ValidationError("反馈必须覆盖全部需求行且费用不得超过 100 行".into())
}

pub(crate) fn fee_reservation_disallowed() -> Error {
    Error::BusinessLogicError("费用分摊不得低于已有有效占用及办理金额".into())
}

pub(crate) fn fee_result_blocked() -> Error {
    Error::BusinessLogicError("费用新结果低于来源占用或改写已有办理身份".into())
}

pub(crate) fn fee_sales_order_blocked() -> Error {
    Error::BusinessLogicError("须先明确费用对销售单的金额分摊".into())
}

pub(crate) fn fee_source_blocked() -> Error {
    Error::BusinessLogicError("费用来源或销售分摊可用余额不足".into())
}

pub(crate) fn fee_source_disallowed() -> Error {
    Error::BusinessLogicError("已释放费用来源不能登记发生".into())
}

pub(crate) fn fee_source_duplicate() -> Error {
    Error::ValidationError("费用来源身份重复".into())
}

pub(crate) fn fee_source_exceeded() -> Error {
    Error::BusinessLogicError("费用分摊合计超过来源金额".into())
}

pub(crate) fn fee_source_reservation_conflict() -> Error {
    Error::ConflictError("费用来源占用已用于其他内容".into())
}

pub(crate) fn fee_source_reservation_not_found() -> Error {
    Error::NotFound("费用来源占用".into())
}

pub(crate) fn fee_tax_rate_invalid() -> Error {
    Error::ValidationError("费用税率或金额不符合已接受结果，请先重新询价".into())
}

pub(crate) fn fee_too_long() -> Error {
    Error::ValidationError("费用说明过长".into())
}

pub(crate) fn feedback_snapshot_inquiry_fee_not_found() -> Error {
    Error::BusinessLogicError("询价费用反馈不存在".into())
}

pub(crate) fn inquiry_blocked() -> Error {
    Error::BusinessLogicError("询价历史已达到容量限制，请复制为新询价继续处理".into())
}

pub(crate) fn inquiry_changed() -> Error {
    Error::ConflictError("询价需求行已变化".into())
}

pub(crate) fn inquiry_close_already_closed() -> Error {
    Error::BusinessLogicError("询价已关闭".into())
}

pub(crate) fn inquiry_command_invalid() -> Error {
    Error::Internal("询价命令回执格式无效，禁止重新执行".into())
}

pub(crate) fn inquiry_conflict() -> Error {
    Error::ConflictError("同一操作号已用于不同询价内容".into())
}

pub(crate) fn inquiry_disallowed() -> Error {
    Error::ValidationError("专项报价可供量不得超过本行询价需求".into())
}

pub(crate) fn inquiry_fee_not_found() -> Error {
    Error::BusinessLogicError("询价费用不存在".into())
}

pub(crate) fn inquiry_not_found() -> Error {
    Error::NotFound("询价".into())
}

pub(crate) fn inquiry_product_invalid() -> Error {
    Error::ValidationError("询价须包含 1 至 200 条商品行".into())
}

pub(crate) fn inquiry_query_mismatch() -> Error {
    Error::ValidationError("询价授权查询模型不匹配".into())
}

pub(crate) fn inquiry_read_invalid() -> Error {
    Error::ValidationError("询价批量读取最多 10000 个身份".into())
}

pub(crate) fn inquiry_source_not_found() -> Error {
    Error::NotFound("询价来源占用".into())
}

pub(crate) fn inquiry_status_disallowed() -> Error {
    Error::BusinessLogicError("当前询价状态不允许此操作".into())
}

pub(crate) fn inquiry_submission_not_submitted() -> Error {
    Error::BusinessLogicError("询价需求尚未提交".into())
}

pub(crate) fn inquiry_unavailable() -> Error {
    Error::Internal("询价资料无法持久化".into())
}

pub(crate) fn line_ids_insert_line_invalid() -> Error {
    Error::ValidationError("需求行身份重复".into())
}

pub(crate) fn merge_feedback_work_procurement_blocked() -> Error {
    Error::BusinessLogicError("采购工作尚未覆盖全部责任需求".into())
}

pub(crate) fn note_chars_count_invalid() -> Error {
    Error::ValidationError("需求说明过长".into())
}

pub(crate) fn previous_owner_target_owner_line_ids_invalid() -> Error {
    Error::ValidationError("改派责任未发生变化".into())
}

pub(crate) fn procurement_blocked() -> Error {
    Error::BusinessLogicError("尚有需求未分派当前责任采购".into())
}

pub(crate) fn procurement_current_revision_required() -> Error {
    Error::BusinessLogicError("全部责任采购必须完成当前版本工作后发布".into())
}

pub(crate) fn procurement_duplicate() -> Error {
    Error::BusinessLogicError("当前采购责任行重复".into())
}

pub(crate) fn procurement_scope_forbidden() -> Error {
    Error::Forbidden("采购工作包含当前责任范围外的需求".into())
}

pub(crate) fn product_duplicate() -> Error {
    Error::ValidationError("反馈商品行重复".into())
}

pub(crate) fn product_invalid() -> Error {
    Error::ValidationError("反馈包含不属于当前需求的商品行".into())
}

pub(crate) fn product_quantity_blocked() -> Error {
    Error::BusinessLogicError("商品可转数量不足".into())
}

pub(crate) fn product_quantity_must_be_positive() -> Error {
    Error::ValidationError("商品数量必须为正且符合单位精度".into())
}

pub(crate) fn product_required() -> Error {
    Error::ValidationError("每件可供商品必须填写一条报价".into())
}

pub(crate) fn product_save_invalid() -> Error {
    Error::ValidationError("每件商品最多保存一条报价".into())
}

pub(crate) fn product_shipping_address_invalid() -> Error {
    Error::ValidationError("每条商品最多分配 100 个收货地址".into())
}

pub(crate) fn product_specification_too_long() -> Error {
    Error::ValidationError("商品规格或交付条件过长".into())
}

pub(crate) fn product_submission_required() -> Error {
    Error::ValidationError("实物商品提交前必须补齐配送地址".into())
}

pub(crate) fn public_note_chars_count_invalid() -> Error {
    Error::ValidationError("供给说明超出限制".into())
}

pub(crate) fn quantity_amount_out_of_range() -> Error {
    Error::ValidationError("数量或金额超出范围".into())
}

pub(crate) fn quantity_invalid() -> Error {
    Error::ValidationError("供给结论、可供数量或剩余说明不符合要求；待确认不得发布".into())
}

pub(crate) fn quantity_must_be_positive() -> Error {
    Error::ValidationError("转单数量必须大于零".into())
}

pub(crate) fn quantity_product_invalid() -> Error {
    Error::ValidationError("转单数量不符合商品单位精度".into())
}

pub(crate) fn quantity_product_must_be_positive() -> Error {
    Error::ValidationError("供给数量必须为正且符合商品单位精度".into())
}

pub(crate) fn quantity_reservation_blocked() -> Error {
    Error::BusinessLogicError("新需求数量低于已占用及已消耗数量".into())
}

pub(crate) fn quantity_scope_blocked() -> Error {
    Error::BusinessLogicError("转单数量没有适用价格或配送范围".into())
}

pub(crate) fn reservation_disallowed() -> Error {
    Error::BusinessLogicError("可供量不得低于已占用及已消耗量".into())
}

pub(crate) fn reservation_fee_disallowed() -> Error {
    Error::BusinessLogicError("已分摊或已占用费用不得删除".into())
}

pub(crate) fn resize_fee_allocation_fee_source_disallowed() -> Error {
    Error::ConflictError("费用分摊身份不得改换销售或来源费用".into())
}

pub(crate) fn revision_scope_out_of_range() -> Error {
    Error::Internal("需求版本超出范围".into())
}

pub(crate) fn round_feedback_round_conflict() -> Error {
    Error::ConflictError("反馈轮次已变化".into())
}

pub(crate) fn sales_inquiry_fee_amount_disallowed() -> Error {
    Error::ValidationError("费用金额不得为负数".into())
}

pub(crate) fn sales_order_fee_blocked() -> Error {
    Error::BusinessLogicError("销售单不在本费用关联的商品范围内".into())
}

pub(crate) fn sales_reference_price_gross_is_some_and_price_invalid() -> Error {
    Error::ValidationError("销售参考价不得为负数".into())
}

pub(crate) fn save_fee_blocked() -> Error {
    Error::BusinessLogicError("请先保存当前责任反馈及费用".into())
}

pub(crate) fn scope_inquiry_blocked() -> Error {
    Error::BusinessLogicError("本范围正在重新询价，暂停新增转单".into())
}

pub(crate) fn scope_iter_any_forbidden() -> Error {
    Error::Forbidden("内部报价超出当前责任行".into())
}

pub(crate) fn scope_out_of_range() -> Error {
    Error::Internal("反馈轮次超出范围".into())
}

pub(crate) fn scope_product_invalid() -> Error {
    Error::ValidationError("重询范围包含未知商品或费用".into())
}

pub(crate) fn selection_price_id_line_invalid() -> Error {
    Error::ValidationError("转单必须明确有效的供给报价".into())
}

pub(crate) fn sku_required() -> Error {
    Error::ValidationError("更换 SKU 必须建立新的需求行身份".into())
}

pub(crate) fn source_disallowed() -> Error {
    Error::BusinessLogicError("已释放来源不能消耗".into())
}

pub(crate) fn source_missing() -> Error {
    Error::Internal("来源原需求快照缺失".into())
}

pub(crate) fn source_quantity_must_be_positive() -> Error {
    Error::ValidationError("来源数量必须为正".into())
}

pub(crate) fn source_quantity_required() -> Error {
    Error::ValidationError("转单来源数量不能为空或超过限制".into())
}

pub(crate) fn source_reservation_conflict() -> Error {
    Error::ConflictError("来源占用身份已用于其他内容".into())
}

pub(crate) fn source_reservation_delete_disallowed() -> Error {
    Error::BusinessLogicError("已有来源占用的需求行不得删除".into())
}

pub(crate) fn source_reservation_disallowed() -> Error {
    Error::BusinessLogicError("已有来源占用的配送地址不得删除".into())
}

pub(crate) fn source_revision_invalid() -> Error {
    Error::ValidationError("来源行不属于原需求版本".into())
}

pub(crate) fn submission_inquiry_conflict() -> Error {
    Error::ConflictError("同一提交标识已用于其他询价操作，请刷新页面后重试".into())
}

pub(crate) fn submission_validation_invalid() -> Error {
    Error::ValidationError("提交校验标识无效，请刷新页面后重试".into())
}

pub(crate) fn tax_rate_publish_invalid() -> Error {
    Error::ValidationError("请填写报价税率后再发布".into())
}

pub(crate) fn tax_rate_required() -> Error {
    Error::ValidationError("税率必须在 0 至 1 之间".into())
}

pub(crate) fn unit_code_too_long() -> Error {
    Error::ValidationError("单位编码过长".into())
}

pub(crate) fn unit_price_disallowed() -> Error {
    Error::ValidationError("含税供给单价不得为负数".into())
}

pub(crate) fn unit_price_publish_invalid() -> Error {
    Error::ValidationError("请填写含税供给单价后再发布".into())
}

pub(crate) fn validate_allocation_selection_delivery_address_inquiry_invalid() -> Error {
    Error::ValidationError("配送地址不属于询价需求".into())
}

pub(crate) fn validate_feedback_floor_invalid() -> Error {
    Error::ValidationError("反馈缺少需求行".into())
}

pub(crate) fn validate_quantity_selection_invalid() -> Error {
    Error::ValidationError("转单行不属于已接受反馈".into())
}

pub(crate) fn validate_reinquiry_scope_blocked() -> Error {
    Error::BusinessLogicError("尚无反馈可重询".into())
}

pub(crate) fn validate_selection_precision_invalid() -> Error {
    Error::ValidationError("需求行不存在".into())
}

pub(crate) fn write_off_required() -> Error {
    Error::BusinessLogicError("核销专项报价额度必须关联有效的销售变更，请核对后重试".into())
}

pub(crate) const INQUIRY_SOURCE_INVALID: &str = "询价未登记来源关系";
pub(crate) const QUERY_INQUIRY_UNSUPPORTED: &str = "当前查询条件不支持此询价授权范围，请调整后重试";

use crate::Error;

pub(crate) fn add_quantity_scope_out_of_range() -> Error {
    Error::ValidationError("专项报价采用数量超出范围".into())
}

pub(crate) fn address_changed() -> Error {
    Error::BusinessLogicError("专项报价同一地址累计采用超量或地址已变化".into())
}

pub(crate) fn address_corrupt() -> Error {
    Error::ConflictError("专项报价地址采用余额损坏".into())
}

pub(crate) fn address_invalid() -> Error {
    Error::ValidationError("专项报价每行最多100个地址".into())
}

pub(crate) fn address_missing() -> Error {
    Error::BusinessLogicError("专项报价适用地址缺失或变化，请重新确认".into())
}

pub(crate) fn address_quantity_blocked() -> Error {
    Error::BusinessLogicError("专项报价地址或分配数量不适用，请重新确认".into())
}

pub(crate) fn address_quantity_conflict() -> Error {
    Error::ConflictError("专项报价采用地址数量不守恒".into())
}

pub(crate) fn address_quantity_corrupt() -> Error {
    Error::ConflictError("专项报价采用地址数量损坏".into())
}

pub(crate) fn address_quantity_out_of_range() -> Error {
    Error::ValidationError("专项报价地址数量超出范围".into())
}

pub(crate) fn address_quantity_overflow() -> Error {
    Error::ConflictError("专项报价采用地址数量溢出".into())
}

pub(crate) fn address_quantity_unavailable() -> Error {
    Error::ValidationError("专项报价的适用地址或数量无法核对，请重新选择收货地址并检查数量".into())
}

pub(crate) fn address_record_missing() -> Error {
    Error::ConflictError("专项报价地址采用记录缺失".into())
}

pub(crate) fn base_id_quote_conflict() -> Error {
    Error::ConflictError("专项报价余额归属不一致".into())
}

pub(crate) fn base_id_reservation_conflict() -> Error {
    Error::ConflictError("专项报价释放凭证无效，请核对后重试".into())
}

pub(crate) fn ensure_offering_inquiry_not_found() -> Error {
    Error::NotFound("询价报价引用供给不存在".into())
}

pub(crate) fn fee_record_mismatch() -> Error {
    Error::ConflictError("费用关联信息与原记录不一致，请刷新后核对".into())
}

pub(crate) fn inquiry_blocked() -> Error {
    Error::BusinessLogicError("专项报价不属于本次询价需求及供应身份".into())
}

pub(crate) fn inquiry_fee_invalid() -> Error {
    Error::ValidationError("询价费用关联信息或内容无效，请核对后重试".into())
}

pub(crate) const INQUIRY_FEE_REQUIRED: &str = "询价费用付款条件不能为空";
pub(crate) const INQUIRY_FEE_TOO_LONG: &str = "询价费用付款条件过长";
pub(crate) fn inquiry_invalid() -> Error {
    Error::ValidationError("询价报价作用域或供应身份非法".into())
}

pub(crate) fn inquiry_not_found() -> Error {
    Error::NotFound("询价内部报价不存在".into())
}

pub(crate) fn inquiry_note_too_long() -> Error {
    Error::ValidationError("询价报价备注过长".into())
}

pub(crate) fn inquiry_owner_mismatch() -> Error {
    Error::BusinessLogicError("询价报价供给归属不符或已停用".into())
}

pub(crate) fn inquiry_revision_missing() -> Error {
    Error::ValidationError("询价报价身份或版本缺失".into())
}

pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "报价登记人不能为空";
pub(crate) fn procurement_conflict() -> Error {
    Error::ConflictError("专项采购采用已释放".into())
}

pub(crate) fn procurement_missing() -> Error {
    Error::ConflictError("专项采购采用缺失".into())
}

pub(crate) fn procurement_out_of_range() -> Error {
    Error::BusinessLogicError("专项报价累计采购超出可供量，请重新确认".into())
}

pub(crate) fn procurement_quantity_blocked() -> Error {
    Error::BusinessLogicError("专项报价采购数量或交期不满足，请重新确认".into())
}

pub(crate) fn procurement_record_missing() -> Error {
    Error::ConflictError("专项采购采用记录缺失".into())
}

pub(crate) fn procurement_restore_missing() -> Error {
    Error::ConflictError("原专项采购采用缺失，禁止恢复".into())
}

pub(crate) fn quantity_corrupt() -> Error {
    Error::ConflictError("专项报价采用数量损坏".into())
}

pub(crate) fn quantity_mismatch() -> Error {
    Error::ValidationError("专项报价配送数量不足或与本次采用数量不匹配".into())
}

pub(crate) fn quantity_scope_out_of_range() -> Error {
    Error::ValidationError("专项报价累计采用数量超出范围".into())
}

pub(crate) fn quote_data_quote_id_conflict() -> Error {
    Error::ConflictError("原专项报价与采用余额归属不一致".into())
}

pub(crate) const QUOTE_NORMALIZE_REQUIRED_TEXT: &str = "报价登记人过长";
pub(crate) fn reason_unavailable() -> Error {
    Error::ValidationError("无法供货须填写原因".into())
}

pub(crate) fn release_conflict() -> Error {
    Error::ConflictError("专项报价采用余额损坏".into())
}

pub(crate) fn release_reservation_conflict() -> Error {
    Error::ConflictError("专项报价采用余额缺失".into())
}

pub(crate) fn reserve_quote_conflict() -> Error {
    Error::ConflictError("专项报价余额缺失，禁止采用".into())
}

pub(crate) fn resize_quote_conflict() -> Error {
    Error::ConflictError("专项报价余额缺失".into())
}

pub(crate) fn restore_address_conflict() -> Error {
    Error::ConflictError("恢复专项采用的地址不属于原保留范围".into())
}

pub(crate) fn restore_disallowed() -> Error {
    Error::ConflictError("恢复不得切换原专项报价".into())
}

pub(crate) fn restore_existing_usage_conflict() -> Error {
    Error::ConflictError("原专项报价余额缺失".into())
}

pub(crate) fn restore_quantity_corrupt() -> Error {
    Error::ConflictError("专项采用恢复数量损坏".into())
}

pub(crate) fn restore_quantity_disallowed() -> Error {
    Error::ConflictError("仅可恢复同一已保留专项采用，不得增加数量或新地址".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("专项报价版本已变化，请重新确认".into())
}

pub(crate) fn revision_source_disallowed() -> Error {
    Error::ConflictError("报价版本须连续且稳定报价身份不得换需求或供应来源".into())
}

pub(crate) fn scope_out_of_range() -> Error {
    Error::ValidationError("专项报价待生效范围超出限制".into())
}

pub(crate) fn supplier_unavailable() -> Error {
    Error::BusinessLogicError("供应商已回复无法供货，请重新确认".into())
}

pub(crate) fn tax_rate_quantity_invalid() -> Error {
    Error::ValidationError("专项报价价格、税率或数量非法".into())
}

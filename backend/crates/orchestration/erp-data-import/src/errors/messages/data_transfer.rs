use crate::Error;

pub(crate) fn archive_file_generate_failed() -> Error {
    Error::Internal("文件包生成失败".into())
}

pub(crate) fn archive_selection_product_invalid() -> Error {
    Error::ValidationError("请选择商品".into())
}

pub(crate) fn archive_selection_supplier_invalid() -> Error {
    Error::ValidationError("请选择供应商".into())
}

pub(crate) fn authorized_page_task_read_failed() -> Error {
    Error::Internal("此任务不使用附加资格边界读取".into())
}

pub(crate) fn build_job_task_invalid() -> Error {
    Error::ValidationError("任务行数超限".into())
}

pub(crate) fn catalog_export_unsupported() -> Error {
    Error::ValidationError("该目录不支持后台导出".into())
}

pub(crate) const CHECK_HEADERS_INVALID: &str = "报价表缺少表头";
pub(crate) fn code_unavailable() -> Error {
    Error::Internal("报价资料无法编码".into())
}

pub(crate) fn collect_export_export_missing() -> Error {
    Error::Internal("导出行缺少身份".into())
}

pub(crate) fn customer_invalid() -> Error {
    Error::ValidationError("未知的客户往来视图".into())
}

pub(crate) fn data_invalid() -> Error {
    Error::Internal("报价数据格式无效".into())
}

pub(crate) fn data_scope_changed() -> Error {
    Error::ConflictError("数据或授权范围已变化，请重新导出".into())
}

pub(crate) const DATE_INVALID: &str = "日期须为有效的 YYYY-MM-DD";
pub(crate) fn decrypt_private_task_file_failed() -> Error {
    Error::Internal("任务文件读取超时，请重试".into())
}

pub(crate) const DELIVERY_SHEET_PARAMETER_ERROR: &str = "行数超限";
pub(crate) fn export_amount_invalid() -> Error {
    Error::Internal("导出金额或数量格式无效".into())
}

pub(crate) fn export_exceeded() -> Error {
    Error::ValidationError("导出超过十万行，请缩小范围".into())
}

pub(crate) fn export_file_exceeded() -> Error {
    Error::ValidationError("导出文件超过询价可导入的 5 MiB，请减少商品".into())
}

pub(crate) fn export_mode_invalid() -> Error {
    Error::ValidationError("导出模式无效，仅支持对外版或对内版".into())
}

pub(crate) fn export_generate_failed() -> Error {
    Error::Internal("导出摘要生成失败".into())
}

pub(crate) fn export_missing() -> Error {
    Error::Internal("导出列表缺少总数".into())
}

pub(crate) fn export_payment_invalid() -> Error {
    Error::ValidationError("当前筛选没有可导出的待付款任务".into())
}

pub(crate) fn export_payment_unsupported() -> Error {
    Error::Internal("导出包含不支持的付款任务类型".into())
}

pub(crate) fn export_procurement_forbidden() -> Error {
    Error::Forbidden("当前账号无权批量导出待执行采购付款".into())
}

pub(crate) fn export_result_conflict() -> Error {
    Error::ConflictError("导出结果不完整".into())
}

pub(crate) fn export_result_duplicate() -> Error {
    Error::ConflictError("导出结果重复，请重新查询".into())
}

pub(crate) fn export_scope_changed() -> Error {
    Error::ConflictError("导出范围已变化，请重新查询".into())
}

pub(crate) fn export_scope_forbidden() -> Error {
    Error::Forbidden("当前无可导出范围".into())
}

pub(crate) fn export_table_failed() -> Error {
    Error::Internal("导出列表格式错误".into())
}

pub(crate) fn export_task_invalid() -> Error {
    Error::ValidationError("请至少勾选一条待导出任务".into())
}

pub(crate) fn export_task_missing() -> Error {
    Error::Internal("导出任务缺少编号".into())
}

pub(crate) fn export_task_unsupported() -> Error {
    Error::Internal("导出包含不支持的任务类型".into())
}

pub(crate) fn export_work_item_invalid() -> Error {
    Error::ValidationError("工作台导出使用待办列表权限".into())
}

pub(crate) const FILE_DISALLOWED: &str = "报价文件合计不得超过 50 MiB";
pub(crate) fn file_exceeded() -> Error {
    Error::ValidationError("报价表文件包超过 50 MiB，请缩小范围".into())
}

pub(crate) fn file_file_invalid() -> Error {
    Error::ValidationError("文件过大或文件名无效，请缩小处理范围".into())
}

pub(crate) fn file_generate_failed() -> Error {
    Error::Internal("Excel 文件生成失败".into())
}

pub(crate) fn file_handle_missing() -> Error {
    Error::ValidationError("文件处理任务缺少必要资料或填写有误，请返回原业务页面检查后重新提交".into())
}

pub(crate) fn file_invalid() -> Error {
    Error::Internal("文件有效期非法".into())
}

pub(crate) fn file_missing() -> Error {
    Error::Internal("报表文件名缺失".into())
}

pub(crate) fn file_overflow() -> Error {
    Error::Internal("文件大小溢出".into())
}

pub(crate) const FILE_READ_UNREADABLE: &str = "报价文件无法读取，请重新选择原报价表上传";
pub(crate) fn file_task_changed() -> Error {
    Error::ConflictError("文件任务已变化，请重新读取".into())
}

pub(crate) fn file_write_failed() -> Error {
    Error::Internal("文件包写入失败".into())
}

pub(crate) fn generate_failed() -> Error {
    Error::Internal("Excel 生成中断".into())
}

pub(crate) fn generate_product_invalid() -> Error {
    Error::ValidationError("每次生成 1 至 200 条商品".into())
}

pub(crate) fn handle_procurement_invalid() -> Error {
    Error::ValidationError("请在待我处理的采购付款任务队列导出".into())
}

pub(crate) fn handle_result_invalid() -> Error {
    Error::Internal("处理结果格式无效".into())
}

pub(crate) const HEADERS_ITER_ENUMERATE_INVALID: &str = "报价表列已变化，请保留原模板";
pub(crate) fn image_invalid() -> Error {
    Error::ValidationError("图片格式或尺寸无效，请维护商品图片".into())
}

pub(crate) fn import_expired() -> Error {
    Error::ConflictError("导入预览已过期，请重新上传".into())
}

pub(crate) fn import_handle_forbidden() -> Error {
    Error::Forbidden("导入预览和批量处理结果仅供原提交人使用".into())
}

pub(crate) const IMPORT_INVALID: &str = "每次最多导入 1000 条回复";
pub(crate) fn import_task_unsupported() -> Error {
    Error::ValidationError("不支持的导入任务".into())
}

pub(crate) fn inquiry_code_unavailable() -> Error {
    Error::Internal("询价资料无法编码".into())
}

pub(crate) fn inquiry_procurement_changed() -> Error {
    Error::ConflictError("询价或采购任务已变化，请刷新后重试".into())
}

pub(crate) fn inquiry_product_missing() -> Error {
    Error::Internal("询价商品缺失".into())
}

pub(crate) const INQUIRY_REVISION_INVALID: &str = "报价表不属于当前询价、需求版本或反馈轮次";
pub(crate) fn invoicing_changed() -> Error {
    Error::ConflictError("开票申请关联已变化，请重新导出".into())
}

pub(crate) fn invoicing_line_exceeded() -> Error {
    Error::ValidationError("开票申请明细超过十万行，请缩小导出范围".into())
}

pub(crate) fn is_report_kind_failed() -> Error {
    Error::Internal("报表内容缺失".into())
}

pub(crate) fn job_requested_by_actor_conflict() -> Error {
    Error::ConflictError("该操作号已用于其他内容，请核对原任务".into())
}

pub(crate) const MATCH_SUPPLIER_INVALID: &str = "可用供给缺失或存在多个供给，请先手工登记以确定供给关系";
pub(crate) const METADATA_INVALID: &str = "缺少回导信息，请重新生成报价表";
pub(crate) const NOTE_INVALID: &str = "报价备注最多 4000 字；无法供货须填写原因";
pub(crate) fn parse_failed() -> Error {
    Error::Internal("报价解析中断".into())
}

pub(crate) const PARSE_FILE_FILE_MISSING: &str = "文件缺少「报价表」工作表，请使用当前询价导出的原报价表";
pub(crate) fn parse_work_item_ids_task_invalid() -> Error {
    Error::ValidationError("所选任务清单格式无效".into())
}

pub(crate) fn payment_export_invalid() -> Error {
    Error::ValidationError("工作台付款导出使用付款任务权限".into())
}

pub(crate) fn payment_line_exceeded() -> Error {
    Error::ValidationError("付款申请明细超过五万行，请缩小导出范围".into())
}

pub(crate) fn payment_task_changed() -> Error {
    Error::ConflictError("付款申请任务关联已变化，请重新导出".into())
}

pub(crate) fn pool_rows_invalid() -> Error {
    Error::ValidationError("列数超限".into())
}

pub(crate) fn pool_source_product_conflict() -> Error {
    Error::ConflictError("部分勾选商品已失效，请重新选择".into())
}

pub(crate) fn portal_actor_with_forbidden() -> Error {
    Error::Forbidden("门户身份无效".into())
}

pub(crate) fn procurement_task_forbidden() -> Error {
    Error::Forbidden("当前采购任务已失效".into())
}

pub(crate) fn procurement_task_missing() -> Error {
    Error::ValidationError("缺少当前采购任务版本".into())
}

pub(crate) fn product_changed() -> Error {
    Error::ConflictError("所选商品供给已变化，请重新选择".into())
}

pub(crate) fn product_conflict() -> Error {
    Error::ConflictError("商品已不可售，请重新查询".into())
}

pub(crate) const PRODUCT_EXCEEDED: &str = "报价表超过 200 条商品";
pub(crate) fn product_image_conflict() -> Error {
    Error::ConflictError("商品图片已失效，请重新导出".into())
}

pub(crate) fn product_image_conversion_failed() -> Error {
    Error::Internal("商品图片转换中断".into())
}

pub(crate) fn product_image_failed() -> Error {
    Error::Internal("商品图片读取失败，请重试".into())
}

pub(crate) fn product_image_not_found() -> Error {
    Error::NotFound("商品图片不存在，请核对商品资料".into())
}

pub(crate) fn product_image_read_failed() -> Error {
    Error::Internal("商品图片读取超时，请重试".into())
}

pub(crate) fn product_image_unavailable() -> Error {
    Error::ValidationError("商品图片不可用或超过 20 MiB".into())
}

pub(crate) const PRODUCT_INVALID: &str = "商品行标识无效";
pub(crate) const PRODUCT_MISMATCH: &str = "商品行与当前责任需求不匹配";
pub(crate) fn product_missing() -> Error {
    Error::Internal("商品资料缺失".into())
}

pub(crate) fn product_quantity_invalid() -> Error {
    Error::ValidationError("商品数量超限".into())
}

pub(crate) fn product_unit_changed() -> Error {
    Error::ConflictError("商品单位已变化".into())
}

pub(crate) const PRODUCT_UNIT_INVALID: &str = "原商品、单位、需求数量或交付要求已被修改，请保留原需求列";
pub(crate) const PRODUCT_UNIT_UNAVAILABLE: &str = "商品单位资料不可用";
pub(crate) const QUANTITY_DISALLOWED: &str = "可供数量不得超过本行需求数量";
pub(crate) fn quantity_invalid() -> Error {
    Error::ValidationError("配送数量无效".into())
}

pub(crate) fn quantity_overflow() -> Error {
    Error::ValidationError("配送数量溢出".into())
}

pub(crate) const QUANTITY_PRECISION: &str = "数量精度无效";
pub(crate) fn quote_archive_generate_failed() -> Error {
    Error::Internal("报价表生成中断".into())
}

pub(crate) const QUOTE_PREVIEW_DATA_INVALID: &str = "报价数据格式无效";
pub(crate) const QUOTE_PREVIEW_SELECTION_FILE_INVALID: &str = "请选择报价文件";
pub(crate) fn quote_source_procurement_task_forbidden() -> Error {
    Error::Forbidden("采购任务失效".into())
}

pub(crate) fn read_export_disallowed() -> Error {
    Error::Forbidden("当前账号不能读取导出任务".into())
}

pub(crate) fn read_file_unreadable() -> Error {
    Error::ValidationError("无法读取上传文件，请重新选择导入文件".into())
}

pub(crate) fn reader_context_task_input_missing() -> Error {
    Error::NotFound("任务输入缺失".into())
}

pub(crate) fn receipt_command_missing() -> Error {
    Error::Internal("逐行回执缺失，须按原命令恢复".into())
}

pub(crate) fn result_changed() -> Error {
    Error::ConflictError("结果已变化或超过十万行，请缩小范围".into())
}

pub(crate) fn result_code_failed() -> Error {
    Error::Internal("批量结果编码失败".into())
}

pub(crate) fn result_conflict() -> Error {
    Error::ConflictError("没有需要核对的原操作结果".into())
}

pub(crate) fn result_invalid() -> Error {
    Error::Internal("批量结果格式无效".into())
}

pub(crate) fn result_line_missing() -> Error {
    Error::Internal("原批量结果缺少明细".into())
}

pub(crate) fn result_missing() -> Error {
    Error::Internal("原批量结果缺少行身份".into())
}

pub(crate) fn result_task_mismatch() -> Error {
    Error::Internal("待确认结果与原任务明细不一致".into())
}

pub(crate) fn revision_missing() -> Error {
    Error::ValidationError("缺少当前业务版本，请刷新后提交".into())
}

pub(crate) const REVISION_UNSUPPORTED: &str = "报价表版本不支持，请重新生成";
pub(crate) const SELECTION_FILE_INVALID: &str = "每次选择 1 至 20 个文件";
pub(crate) fn selection_handle_invalid() -> Error {
    Error::ValidationError("请选择供给处理行".into())
}

pub(crate) fn selection_product_invalid() -> Error {
    Error::ValidationError("请选择 1 至 2000 个商品".into())
}

pub(crate) fn selection_supplier_invalid() -> Error {
    Error::ValidationError("每次选择 1 至 200 家供应商".into())
}

pub(crate) fn supplier_changed() -> Error {
    Error::ConflictError("所选供应商供给已变化，请重新选择".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("未知的供应商往来视图".into())
}

pub(crate) const SUPPLIER_MISSING: &str = "缺少供应商标识";
pub(crate) fn supply_submission_invalid() -> Error {
    Error::ValidationError("不支持的批量供给操作".into())
}

pub(crate) fn task_code_failed() -> Error {
    Error::Internal("任务内容编码失败".into())
}

pub(crate) fn task_context_corrupt() -> Error {
    Error::Internal("任务私有上下文内容损坏".into())
}

pub(crate) fn task_context_failed() -> Error {
    Error::Internal("任务私有上下文与原输入类型不符".into())
}

pub(crate) fn task_context_unavailable() -> Error {
    Error::Internal("任务上下文无法编码".into())
}

pub(crate) fn task_export_changed() -> Error {
    Error::ConflictError("所选任务中有部分已变化或不在当前可导出范围内，请刷新列表后重新选择".into())
}

pub(crate) fn task_export_invalid() -> Error {
    Error::ValidationError("任务不属于列表导出".into())
}

pub(crate) fn task_failed() -> Error {
    Error::Internal("任务登记授权边界错误".into())
}

pub(crate) fn task_file_corrupt() -> Error {
    Error::Internal("任务文件损坏".into())
}

pub(crate) fn task_file_expired() -> Error {
    Error::Forbidden("任务文件已过期或无权读取，请重新提交".into())
}

pub(crate) fn task_file_failed() -> Error {
    Error::Internal("任务文件保存失败，请查询原任务后重试".into())
}

pub(crate) fn task_file_forbidden() -> Error {
    Error::Forbidden("该任务不是文件处理任务".into())
}

pub(crate) fn task_file_invalid() -> Error {
    Error::Internal("任务文件格式无效".into())
}

pub(crate) fn task_file_not_found() -> Error {
    Error::NotFound("任务文件不存在".into())
}

pub(crate) fn task_file_read_failed() -> Error {
    Error::Internal("任务文件读取失败，请重试".into())
}

pub(crate) fn task_file_save_failed() -> Error {
    Error::Internal("任务文件保存超时，请查询原任务".into())
}

pub(crate) fn task_file_validation_failed() -> Error {
    Error::Internal("任务文件校验失败，请重新提交".into())
}

pub(crate) fn task_forbidden() -> Error {
    Error::Forbidden("此任务仅供管理端使用".into())
}

pub(crate) fn task_input_invalid() -> Error {
    Error::ValidationError("操作号或任务输入无效，单批参数不得超过 75 MiB".into())
}

pub(crate) fn task_input_missing() -> Error {
    Error::Internal("任务输入有效期缺失".into())
}

pub(crate) fn task_input_not_found() -> Error {
    Error::NotFound("任务输入不存在或不可读取".into())
}

pub(crate) fn task_inquiry_invalid() -> Error {
    Error::ValidationError("该任务不是询价导入预览".into())
}

pub(crate) fn task_invalid() -> Error {
    Error::ValidationError("任务内容过大，请缩小处理范围".into())
}

pub(crate) fn task_number_invalid() -> Error {
    Error::ValidationError("所选任务编号无效".into())
}

pub(crate) fn task_parameter_unavailable() -> Error {
    Error::ValidationError("任务参数无法编码".into())
}

pub(crate) fn task_product_missing() -> Error {
    Error::Internal("任务商品缺失".into())
}

pub(crate) fn task_query_invalid() -> Error {
    Error::ValidationError("任务查询条件格式无效".into())
}

pub(crate) fn task_read_failed() -> Error {
    Error::Internal("任务读取授权边界错误".into())
}

pub(crate) fn task_result_corrupt() -> Error {
    Error::Internal("任务结果损坏，请重新提交".into())
}

pub(crate) fn task_result_incomplete() -> Error {
    Error::BusinessLogicError("任务尚未完成或结果已过期，请查询原任务".into())
}

pub(crate) fn task_result_invalid() -> Error {
    Error::Internal("任务结果格式无效".into())
}

pub(crate) fn task_result_mismatch() -> Error {
    Error::Internal("任务结果行数不一致".into())
}

pub(crate) fn task_result_not_found() -> Error {
    Error::NotFound("任务结果不存在".into())
}

pub(crate) fn task_result_unavailable() -> Error {
    Error::Internal("任务结果无法编码".into())
}

pub(crate) fn task_result_unsupported() -> Error {
    Error::ValidationError("该任务不支持批量结果核对".into())
}

pub(crate) fn task_submission_forbidden() -> Error {
    Error::Forbidden("该任务仅供原提交人读取，请返回原业务页重新提交".into())
}

pub(crate) fn task_supplier_forbidden() -> Error {
    Error::Forbidden("此任务仅供供应商门户使用".into())
}

pub(crate) fn task_write_invalid() -> Error {
    Error::ValidationError("门户任务使用会话写入资格".into())
}

pub(crate) const TAX_RATE_DISALLOWED: &str = "税率不得超过 100%";
pub(crate) const UNIT_PRICE_INVALID: &str = "含税单价须为正数";
pub(crate) fn update_product_unsupported() -> Error {
    Error::ValidationError("仅支持批量调价或更新可供情况，批量建档请使用商品导入".into())
}

pub(crate) const WRITE_ROW_PARAMETER_ERROR: &str = "列数超限";
pub(crate) fn xlsx_selection_exceeded() -> Error {
    Error::ValidationError("请选择不超过 5 MiB 的 XLSX 文件".into())
}

pub(crate) const XLSX_SELECTION_INVALID: &str = "请选择 XLSX 文件";

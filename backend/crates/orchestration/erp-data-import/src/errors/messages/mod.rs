//! 按业务能力管理的错误文案。

pub(crate) mod brand_import {
    use crate::Error;

    pub(crate) fn import_disallowed() -> Error {
        Error::ValidationError("导入内容不能超过 5 MiB，请拆分文件后重试".into())
    }

    pub(crate) fn import_forbidden() -> Error {
        Error::Forbidden("当前账号无权导入品牌".into())
    }

    pub(crate) fn import_handle_conflict() -> Error {
        Error::ConflictError("该导入行正在处理或已完成，请勿重复操作".into())
    }

    pub(crate) fn import_line_no_invalid() -> Error {
        Error::Internal("导入行号无效".into())
    }

    pub(crate) fn import_not_found() -> Error {
        Error::NotFound("导入行不存在".into())
    }

    pub(crate) fn read_import_failed() -> Error {
        Error::Internal("读取品牌导入内容超时".into())
    }

    pub(crate) fn read_import_file_failed() -> Error {
        Error::Internal("读取品牌导入源文件失败".into())
    }

    pub(crate) fn save_import_failed() -> Error {
        Error::Internal("保存品牌导入文件失败，请重试".into())
    }

    pub(crate) const CREATOR_PERMISSION_REVOKED: &str =
        "提交人的账号或品牌创建权限已失效，任务已停止；请恢复权限后下载待处理行重新导入";
}

pub(crate) mod contract_import;

pub(crate) mod customer_import {
    use crate::Error;

    pub(crate) fn file_customer_invalid() -> Error {
        Error::ValidationError("每个文件需包含 1–1000 行客户资料".into())
    }

    pub(crate) fn file_name_invalid() -> Error {
        Error::ValidationError("文件名称无效，请调整后重试".into())
    }

    pub(crate) fn import_data_line_no_mismatch() -> Error {
        Error::Internal("导入源数据行号与任务不一致".into())
    }

    pub(crate) fn import_data_mismatch() -> Error {
        Error::Internal("导入源数据与任务不一致".into())
    }

    pub(crate) fn import_exceeded() -> Error {
        Error::ValidationError("导入内容超过 5 MiB，请拆分文件后重试".into())
    }

    pub(crate) fn import_submission_invalid() -> Error {
        Error::ValidationError("导入提交编号无效，请重新选择文件".into())
    }

    pub(crate) fn line_no_invalid() -> Error {
        Error::ValidationError("Excel 行号无效或重复，请重新选择文件".into())
    }

    pub(crate) fn read_customer_failed() -> Error {
        Error::Internal("读取客户导入内容超时".into())
    }

    pub(crate) fn read_customer_import_failed() -> Error {
        Error::Internal("读取客户导入源文件失败".into())
    }

    pub(crate) fn save_customer_failed() -> Error {
        Error::Internal("保存客户导入文件失败，请重试".into())
    }

    pub(crate) fn task_end_conflict() -> Error {
        Error::ConflictError("请等待任务结束后下载结果".into())
    }

    pub(crate) const SOURCE_READ_FAILED: &str = "读取导入文件失败，请使用原文件重新提交";
    pub(crate) const CREATOR_PERMISSION_REVOKED: &str = "提交人或客户建档权限已失效，请恢复权限后处理剩余行";
    pub(crate) const CONTACT_CREATE_DENIED: &str = "缺少新增联系人权限，请授权后重新导入该行";
    pub(crate) const ADDRESS_CREATE_DENIED: &str = "缺少新增地址权限，请授权后重新导入该行";
    pub(crate) const ADDRESS_TYPE_INVALID: &str = "地址类型请填写履约地址、注册地址或经营地址";
}

pub(crate) mod data_transfer;

pub(crate) mod import_apply {
    use crate::Error;

    pub(crate) fn advance_batch_counts_blocked() -> Error {
        Error::BusinessLogicError("失败行计数溢出".into())
    }

    pub(crate) const AFFECTED_ITEMS_BLOCKED: &str = "没有可取消的未应用项";
    pub(crate) fn apply_batch_stage_import_batch_not_found() -> Error {
        Error::NotFound("导入批次不存在".into())
    }

    pub(crate) const BATCH_BLOCKED: &str = "当前批次没有待应用项";
    pub(crate) const BATCH_COMMAND_MISMATCH: &str = "路径批次与执行命令批次不一致";
    pub(crate) const BATCH_FAILED: &str = "批次失败计数与失败行快照不一致";
    pub(crate) fn batch_import_blocked() -> Error {
        Error::BusinessLogicError("当前批次未到导入阶段，请先完成试算与确认".into())
    }

    pub(crate) const BATCH_MISSING: &str = "当前批次缺少有效试算确认";
    pub(crate) const BATCH_RETRY_FAILED: &str = "当前批次没有可重试的失败项";
    pub(crate) const BATCH_SCOPE_BLOCKED: &str = "当前批次不需要确认此范围，请重新选择需要确认的事项";
    pub(crate) const BATCH_SCOPE_CONFLICT: &str = "同一批次、范围与试算版本已用于不同的确认任务";
    pub(crate) const BATCH_TASK_DISALLOWED: &str = "当前批次或后台任务状态不允许取消未应用项";
    pub(crate) const DATA_RESULT_UNSUPPORTED: &str =
        "历史期初数据暂不支持直接应用入账，当前仅可保留试算及责任确认结果，待后续开放后再处理";
    pub(crate) fn ensure_no_missing_apply_rows_import_batch_not_found() -> Error {
        Error::ValidationError("选中的导入行不属于当前批次或已不存在，请刷新批次后重新选择".into())
    }

    pub(crate) fn import_apply_blocked() -> Error {
        Error::BusinessLogicError("成功行计数溢出".into())
    }

    pub(crate) const IMPORT_BATCH_CHANGED: &str = "导入批次版本已变化，请刷新后重试";
    pub(crate) const IMPORT_BATCH_CONFLICT: &str = "导入批次或试算结果已更新，请刷新后按最新结果确认";
    pub(crate) const IMPORT_BATCH_MISMATCH: &str = "导入批次与后台任务关联不一致";
    pub(crate) const IMPORT_BATCH_MISSING: &str = "导入批次后台任务缺失";
    pub(crate) const IMPORT_BATCH_NOT_FOUND: &str = "导入批次不存在";
    pub(crate) fn import_batch_task_missing() -> Error {
        Error::Internal("导入批次后台任务缺失".into())
    }

    pub(crate) const IMPORT_MISSING: &str = "导入确认动作缺少领域决策";
    pub(crate) const IMPORT_NOT_FOUND: &str = "导入确认事实不存在";
    pub(crate) const IMPORT_RECEIPT_BATCH_MISSING: &str = "导入执行回执对应批次缺失";
    pub(crate) const IMPORT_RECEIPT_MISSING: &str = "导入执行回执对应后台任务缺失";
    pub(crate) const IMPORT_RECEIPT_TASK_MISSING: &str = "导入确认回执对应任务缺失";
    pub(crate) const IMPORT_RECORD_MISMATCH: &str = "导入执行记录与当前批次或导入任务不匹配，请刷新后核对";
    pub(crate) const IMPORT_RECORD_WORK_ITEM_MISMATCH: &str =
        "导入确认记录与当前待办或批次状态不一致，请刷新后核对";
    pub(crate) const IMPORT_REVISION_CHANGED: &str = "导入规则版本已变化，请重新试算";
    pub(crate) const IMPORT_ROLE_NOT_REGISTERED: &str = "导入确认责任角色未注册或已停用";
    pub(crate) fn import_start_blocked() -> Error {
        Error::BusinessLogicError("后台导入尚未开始，请先在批次页面启动导入".into())
    }

    pub(crate) const IMPORT_TASK_CHANGED: &str = "导入确认任务或批次版本已变化，请刷新后重试";
    pub(crate) const IMPORT_TASK_MISMATCH: &str = "导入确认任务、责任范围或批次不匹配";
    pub(crate) const IMPORT_TASK_MISSING: &str = "导入确认任务关联缺失";
    pub(crate) const IMPORT_TASK_NOT_FOUND: &str = "导入确认任务不存在";
    pub(crate) const IMPORT_WORK_ITEM_ALREADY_ENDED: &str =
        "该导入确认待办已结束或关闭，请刷新后查看最新状态";
    pub(crate) const IS_TRIAL_CONFIRMED_CONFIRMATIONS_TRIAL_VERSION_BLOCKED: &str =
        "当前试算尚未完成全部必要责任确认";
    pub(crate) const PREPARE_FAILED_IMPORT_RETRY_REQUIRES_ELIGIBLE_STATE: &str =
        "只有失败或部分失败批次可重新准备失败项";
    pub(crate) const REPLAY_CONFIRMATION_STEP_IMPORT_RECEIPT_MISSING: &str = "导入确认回执对应事实缺失";
    pub(crate) const REPLAY_CONFIRMATION_STEP_IMPORT_RECORD_MISMATCH: &str =
        "导入确认记录与当前操作不匹配，请刷新批次详情后核对";
    pub(crate) const REPLAY_EXECUTION_STEP_IMPORT_RECORD_MISMATCH: &str =
        "导入执行记录与当前操作不匹配，请刷新批次详情后核对";
    pub(crate) fn scope_import_missing() -> Error {
        Error::Internal("应用范围缺失已确认存在的导入行".into())
    }

    pub(crate) const START_IMPORT_APPLICATION_REQUIRES_ELIGIBLE_STATE: &str =
        "只有待应用批次与等待执行任务可以提交应用";
    pub(crate) const TASK_FAILED: &str = "后台任务进度计数异常";
    pub(crate) fn task_missing() -> Error {
        Error::Internal("被新试算取代的确认任务缺失".into())
    }

    pub(crate) const VALIDATE_CONFIRMATION_COMPLETION_BATCH_SCOPE_BLOCKED: &str =
        "本批次已不需要确认当前范围，请刷新查看仍需确认的事项";
    pub(crate) const VALIDATE_IMPORT_EXECUTION_TRIAL_IMPORT_REVISION_CHANGED: &str =
        "导入试算版本已变化，请刷新后重试";
    pub(crate) const VALIDATE_TRIAL_SNAPSHOT_IMPORT_REVISION_CHANGED: &str =
        "导入规则版本已变化，请重新试算后再提交";

    pub(crate) const IMPORT_RULE_VERSION_REQUIRED: &str = "导入规则版本不能为空";
}

pub(crate) mod import_job_access {
    use crate::Error;

    pub(crate) fn import_task_changed() -> Error {
        Error::ConflictError("导入任务已变化，请重新下载".into())
    }
}

pub(crate) mod product_import;

pub(crate) mod sales_inquiry_import {
    use crate::Error;

    pub(crate) fn bytes_len_invalid() -> Error {
        Error::ValidationError("工作簿不能为空且不得超过 5 MiB".into())
    }

    pub(crate) fn command_code_unavailable() -> Error {
        Error::Internal("命令身份无法编码".into())
    }

    pub(crate) fn command_command_key_len_invalid() -> Error {
        Error::ValidationError("操作号须为 1 至 128 字符".into())
    }

    pub(crate) fn customer_import_conflict() -> Error {
        Error::ConflictError("同一操作号已用于其他客户的导入".into())
    }

    pub(crate) const DATE_SYSTEM_UNSUPPORTED: &str = "报价表不支持 1904 日期系统，请使用原模板";
    pub(crate) fn import_command_unavailable() -> Error {
        Error::Internal("导入命令无法编码".into())
    }

    pub(crate) fn import_handle_conflict() -> Error {
        Error::ConflictError("该导入预览已被处理，请刷新列表后查看结果".into())
    }

    pub(crate) fn import_not_found_or_unavailable() -> Error {
        Error::NotFound("导入预览不存在或不可用".into())
    }

    pub(crate) const PARSE_INVALID: &str = "工作簿不能为空且不得超过 5 MiB";
    pub(crate) fn parse_task_failed() -> Error {
        Error::Internal("工作簿解析任务失败".into())
    }

    pub(crate) const PRODUCT_DISALLOWED: &str = "商品行及实际填写的配送行每次均不得超过 2000 行";
    pub(crate) fn product_unit_not_found() -> Error {
        Error::ConflictError("商品不存在或不可选用，或当前修订及单位已变化，请重新预览".into())
    }

    pub(crate) const ROWS_ITER_FLAT_MAP_INVALID: &str = "报价表不能包含公式，请先转换为值";
    pub(crate) fn selection_delivery_source_invalid() -> Error {
        Error::ValidationError("请保留选品页的商品名称、SKU 编号、需求数量及隐藏的配送关联列".into())
    }

    pub(crate) fn selection_missing() -> Error {
        Error::ValidationError("选品页第 2 行表头缺失，请使用公司商品池导出文件".into())
    }

    pub(crate) fn selection_product_disallowed() -> Error {
        Error::ValidationError("选品页每次不得超过 2000 个商品，请减少后重新导入".into())
    }

    pub(crate) const SELECTION_PRODUCT_INVALID: &str =
        "只接受选品（或商品清单）、配送需求、填写说明三个工作表";
    pub(crate) const SHEET_HYPERLINKS_INVALID: &str = "报价表不能包含超链接";
    pub(crate) const SHEET_PATHS_SELECTION_PRODUCT_INVALID: &str =
        "须包含选品（或商品清单）、配送需求及填写说明三个工作表";
    pub(crate) const SHEETS_GET_IS_SOME_AND_INVALID: &str = "填写说明含公式，请先转换为值";
    pub(crate) fn spu_sku_invalid() -> Error {
        Error::ValidationError(
            "请保留选品页的商品名称、SKU 编号、SPU 编号、需求数量及隐藏的配送关联列".into(),
        )
    }

    pub(crate) const TEMPLATE_REVISION_MISMATCH: &str =
        "填写说明第 1 行模板版本与工作表不匹配，请使用当前导出文件";
    pub(crate) const XLSX_FILE_INVALID: &str = "报价表须为 1 至 20 MiB 的 XLSX 文件";
    pub(crate) fn xlsx_selection_exceeded() -> Error {
        Error::ValidationError("请选择非空且不超过 5 MiB 的 XLSX 文件".into())
    }

    pub(crate) fn xlsx_selection_invalid() -> Error {
        Error::ValidationError("请选择 .xlsx 客户选品工作簿".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn import_code_failed() -> Error {
        Error::Internal("导入内容编码失败".into())
    }

    pub(crate) fn import_data_corrupt() -> Error {
        Error::Internal("导入源数据损坏".into())
    }

    pub(crate) fn import_data_failed() -> Error {
        Error::Internal("导入源数据不完整".into())
    }

    pub(crate) fn import_data_forbidden() -> Error {
        Error::Forbidden("导入源数据不属于该任务".into())
    }

    pub(crate) fn import_invalid() -> Error {
        Error::ValidationError("导入行数超限".into())
    }

    pub(crate) fn import_task_missing() -> Error {
        Error::Internal("导入任务缺少源数据".into())
    }

    pub(crate) fn import_task_not_found() -> Error {
        Error::NotFound("导入任务不存在".into())
    }

    pub(crate) fn submission_import_conflict() -> Error {
        Error::ConflictError("该提交已用于其他导入内容，请重新选择文件".into())
    }

    pub(crate) fn task_end_conflict() -> Error {
        Error::ConflictError("请等待任务结束后下载待处理行".into())
    }

    pub(crate) fn task_not_found() -> Error {
        Error::NotFound("任务不存在".into())
    }

    pub(crate) const IMPORT_FILE_UNREADABLE: &str = "导入源文件读取失败，请使用原文件重新提交核对";
}

pub(crate) mod supplier_import {
    use crate::Error;

    pub(crate) fn import_disallowed() -> Error {
        Error::ValidationError("导入内容不能超过 10 MiB，请拆分文件后重试".into())
    }

    pub(crate) fn read_supplier_failed() -> Error {
        Error::Internal("读取供应商导入源文件失败".into())
    }

    pub(crate) fn read_supplier_import_failed() -> Error {
        Error::Internal("读取供应商导入源文件超时".into())
    }

    pub(crate) fn save_supplier_failed() -> Error {
        Error::Internal("保存供应商导入文件失败，请重试".into())
    }
}

pub(crate) mod xlsx {
    pub(crate) const ARCHIVE_INVALID: &str = "工作簿过大";
    pub(crate) const ARCHIVE_LEN_INVALID: &str = "工作簿包含过多工作表或内嵌资料，请精简或拆分后上传";
    pub(crate) const CELLS_INVALID: &str = "工作表包含无法定位的行，请将数据复制到新的导入模板";
    pub(crate) const CHECK_ARCHIVE_INVALID: &str = "工作簿内容过多，请拆分后上传";
    pub(crate) const CHECK_ARCHIVE_READ_UNREADABLE: &str =
        "工作簿包含无法读取的内容，请用原模板重新另存后上传";
    pub(crate) const COORDINATE_INVALID: &str = "工作表包含无法定位的列，请将数据复制到新的导入模板";
    pub(crate) const DATA_INVALID: &str = "工作表中同一位置包含多份数据，请将数据复制到新的导入模板";
    pub(crate) const DOCUMENT_INVALID: &str =
        "工作簿内容损坏或包含不支持的内容，请用原模板重新另存为 .xlsx 后上传";
    pub(crate) const FILE_ENCLOSED_NAME_NAME_INVALID: &str =
        "工作簿结构异常，请将数据复制到新的导入模板后上传";
    pub(crate) const FILE_INVALID: &str = "工作簿引用了文件外的内容，请将数据复制到新的导入模板";
    pub(crate) const FILE_SIZE_LIMITS_INVALID: &str = "工作簿内容过多，请删减图片或拆分后上传";
    pub(crate) const WORKSHEET_TEXT_EXCEEDED: &str = "工作簿单元格文本过多，请拆分工作簿后重试";
    pub(crate) const IMAGE_MISSING: &str = "工作簿缺少关联的工作表或图片，请使用原模板重新保存";
    pub(crate) const MERGE_RANGE_INVALID: &str = "工作表中的合并单元格无法识别，请取消合并后重新上传";
    pub(crate) const METADATA_INVALID: &str = "工作表引用无效";
    pub(crate) const NAME_CONTAINS_STARTS_WITH_INVALID: &str = "工作簿不得包含宏或外部链接，请移除后重新上传";
    pub(crate) const NAME_DUPLICATE: &str = "工作表名称重复";
    pub(crate) const NAME_INVALID: &str = "工作表名称无效";
    pub(crate) const NODE_ATTRIBUTE_INVALID: &str = "工作簿不得使用外部引用";
    pub(crate) const OPEN_INVALID: &str = "请上传有效 .xlsx 工作簿";
    pub(crate) const PATHS_INSERT_ID_INVALID: &str = "工作簿关系标识重复";
    pub(crate) const READ_CELL_READ_UNREADABLE: &str = "工作表中的文字无法读取，请用原模板重新另存后上传";
    pub(crate) const READ_UNREADABLE: &str = "工作簿中的文字无法读取，请用原模板重新另存为 .xlsx 后上传";
    pub(crate) const RELATIONSHIPS_INVALID: &str = "工作簿关系标识缺失";
    pub(crate) const ROWS_INVALID: &str = "工作表包含无法定位的单元格，请将数据复制到新的导入模板";
    pub(crate) const ROWS_READ_UNREADABLE: &str = "工作表无法读取，请用原模板重新另存为 .xlsx 后上传";
    pub(crate) const SCOPE_TEMPLATE_EXCEEDED: &str = "工作表行列范围超过模板限制";
    pub(crate) const SHEET_PATHS_INVALID: &str = "工作簿缺少工作表内容，请使用原模板重新保存";
    pub(crate) const TARGET_CONTAINS_INVALID: &str = "工作簿引用了不安全的内容，请将数据复制到新的导入模板";
    pub(crate) const U64_TRY_FROM_BYTES_INVALID: &str = "工作簿单个工作表或内嵌资料过大，请拆分文件后上传";
    pub(crate) const XML_INVALID: &str = "工作簿缺少必要内容，请用原模板重新另存为 .xlsx 后上传";
    pub(crate) const XML_READ_UNREADABLE: &str = "工作簿无法读取，请用表格软件重新另存为 .xlsx 后上传";
}

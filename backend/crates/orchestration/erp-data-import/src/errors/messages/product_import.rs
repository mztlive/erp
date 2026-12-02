use crate::Error;

pub(crate) const IMPORT_FAILED_CODE: &str = "import_failed";
pub(crate) const MANIFEST_ROW_MISSING_CODE: &str = "manifest_missing";
pub(crate) const ROW_MEDIA_UNAVAILABLE_CODE: &str = "media_unavailable";

pub(crate) const MANIFEST_ROW_MISSING: &str = "行数据缺失，请重新提交导入";
pub(crate) const ROW_IMPORT_FORBIDDEN: &str = "当前账号不能导入这行商品，请由有权限的同事核对";
pub(crate) const ROW_IMPORT_OUTCOME_UNAVAILABLE: &str =
    "这行商品的处理结果暂时无法读取，请先核对商品列表，不要重复导入";
pub(crate) const ROW_IMPORT_FAILED: &str =
    "这行商品未能完成处理，请先核对商品列表；如仍无法确认，请联系管理员";
pub(crate) const ROW_VALIDATION_FAILED: &str = "这行商品未能完成字段校验，请联系管理员核对";

pub(crate) const ROW_PRODUCT_ALREADY_EXISTS: &str = "商品已存在，本行未重复写入";
pub(crate) const ROW_PRODUCT_EDIT_IN_PROGRESS: &str = "商品正在被他人修改，本行未写入";
pub(crate) const ROW_SUPPLY_ALREADY_EXISTS: &str = "供应商供给已存在，原成本价及可供数量保持不变";

pub(crate) fn row_barcode_used_by_product(barcode: &str) -> String {
    format!("条码 {barcode} 已被其他商品使用，本行未写入")
}

pub(crate) fn row_barcode_used_by_sku(barcode: &str) -> String {
    format!("条码 {barcode} 已被其他 SKU 使用，本行未写入")
}

pub(crate) fn row_media_failure(row_number: u32) -> String {
    format!("第 {row_number} 行图片未能保存，请检查图片后重新上传；如仍失败，请联系管理员")
}

pub(crate) const DECODE_ROW_MANIFEST_FAILED: &str = "行清单损坏";
pub(crate) fn direct_object_key_invalid() -> Error {
    Error::ValidationError("本次上传已失效，请重新选择商品报价表".into())
}

pub(crate) fn file_import_invalid() -> Error {
    Error::ValidationError("当前文件不属于本次导入，请重新上传商品报价表".into())
}

pub(crate) fn file_mismatch() -> Error {
    Error::ValidationError("文件大小与申报不一致，请重新上传".into())
}

pub(crate) fn file_not_found() -> Error {
    Error::ValidationError("直传文件不存在或已过期，请重新上传".into())
}

pub(crate) fn file_unavailable() -> Error {
    Error::ValidationError("本次文件上传进度无法继续，请重新选择报价表上传".into())
}

pub(crate) fn import_data_invalid() -> Error {
    Error::Internal("导入源数据的模板列数无效".into())
}

pub(crate) fn import_file_disallowed() -> Error {
    Error::ValidationError("导入文件不能超过 700 MiB，请压缩或拆分后重试".into())
}

pub(crate) fn import_file_not_found() -> Error {
    Error::NotFound("导入源文件不存在".into())
}

pub(crate) const IMPORT_INVALID: &str = "每次导入最多 1000 行，请将商品分成多个文件后上传";
pub(crate) fn import_record_unavailable() -> Error {
    Error::ConflictError("该导入已有供给登记记录，但原供给已不可用，请核对后重试".into())
}

pub(crate) fn import_single_row_name_required() -> Error {
    Error::ValidationError("产品名称不能为空".into())
}

pub(crate) const IMPORT_TASK_CONFLICT: &str = "导入任务正在登记中，请刷新任务列表并核对是否已提交";
pub(crate) fn import_task_failed() -> Error {
    Error::Internal("导入任务明细不完整".into())
}

pub(crate) fn import_task_invalid() -> Error {
    Error::Internal("导入任务行数无效".into())
}

pub(crate) fn import_task_missing() -> Error {
    Error::BusinessLogicError("导入任务缺少源文件".into())
}

pub(crate) const IMPORT_TASK_NOT_FOUND: &str = "导入任务不存在";
pub(crate) fn input_bytes_serialization_failed() -> Error {
    Error::Internal("行清单序列化失败".into())
}

pub(crate) const IS_IMPORT_BLANK_CATEGORY_NAME_INVALID: &str = "产品类别不能为空";
pub(crate) fn is_xlsx_invalid() -> Error {
    Error::ValidationError("请上传 .xlsx 产品报价表".into())
}

pub(crate) fn maintenance_unit_blocked() -> Error {
    Error::BusinessLogicError("请先维护计量单位「件」后再导入商品".into())
}

pub(crate) const NAME_REQUIRED: &str = "产品名称不能为空";
pub(crate) const PARSE_IMPORT_FAILED: &str = "解析导入文件失败";
pub(crate) fn parse_import_file_failed() -> Error {
    Error::Internal("解析导入文件失败".into())
}

pub(crate) const PARSE_PRODUCT_QUOTE_XLSX_INVALID: &str = "未找到「对内」工作表，请使用原产品报价表模板";
pub(crate) fn product_disallowed() -> Error {
    Error::BusinessLogicError("该分类不允许录入实物商品，请在报价表中改用可登记实物商品的分类".into())
}

pub(crate) const PRODUCT_IMPORT_INVALID: &str =
    "请使用包含代发价（含税）、集采价（含税）和集采起订量的 19 列商品与供给导入模板";
pub(crate) fn product_missing() -> Error {
    Error::BusinessLogicError("商品缺少当前资料，无法补图".into())
}

pub(crate) fn product_not_found() -> Error {
    Error::NotFound("商品不存在".into())
}

pub(crate) fn product_specification_changed() -> Error {
    Error::ConflictError("商品规格已变化，无法建立供给，请重新导入".into())
}

pub(crate) fn product_specification_unavailable() -> Error {
    Error::BusinessLogicError("无法识别这行商品规格，请核对报价表中的规格名称和选项".into())
}

pub(crate) fn product_specification_unreadable() -> Error {
    Error::BusinessLogicError("已有商品的规格资料无法读取，请先在商品档案中核对规格".into())
}

pub(crate) fn product_unit_blocked() -> Error {
    Error::BusinessLogicError("商品没有可继承的计量单位".into())
}

pub(crate) fn read_brand_after_conflict_conflict() -> Error {
    Error::ConflictError("品牌已存在，请刷新后重试".into())
}

pub(crate) fn read_category_after_conflict_conflict() -> Error {
    Error::ConflictError("分类已存在，请刷新后重试".into())
}

pub(crate) fn read_import_failed() -> Error {
    Error::Internal("读取导入图片失败".into())
}

pub(crate) fn read_unreadable() -> Error {
    Error::ValidationError("无法读取此工作簿，请用报价表模板重新另存为 .xlsx 后上传".into())
}

pub(crate) const REQUEST_ID_LEN_CHARS_INVALID: &str = "本次上传已失效，请重新选择商品报价表";
pub(crate) const REVISION_MISMATCH: &str = "行清单版本不一致";
pub(crate) fn selection_file_invalid() -> Error {
    Error::ValidationError("请选择产品报价表文件".into())
}

pub(crate) const SERIALIZATION_FAILED: &str = "行清单序列化失败";
pub(crate) fn sku_product_blocked() -> Error {
    Error::BusinessLogicError("商品没有可补图的 SKU".into())
}

pub(crate) fn sku_product_missing() -> Error {
    Error::BusinessLogicError("商品缺少当前资料，无法新增 SKU".into())
}

pub(crate) const SKU_SPECIFICATION_INVALID: &str = "产品规格与条码对应不同 SKU，请核对后重新导入";
pub(crate) fn sku_supplier_conflict() -> Error {
    Error::ConflictError("供应商订货编码已关联其他 SKU，请核对后重新导入".into())
}

pub(crate) const SUBMISSION_IMPORT_CONFLICT: &str = "本次提交已用于另一份导入，请刷新任务列表并核对原任务";
pub(crate) fn task_end_conflict() -> Error {
    Error::ConflictError("请等待任务结束后下载导入结果".into())
}

pub(crate) fn task_product_forbidden() -> Error {
    Error::Forbidden("仅任务发起人可下载商品导入行".into())
}

pub(crate) const TEMPLATE_IMPORT_INVALID: &str = "模板没有可导入的数据行，请按列填写商品资料后重新上传";
pub(crate) fn upload_id_trim_invalid() -> Error {
    Error::ValidationError("本次上传会话已失效，请重新选择报价表上传".into())
}

pub(crate) const XLSX_FILE_EXCEEDED: &str = "请上传大小不超过 700 MiB 的产品报价表 .xlsx 文件";

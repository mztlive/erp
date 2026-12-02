use super::{Error, UploadError};

impl Error {
    pub(crate) fn invalid_multipart() -> Self {
        UploadError::InvalidFormData.into()
    }

    pub(crate) fn import_operation_number_read_failed() -> Self {
        Self::BadRequest("导入操作序号读取失败，请刷新页面后重试".into())
    }

    pub(crate) fn product_workbook_missing() -> Self {
        Self::BadRequest("请选择产品报价表文件".into())
    }

    pub(crate) fn product_workbook_too_large() -> Self {
        Self::BadRequest("导入文件不能超过 700 MB".into())
    }

    pub(crate) fn product_workbook_requires_xlsx() -> Self {
        Self::BadRequest("请上传 .xlsx 产品报价表".into())
    }

    pub(crate) fn invalid_excel_workbook() -> Self {
        Self::BadRequest("文件不是有效的 Excel 工作簿".into())
    }

    pub(crate) fn contract_recognition_interrupted() -> Self {
        Self::Internal("合同识别任务中断，请稍后查看原任务".into())
    }

    pub(crate) fn contract_requires_pdf() -> Self {
        Self::BadRequest("合同仅支持 PDF".into())
    }

    pub(crate) fn multiple_contract_files() -> Self {
        Self::BadRequest("每次导入仅支持上传一份合同文件".into())
    }

    pub(crate) fn contract_import_command_read_failed() -> Self {
        Self::BadRequest("导入信息读取失败，请重试".into())
    }

    pub(crate) fn contract_import_command_too_long() -> Self {
        Self::BadRequest("导入信息过长，请精简后重试".into())
    }

    pub(crate) fn contract_import_command_missing() -> Self {
        Self::BadRequest("缺少导入信息，请刷新页面后重试".into())
    }

    pub(crate) fn invalid_contract_import_command() -> Self {
        Self::BadRequest("导入信息无效，不允许手填合同业务字段".into())
    }

    pub(crate) fn manual_recognition_fields() -> Self {
        Self::BadRequest("识别请求不接受手填字段".into())
    }

    pub(crate) fn contract_file_read_failed() -> Self {
        Self::Internal("合同文件读取失败".into())
    }

    pub(crate) fn contract_pdf_missing() -> Self {
        Self::BadRequest("缺少合同 PDF 文件，请选择后上传".into())
    }

    pub(crate) fn first_field_must_be_contract_file() -> Self {
        Self::BadRequest("首个字段必须是合同文件，不接受手填信息".into())
    }

    pub(crate) fn contract_file_name_missing() -> Self {
        Self::BadRequest("缺少文件名".into())
    }

    pub(crate) fn contract_file_type_missing() -> Self {
        Self::BadRequest("缺少文件类型".into())
    }

    pub(crate) fn contract_upload_read_failed() -> Self {
        Self::BadRequest("合同读取失败".into())
    }

    pub(crate) fn contract_file_too_large() -> Self {
        Self::BadRequest("合同文件过大".into())
    }

    pub(crate) fn contract_requires_recognition() -> Self {
        Self::BadRequest("合同必须通过 PDF 自动识别导入，不接受手填归档".into())
    }

    pub(crate) fn contract_revision_requires_recognition() -> Self {
        Self::BadRequest("合同新版本必须通过 PDF 自动识别导入".into())
    }

    pub(crate) fn contract_number_invalid_for_download() -> Self {
        Self::Internal("合同编号无法下载".into())
    }

    pub(crate) fn contract_template_storage_failed() -> Self {
        Self::Internal("合同模板文件读取或保存失败，请重试".into())
    }

    pub(crate) fn invalid_inquiry_version() -> Self {
        Self::BadRequest("请提供有效的询价版本".into())
    }

    pub(crate) fn inquiry_workbook_missing() -> Self {
        Self::BadRequest("请上传 Excel 工作簿".into())
    }

    pub(crate) fn invalid_versioned_inquiry_upload() -> Self {
        Self::BadRequest("导入只接受一个工作簿和一个询价版本".into())
    }

    pub(crate) fn inquiry_version_missing() -> Self {
        Self::BadRequest("请提供询价版本".into())
    }

    pub(crate) fn inquiry_upload_too_large() -> Self {
        Self::BadRequest("导入文件或字段超过大小限制，工作簿最多 5 MiB".into())
    }

    pub(crate) fn empty_inquiry_upload() -> Self {
        Self::BadRequest("导入文件或字段不能为空".into())
    }

    pub(crate) fn inquiry_workbook_requires_xlsx() -> Self {
        Self::BadRequest("请上传 .xlsx 格式的 Excel 工作簿".into())
    }

    pub(crate) fn inquiry_upload_read_failed() -> Self {
        Self::BadRequest("上传内容无法读取，请重新选择工作簿".into())
    }

    pub(crate) fn invalid_inquiry_creation_upload() -> Self {
        Self::BadRequest("只接受一个客户和一个工作簿".into())
    }

    pub(crate) fn inquiry_customer_missing() -> Self {
        Self::BadRequest("请选择客户".into())
    }

    pub(crate) fn invalid_inquiry_customer() -> Self {
        Self::BadRequest("请选择有效客户".into())
    }
}

impl Error {
    pub(crate) fn invalid_template_upload_form() -> Self {
        Self::BadRequest("上传表单无效".into())
    }

    pub(crate) fn template_metadata_read_failed() -> Self {
        Self::BadRequest("模板资料读取失败".into())
    }

    pub(crate) fn template_metadata_too_long() -> Self {
        Self::BadRequest("模板资料过长".into())
    }

    pub(crate) fn invalid_template_metadata() -> Self {
        Self::BadRequest("模板资料格式无效".into())
    }

    pub(crate) fn template_file_name_missing() -> Self {
        Self::BadRequest("缺少模板文件名".into())
    }

    pub(crate) fn template_file_read_failed() -> Self {
        Self::BadRequest("Word 模板读取失败".into())
    }

    pub(crate) fn template_file_too_large() -> Self {
        Self::BadRequest("Word 模板不能超过 20 MB".into())
    }

    pub(crate) fn unexpected_template_upload_field() -> Self {
        Self::BadRequest("模板上传仅允许一份 DOCX 和一份模板资料".into())
    }

    pub(crate) fn template_metadata_missing() -> Self {
        Self::BadRequest("缺少模板资料".into())
    }

    pub(crate) fn template_file_missing() -> Self {
        Self::BadRequest("请选择 Word 模板".into())
    }

    pub(crate) fn template_requires_docx() -> Self {
        Self::BadRequest("合同模板只支持 Word（DOCX），请另存为 DOCX 后上传".into())
    }
}

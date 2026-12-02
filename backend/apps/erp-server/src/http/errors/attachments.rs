use super::Error;

/// Multipart 上传解析或校验错误。
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum UploadError {
    #[error("上传文件名无效，请重命名后重试")]
    InvalidFilename,

    #[error("上传内容格式无效，请重新选择文件上传")]
    InvalidFormData,

    #[error("上传文件读取失败，请重新选择文件上传")]
    ReadFailed,

    #[error("上传文件大小不能超过 5 MiB")]
    FileTooLarge,

    #[error("仅支持 JPG、PNG、WebP 或 GIF 图片格式，请重新选择")]
    UnsupportedExtension,

    #[error("图片格式不受支持，请上传 JPG、PNG、WebP 或 GIF 图片")]
    UnsupportedMime,

    #[error("文件后缀与图片类型不一致，请确认文件未损坏后重试")]
    ExtensionMimeMismatch,

    #[error("文件内容不是受支持的图片格式，请重新选择")]
    UnsupportedImageContent,

    #[error("文件实际内容与图片格式不一致，请重新选择正确图片")]
    ImageContentMismatch,
}

impl From<UploadError> for Error {
    // 将 HTTP 上传解析或文件校验失败包装成客户端可修正的 400。
    fn from(error: UploadError) -> Self {
        Self::BadRequest(error.to_string())
    }
}

impl Error {
    pub(crate) fn preview_requires_download() -> Self {
        Self::Unprocessable("当前文件类型不支持在线预览，请下载查看".into())
    }

    pub(crate) fn approval_attachment_read_failed() -> Self {
        Self::Internal("附件读取失败，请稍后重试".into())
    }

    pub(crate) fn invalid_attachment_type() -> Self {
        Self::Unprocessable("附件类型无效".into())
    }

    pub(crate) fn uploaded_file_read_failed() -> Self {
        Self::BadRequest("上传文件读取失败".into())
    }

    pub(crate) fn unsupported_preview_type() -> Self {
        Self::Unprocessable("当前文件类型不支持在线预览".into())
    }

    pub(crate) fn object_storage_operation_failed() -> Self {
        Self::Internal("Object storage operation failed".into())
    }

    pub(crate) fn extra_cost_evidence_missing() -> Self {
        Self::BadRequest("请上传一个费用凭证文件".into())
    }

    pub(crate) fn invalid_expense_evidence_reference() -> Self {
        Self::BadRequest("费用凭证临时引用无效".into())
    }

    pub(crate) fn unsupported_expense_evidence_type() -> Self {
        Self::BadRequest("费用凭证仅支持 JPG、PNG、WebP 图片或 PDF".into())
    }

    pub(crate) fn unsafe_file_preview() -> Self {
        Self::Unprocessable("文件未通过安全检查，不能预览".into())
    }

    pub(crate) fn attachment_identifier_missing() -> Self {
        Self::BadRequest("上传文件缺少标识，请重新上传后再提交".into())
    }

    pub(crate) fn too_many_attachments() -> Self {
        Self::BadRequest("单次业务提交最多上传 32 个文件".into())
    }

    pub(crate) fn unrecognized_upload_type() -> Self {
        Self::BadRequest("无法识别文件类型，请重新选择文件后上传".into())
    }

    pub(crate) fn attachment_exceeds_five_mib() -> Self {
        UploadError::FileTooLarge.into()
    }

    pub(crate) fn duplicate_upload_command() -> Self {
        Self::BadRequest("提交的操作指令重复，请刷新后重试".into())
    }

    pub(crate) fn upload_command_read_failed() -> Self {
        Self::BadRequest("操作信息读取失败，请重试".into())
    }

    pub(crate) fn invalid_upload_command() -> Self {
        Self::BadRequest("操作信息格式无效，请刷新页面后重试".into())
    }

    pub(crate) fn upload_command_missing() -> Self {
        Self::BadRequest("缺少操作信息，请刷新页面后重试".into())
    }

    pub(crate) fn upload_size_limit(max_mib: usize) -> Self {
        Self::BadRequest(format!("上传文件大小不能超过 {max_mib} MiB"))
    }

    pub(crate) fn uploaded_file_missing() -> Self {
        Self::BadRequest("未上传文件".into())
    }

    pub(crate) fn upload_size_out_of_range() -> Self {
        Self::BadRequest("上传文件大小超出支持范围".into())
    }

    pub(crate) fn empty_upload() -> Self {
        Self::BadRequest("上传文件不能为空".into())
    }

    pub(crate) fn attachment_extension_missing() -> Self {
        Self::BadRequest("附件缺少文件后缀，请重新选择支持的文件".into())
    }

    pub(crate) fn unsupported_attachment_type() -> Self {
        Self::BadRequest("附件格式不受支持，请上传允许的图片或 PDF 文件".into())
    }

    pub(crate) fn attachment_extension_type_mismatch() -> Self {
        Self::BadRequest("附件后缀与文件类型不一致，请确认文件正确后重新上传".into())
    }

    pub(crate) fn attachment_content_type_mismatch() -> Self {
        Self::BadRequest("附件实际内容与文件格式不一致，请确认文件未损坏后重新上传".into())
    }

    pub(crate) fn invalid_attachment_confidentiality() -> Self {
        Self::BadRequest("附件保密级别设置无效，请重新选择".into())
    }

    pub(crate) fn invalid_attachment_retention() -> Self {
        Self::BadRequest("附件保存期限设置无效，请重新选择".into())
    }

    pub(crate) fn invalid_attachment_expiration() -> Self {
        Self::BadRequest("附件到期时间格式无效，请重新设置".into())
    }

    pub(crate) fn invalid_attachment_purpose() -> Self {
        Self::BadRequest("附件用途设置无效，请重新选择".into())
    }

    pub(crate) fn asset_read_failed() -> Self {
        Self::Internal("文件读取失败，请重试".into())
    }

    pub(crate) fn invalid_asset_content_size() -> Self {
        Self::Conflict("文件内容大小异常".into())
    }

    pub(crate) fn asset_content_changed() -> Self {
        Self::Conflict("文件内容已变化，请联系经办人核对".into())
    }

    pub(crate) fn downloadable_asset_changed() -> Self {
        Self::Conflict("文件已变化，请刷新后重新下载".into())
    }

    pub(crate) fn asset_not_downloadable() -> Self {
        Self::Unprocessable("当前文件不可下载，请联系经办人核对".into())
    }

    pub(crate) fn invalid_asset_content_type() -> Self {
        Self::Internal("文件类型无效".into())
    }

    pub(crate) fn acceptance_evidence_missing() -> Self {
        Self::NotFound("这份签收记录尚未上传凭证".into())
    }

    pub(crate) fn acceptance_evidence_changed() -> Self {
        Self::Conflict("签收单凭证已变化，请刷新后重新下载".into())
    }

    pub(crate) fn evidence_command_mismatch() -> Self {
        Self::BadRequest("现场图片凭证与确认命令不匹配".into())
    }

    pub(crate) fn invalid_evidence_reference() -> Self {
        Self::BadRequest("现场图片凭证临时引用无效".into())
    }

    pub(crate) fn unsupported_onsite_evidence_type() -> Self {
        Self::BadRequest("现场凭证仅支持 JPG、PNG 或 WebP 图片".into())
    }

    pub(crate) fn unsupported_bank_receipt_preview() -> Self {
        Self::Unprocessable("当前银行回单类型不支持在线预览".into())
    }

    pub(crate) fn bank_receipt_not_previewable() -> Self {
        Self::Unprocessable("银行回单不可预览，请联系管理员".into())
    }

    pub(crate) fn bank_receipt_command_mismatch() -> Self {
        Self::BadRequest("银行回单图片与付款命令不匹配".into())
    }

    pub(crate) fn invalid_bank_receipt_reference() -> Self {
        Self::BadRequest("银行回单图片临时引用无效".into())
    }

    pub(crate) fn unsupported_bank_receipt_type() -> Self {
        Self::BadRequest("银行回单仅支持 JPG、PNG 或 WebP 图片".into())
    }

    pub(crate) fn expense_evidence_missing() -> Self {
        Self::BadRequest("请上传一个费用发生凭证文件".into())
    }

    pub(crate) fn purchase_sales_material_changed() -> Self {
        Self::Conflict("采购关联销售资料已变化，请刷新后重试".into())
    }

    pub(crate) fn frozen_purchase_sales_file_changed() -> Self {
        Self::Conflict("采购关联销售文件已变化，请联系经办人核对".into())
    }

    pub(crate) fn payment_request_material_task_mismatch() -> Self {
        Self::BadRequest("付款申请与当前材料任务不一致".into())
    }

    pub(crate) fn payment_attachment_version_changed() -> Self {
        Self::Conflict("付款申请附件版本已变化，请联系经办人".into())
    }

    pub(crate) fn payment_material_eligibility_changed() -> Self {
        Self::Conflict("付款申请材料资格已变化，请刷新".into())
    }

    pub(crate) fn historical_material_requires_separate_read() -> Self {
        Self::BadRequest("任务材料与历史提交材料须分别读取".into())
    }

    pub(crate) fn sales_order_evidence_changed() -> Self {
        Self::Conflict("销售单或凭证关联已变化，请刷新后重试".into())
    }

    pub(crate) fn invalid_portal_pdf() -> Self {
        Self::BadRequest("PDF 资料须为完整静态文件；加密、主动内容、嵌入附件或无法检查的格式不予接收".into())
    }

    pub(crate) fn image_download_source_required() -> Self {
        Self::BadRequest("请通过对应申请或商品下载图片".into())
    }

    pub(crate) fn portal_upload_file_missing() -> Self {
        Self::BadRequest("未上传文件，请选择图片或 PDF 资料".into())
    }

    pub(crate) fn product_image_source_changed() -> Self {
        Self::Conflict("商品图片来源已变化，请刷新后重新下载".into())
    }

    pub(crate) fn portal_asset_save_failed() -> Self {
        Self::Internal("文件保存失败，请重试".into())
    }

    pub(crate) fn portal_asset_check_failed() -> Self {
        Self::Internal("文件检查失败，请重新选择文件".into())
    }

    pub(crate) fn invalid_portal_image() -> Self {
        Self::BadRequest("图片内容损坏或尺寸过大，请重新选择图片".into())
    }

    pub(crate) fn unsupported_portal_image_format() -> Self {
        Self::BadRequest("请选择 JPEG、PNG 或 WebP 图片".into())
    }

    pub(crate) fn invalid_portal_asset_size() -> Self {
        Self::BadRequest("文件大小无效，请重新选择".into())
    }

    pub(crate) fn object_storage_url_failed() -> Self {
        Self::Internal("Object storage URL generation failed".into())
    }

    pub(crate) fn invalid_portal_asset() -> Self {
        Self::BadRequest("文件须为 5 MiB 内的有效图片或 PDF".into())
    }

    pub(crate) fn portal_pdf_extension_mismatch() -> Self {
        Self::BadRequest("PDF 文件后缀与实际内容不一致，请上传有效的 PDF 文件".into())
    }
}

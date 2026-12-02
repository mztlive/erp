use aliyun_ocr::Error as OcrError;
use erp_contract::entity::recognition::ImportFailure;

pub(crate) fn ocr_render_failed() -> ImportFailure {
    ImportFailure::new("OCR_RENDER_FAILED", "页面图片无法完整解码，请检查 PDF 后重试")
}

pub(crate) fn ocr_pdf_size() -> ImportFailure {
    ImportFailure::new("OCR_PDF_SIZE", "合同 PDF 不能超过 20 MB，请压缩后重新上传完整合同")
}

pub(crate) fn page_coverage() -> ImportFailure {
    ImportFailure::new("PAGE_COVERAGE", "合同页数不一致，请重新上传完整文件")
}

pub(crate) fn page_image_failed() -> ImportFailure {
    ImportFailure::new("OCR_RENDER_FAILED", "页面图片处理失败，请重试")
}

pub(crate) fn recognition_failed() -> ImportFailure {
    ImportFailure::new("PAGE_COVERAGE", "合同识别支持 1 至 200 页，请调整页数后重新上传")
}

pub(crate) fn page_unreadable() -> ImportFailure {
    ImportFailure::new("PAGE_UNREADABLE", "页面未识别到完整文字，不能确认空白页，请上传清晰的合同")
}

pub(crate) fn ocr_version_changed() -> ImportFailure {
    ImportFailure::new("OCR_VERSION_CHANGED", "本次未能用同一方式识别整份合同，请重新识别完整文件")
}

pub(crate) fn ocr_render_timeout() -> ImportFailure {
    ImportFailure::new("OCR_RENDER_TIMEOUT", "合同页面无法及时读取，请用清晰、体积较小的 PDF 重新上传")
}

pub(crate) fn ocr_render_unavailable() -> ImportFailure {
    ImportFailure::new("OCR_RENDER_UNAVAILABLE", "合同页面读取服务暂不可用，请联系管理员")
}

pub(crate) fn ocr_image_size() -> ImportFailure {
    ImportFailure::new("OCR_IMAGE_SIZE", "合同页面为空或图片过大，请检查扫描件并压缩后重新上传")
}

pub(crate) fn contract_page_unreadable() -> ImportFailure {
    ImportFailure::new("OCR_RENDER_FAILED", "合同页面无法读取，请确认 PDF 可正常打开后重新上传")
}

pub(crate) fn provider_error(error: OcrError) -> ImportFailure {
    let (code, message) = match error {
        OcrError::Configuration => {
            ("OCR_CONFIG_INVALID", "合同文字识别尚未配置完成，请联系管理员核对服务设置")
        },
        OcrError::Authorization => ("OCR_UNAUTHORIZED", "合同文字识别服务未授权，请联系管理员核对授权"),
        OcrError::Throttled => ("OCR_THROTTLED", "当前等待识别的合同较多，请稍后重新识别"),
        OcrError::Timeout => ("OCR_TIMEOUT", "未能在规定时间内识别合同文字，请稍后重新识别"),
        OcrError::Transport | OcrError::Unavailable => {
            ("OCR_UNAVAILABLE", "合同文字识别服务暂不可用，请稍后重新识别")
        },
        OcrError::ImageSize => ("OCR_IMAGE_SIZE", "合同页面图片超过 10 MB，请调整扫描文件"),
        OcrError::Rejected => {
            ("OCR_REJECTED", "合同文字识别服务未接受该文件，请确认文件清晰完整；如仍失败，请联系管理员")
        },
        OcrError::InvalidResponse | OcrError::ResponseSize => {
            ("OCR_INVALID_RESPONSE", "未取得可用的合同文字识别结果，请联系管理员核对识别服务")
        },
    };
    ImportFailure::new(code, message)
}

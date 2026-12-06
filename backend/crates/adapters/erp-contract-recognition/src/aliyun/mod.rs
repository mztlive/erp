//! 阿里云图片 OCR 到合同逐页 OCR Port 的组合层适配。
mod image;
mod render;

use std::future::Future;
use std::path::PathBuf;

#[cfg(test)]
use aliyun_ocr::Error as OcrError;
use aliyun_ocr::{Client, Credentials};
use async_trait::async_trait;
use erp_contract::entity::recognition::{ImportFailure, OcrDocument, OcrPage, pdf_page_count};
use erp_contract::ports::recognition::ContractOcr;
use render::PdfFile;

type Result<T> = std::result::Result<T, ImportFailure>;

/// 逐页转图并调用阿里云；原 PDF、供应商响应及凭据均不得输出日志。
pub struct AliyunContractOcr {
    credentials: Credentials,
    pdftoppm_path: PathBuf,
    #[cfg(feature = "test-support")]
    loopback_port: Option<u16>,
}
impl AliyunContractOcr {
    /// 应用从当前 SafeConfig 快照取出阿里云凭据与 Poppler 路径，用于装配合同逐页识别。
    /// 这里仅保存配置；HTTP 客户端在识别任务中创建，配置或运行环境有问题也在任务执行时报告。
    pub fn new(credentials: Credentials, pdftoppm_path: PathBuf) -> Self {
        Self {
            credentials,
            pdftoppm_path,
            #[cfg(feature = "test-support")]
            loopback_port: None,
        }
    }

    /// Route only the provider call to a loopback fixture during integration tests.
    #[cfg(feature = "test-support")]
    pub fn with_loopback_test_endpoint(mut self, port: u16) -> Self {
        self.loopback_port = Some(port);
        self
    }

    fn client(&self) -> aliyun_ocr::Result<Client> {
        #[cfg(feature = "test-support")]
        if let Some(port) = self.loopback_port {
            return Client::for_loopback_test(self.credentials.clone(), port);
        }
        Client::new(self.credentials.clone())
    }
}

#[async_trait]
impl ContractOcr for AliyunContractOcr {
    async fn recognize(&self, pdf: &[u8], page_count: u32) -> Result<OcrDocument> {
        if pdf.len() > 20 * 1024 * 1024 {
            return Err(crate::errors::ocr::ocr_pdf_size());
        }
        // 独立验证，防止适配器被其他调用方传入截断页数。
        if pdf_page_count(pdf)? != page_count {
            return Err(crate::errors::ocr::page_coverage());
        }

        let client = self.client().map_err(crate::errors::ocr::provider_error)?;
        let pdf = PdfFile::create(pdf, &self.pdftoppm_path).await?;
        collect_pages(&LivePages { client, pdf }, page_count).await
    }
}

trait PageSource: Send + Sync {
    fn recognize(&self, number: u32) -> impl Future<Output = Result<(OcrPage, String)>> + Send;
}
struct LivePages {
    client: Client,
    pdf: PdfFile,
}
impl PageSource for LivePages {
    async fn recognize(&self, number: u32) -> Result<(OcrPage, String)> {
        let image = self.pdf.page(number).await?;
        let image = tokio::task::spawn_blocking(move || image::inspect(image))
            .await
            .map_err(|_| crate::errors::ocr::page_image_failed())??;
        if image.blank {
            return Ok((OcrPage { number, text: String::new(), blank: true, readable: true }, String::new()));
        }

        let page =
            self.client.recognize_image(&image.bytes).await.map_err(crate::errors::ocr::provider_error)?;
        // API 不提供可靠的空白页判定；零文字不得伪装成成功空白页。
        let readable = !page.text.trim().is_empty();
        Ok((OcrPage { number, text: page.text, blank: false, readable }, page.version))
    }
}

async fn collect_pages(source: &impl PageSource, page_count: u32) -> Result<OcrDocument> {
    if !(1..=200).contains(&page_count) {
        return Err(crate::errors::ocr::recognition_failed());
    }

    let mut document =
        OcrDocument { provider: "aliyun-ocr".into(), version: String::new(), pages: Vec::new() };
    let mut bytes = 0_usize;
    for number in 1..=page_count {
        let (page, version) = source.recognize(number).await.map_err(|mut error| {
            error.page = Some(number);
            error
        })?;
        bytes = bytes.saturating_add(page.text.len());
        if page.number != number
            || !page.readable
            || page.blank != page.text.trim().is_empty()
            || page.text.len() > 100_000
            || bytes > 2_000_000
        {
            let mut error = crate::errors::ocr::page_unreadable();
            error.page = Some(number);
            return Err(error);
        }

        if !version.is_empty() {
            if document.version.is_empty() {
                document.version = version;
            } else if document.version != version {
                return Err(crate::errors::ocr::ocr_version_changed());
            }
        }
        document.pages.push(page);
    }

    if document.version.is_empty() {
        document.version = "2021-07-07;local-white-pages".into();
    }
    document.validate(page_count)?;
    Ok(document)
}

#[cfg(test)]
use crate::errors::ocr::provider_error;

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[tokio::test]
    async fn pdf_size_limit_precedes_pdf_and_provider_validation() {
        let ocr = AliyunContractOcr::new(
            Credentials {
                access_key_id: String::new(),
                access_key_secret: String::new(),
                security_token: None,
            },
            PathBuf::from("unused-pdftoppm"),
        );
        for (size, code, message) in [
            (0, "INVALID_PDF", "PDF 无法解析，请上传完整文件"),
            (20 * 1024 * 1024, "INVALID_PDF", "PDF 无法解析，请上传完整文件"),
            (20 * 1024 * 1024 + 1, "OCR_PDF_SIZE", "合同 PDF 不能超过 20 MB，请压缩后重新上传完整合同"),
        ] {
            let failure = ocr.recognize(&vec![0; size], 0).await.unwrap_err();
            assert_eq!(failure, ImportFailure::new(code, message));
        }
    }

    struct FakePages {
        calls: Mutex<Vec<u32>>,
        fail_at: Option<u32>,
        empty_at: Option<u32>,
        blank_at: Option<u32>,
    }
    impl PageSource for FakePages {
        async fn recognize(&self, number: u32) -> Result<(OcrPage, String)> {
            self.calls.lock().unwrap().push(number);
            if self.fail_at == Some(number) {
                return Err(provider_error(OcrError::Throttled));
            }
            let text = if self.empty_at == Some(number) || self.blank_at == Some(number) {
                String::new()
            } else {
                format!("第{number}页合同原文")
            };
            Ok((
                OcrPage { number, text, blank: self.blank_at == Some(number), readable: true },
                "test-version".into(),
            ))
        }
    }
    #[tokio::test]
    async fn preserves_every_page_and_never_retries_or_skips_failure() {
        let source = FakePages { calls: Mutex::new(vec![]), fail_at: None, empty_at: None, blank_at: None };
        let document = collect_pages(&source, 3).await.unwrap();
        document.validate(3).unwrap();
        assert_eq!(*source.calls.lock().unwrap(), [1, 2, 3]);
        assert_eq!(document.pages[2].text, "第3页合同原文");

        let source =
            FakePages { calls: Mutex::new(vec![]), fail_at: Some(2), empty_at: None, blank_at: None };
        let failure = collect_pages(&source, 3).await.unwrap_err();
        assert_eq!(failure.code, "OCR_THROTTLED");
        assert_eq!(failure.page, Some(2));
        assert_eq!(*source.calls.lock().unwrap(), [1, 2]);
    }
    #[tokio::test]
    async fn refuses_empty_ocr_instead_of_claiming_blank_page() {
        let source =
            FakePages { calls: Mutex::new(vec![]), fail_at: None, empty_at: Some(1), blank_at: None };
        assert_eq!(collect_pages(&source, 2).await.unwrap_err().code, "PAGE_UNREADABLE");
        assert_eq!(*source.calls.lock().unwrap(), [1]);
    }
    #[tokio::test]
    async fn retains_verified_white_pages_with_original_page_numbers() {
        let source =
            FakePages { calls: Mutex::new(vec![]), fail_at: None, empty_at: None, blank_at: Some(2) };
        let document = collect_pages(&source, 3).await.unwrap();
        document.validate(3).unwrap();
        assert!(document.pages[1].blank);
        assert_eq!(document.pages[1].number, 2);
        assert_eq!(document.pages[2].number, 3);
    }
}

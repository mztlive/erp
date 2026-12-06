//! Multipart 图片上传的 HTTP 协议适配与输入校验。

mod portal_asset;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use axum::extract::multipart::Field;
use axum::extract::{DefaultBodyLimit, Multipart, Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use erp_identity::PortalActor;
pub use portal_asset::ValidatedPortalAsset;
use tracing::{error, warn};

use crate::http::errors;
pub use crate::http::errors::UploadError as Error;
use crate::http::middleware::RbacSubject;
use crate::http::rate_limit::RateLimiter;
use crate::http::response::ApiResponse;
use crate::http::state::HttpState;

/// 单个上传文件内容允许的最大字节数。
pub const MAX_UPLOAD_FILE_BYTES: usize = 5 * 1024 * 1024;

/// Multipart 请求允许的最大字节数，额外空间用于边界、字段头等协议开销。
pub const MAX_MULTIPART_REQUEST_BYTES: usize = MAX_UPLOAD_FILE_BYTES + 1024 * 1024;

/// 合同 PDF 允许的最大字节数，与前端提交合同保持一致。
pub const MAX_CONTRACT_PDF_BYTES: usize = 20 * 1024 * 1024;

/// 合同 multipart 请求总上限，额外空间用于命令字段与协议边界。
pub const MAX_CONTRACT_MULTIPART_REQUEST_BYTES: usize = MAX_CONTRACT_PDF_BYTES + 1024 * 1024;

/// 多文件业务命令的累计请求上限；单文件仍受 5 MiB 限制。
pub const MAX_BATCH_MULTIPART_REQUEST_BYTES: usize = 32 * 1024 * 1024;

const MAX_UPLOADS_PER_WINDOW: usize = 10;
const MAX_GLOBAL_UPLOADS_PER_WINDOW: usize = 100;
const UPLOAD_WINDOW: Duration = Duration::from_secs(60);
const MAX_CONCURRENT_UPLOADS: usize = 4;
const MAX_GLOBAL_DATA_TRANSFERS_PER_WINDOW: usize = 60;
const MAX_CONCURRENT_DATA_TRANSFERS: usize = 2;

// 创建上传路由使用的进程内准入控制器。
// 返回每主体 10 次/60 秒、全局 100 次/60 秒、并发 4 个请求的限流器。
pub fn limiter() -> RateLimiter {
    static SHARED_LIMITER: OnceLock<RateLimiter> = OnceLock::new();
    SHARED_LIMITER.get_or_init(new_limiter).clone()
}

// 为 76 MiB 异步传输提交入口提供共享准入控制器，限制单进程并发数不超过 2 个，防止多路大包同时进入内存。
pub fn data_transfer_limiter() -> RateLimiter {
    static DATA_TRANSFER_LIMITER: OnceLock<RateLimiter> = OnceLock::new();
    DATA_TRANSFER_LIMITER.get_or_init(new_data_transfer_limiter).clone()
}

fn new_data_transfer_limiter() -> RateLimiter {
    RateLimiter::new(
        MAX_UPLOADS_PER_WINDOW,
        MAX_GLOBAL_DATA_TRANSFERS_PER_WINDOW,
        UPLOAD_WINDOW,
        MAX_CONCURRENT_DATA_TRANSFERS,
    )
}

// 为单个 multipart 方法安装共享上传准入和显式请求体上限。
// `route` 为已注册 handler 的方法路由，`request_limit` 为包含文件、命令字段和协议边界的累计字节上限。
// 返回仅对当前 multipart 方法生效的受保护路由。
pub fn multipart_route(route: MethodRouter<HttpState>, request_limit: usize) -> MethodRouter<HttpState> {
    route
        .route_layer(middleware::from_fn_with_state(limiter(), enforce_admission))
        .layer(DefaultBodyLimit::max(request_limit))
}

// 按统一生产配额创建进程内上传准入策略；实际路由从 `limiter` 取共享实例，避免按路由重置配额。
fn new_limiter() -> RateLimiter {
    RateLimiter::new(
        MAX_UPLOADS_PER_WINDOW,
        MAX_GLOBAL_UPLOADS_PER_WINDOW,
        UPLOAD_WINDOW,
        MAX_CONCURRENT_UPLOADS,
    )
}

/// The loopback test host starts each lease with fresh production upload quotas.
#[cfg(feature = "integration-test")]
#[derive(Clone)]
pub struct IntegrationUploadLimits {
    uploads: RateLimiter,
    transfers: RateLimiter,
}

#[cfg(feature = "integration-test")]
impl Default for IntegrationUploadLimits {
    fn default() -> Self {
        Self { uploads: new_limiter(), transfers: new_data_transfer_limiter() }
    }
}

// 认证后的上传路由在解析 Multipart 之前校验主体配额和并发；后台和门户共用准入，缺少认证主体即拒绝。
pub async fn enforce_admission(
    State(admission): State<RateLimiter>,
    request: Request,
    next: Next,
) -> Response {
    #[cfg(feature = "integration-test")]
    let admission = request.extensions().get::<IntegrationUploadLimits>().map_or(&admission, |limits| {
        if admission.same_counters(&data_transfer_limiter()) { &limits.transfers } else { &limits.uploads }
    });
    let Some(subject) = upload_subject(&request) else {
        warn!("Upload denied without authenticated subject");
        return ApiResponse::<()>::unauthorized().into_response();
    };
    let permit = match admission.admit(&subject) {
        Ok(permit) => permit,
        Err(admission_error) => {
            if admission_error.retry_after_secs().is_none() {
                error!("Upload admission state unavailable");
            } else {
                warn!(
                    subject,
                    retry_after_secs = ?admission_error.retry_after_secs(),
                    "Upload admission rejected"
                );
            }
            return errors::Error::from(admission_error).into_response();
        },
    };

    let response = next.run(request).await;
    drop(permit);
    response
}

fn upload_subject(request: &Request) -> Option<String> {
    request.extensions().get::<RbacSubject>().map(|subject| subject.0.clone()).or_else(|| {
        request.extensions().get::<PortalActor>().map(|actor| format!("supplier_portal:{}", actor.account_id))
    })
}

/// 从 Multipart 表单中提取的原始文件。
#[derive(Debug)]
pub struct FormFile {
    filename: String,
    content: Vec<u8>,
    content_type: Option<String>,
}

impl FormFile {
    // 校验图片大小、扩展名及 MIME，并返回只能使用安全扩展名的文件。
    // 校验成功后返回可持久化的图片。
    // 文件超过 5 MiB、类型不受支持或扩展名、MIME、真实内容不一致时返回错误。
    pub fn validate_image(self) -> Result<ValidatedImage, Error> {
        if self.content.len() > MAX_UPLOAD_FILE_BYTES {
            return Err(Error::FileTooLarge);
        }

        let extension = normalized_extension(&self.filename).ok_or(Error::UnsupportedExtension)?;
        let expected_mime = expected_mime(extension.as_str()).ok_or(Error::UnsupportedExtension)?;
        let content_type = self.content_type.ok_or(Error::UnsupportedMime)?;

        if !is_supported_mime(&content_type) {
            return Err(Error::UnsupportedMime);
        }
        if !content_type.eq_ignore_ascii_case(expected_mime) {
            return Err(Error::ExtensionMimeMismatch);
        }

        let detected_mime = detect_image_mime(&self.content).ok_or(Error::UnsupportedImageContent)?;
        if detected_mime != expected_mime {
            return Err(Error::ImageContentMismatch);
        }

        Ok(ValidatedImage { content: self.content, extension, content_type: expected_mime })
    }

    // 分块读取单个上传字段时累计字节；超限立刻返回错误，不先缓存完整文件。
    async fn from_field(mut field: Field<'_>) -> Result<Self, Error> {
        let filename = field
            .file_name()
            .filter(|name| !name.trim().is_empty())
            .ok_or(Error::InvalidFilename)?
            .to_string();
        let content_type = field.content_type().map(ToString::to_string);
        let mut content = Vec::new();

        while let Some(chunk) = field.chunk().await.map_err(|_| Error::ReadFailed)? {
            if content.len().saturating_add(chunk.len()) > MAX_UPLOAD_FILE_BYTES {
                return Err(Error::FileTooLarge);
            }
            content.extend_from_slice(&chunk);
        }

        Ok(Self { filename, content, content_type })
    }
}

/// 已通过服务端图片上传校验的文件。
#[derive(Debug)]
pub struct ValidatedImage {
    content: Vec<u8>,
    extension: String,
    content_type: &'static str,
}

#[cfg(test)]
impl ValidatedImage {
    // 上传经验证后提供原始图片字节，供对象存储保存。
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    // 保存或返回已验证图片时使用与安全扩展名匹配的 MIME，不沿用未经校验的声明。
    pub fn content_type(&self) -> &'static str {
        self.content_type
    }

    // 写入图片对象时生成服务端独立名称，只采用已验证的扩展名。
    pub fn unique_name(&self) -> String {
        format!("{}.{}", id_generator::next_id(), self.extension)
    }
}

// 提取 Multipart 表单中的第一个文件字段。
// 没有文件字段时返回 `None`。
// Multipart 无效、字段读取失败或文件超过 5 MiB 时返回错误。
pub async fn extract_file(multipart: &mut Multipart) -> Result<Option<FormFile>, Error> {
    while let Some(field) = multipart.next_field().await.map_err(|_| Error::InvalidFormData)? {
        if field.file_name().is_some() {
            return FormFile::from_field(field).await.map(Some);
        }
    }

    Ok(None)
}

pub fn normalized_extension(filename: &str) -> Option<String> {
    Path::new(filename)
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| !extension.is_empty())
        .map(str::to_ascii_lowercase)
}

pub fn expected_mime(extension: &str) -> Option<&'static str> {
    match extension {
        "jpeg" | "jpg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn is_supported_mime(content_type: &str) -> bool {
    matches!(
        content_type.to_ascii_lowercase().as_str(),
        "image/jpeg" | "image/png" | "image/webp" | "image/gif"
    )
}

// 校验上传或回读内容时按文件头识别受支持的图片类型，不以客户端 MIME 声明为准。
pub fn detect_image_mime(content: &[u8]) -> Option<&'static str> {
    if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if content.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if content.starts_with(b"GIF87a") || content.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if content.len() >= 12 && content.starts_with(b"RIFF") && &content[8..12] == b"WEBP" {
        return Some("image/webp");
    }

    None
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use erp_identity::{PortalActor, PortalRole};

    use super::{
        Error, FormFile, MAX_UPLOAD_FILE_BYTES, limiter, new_data_transfer_limiter, new_limiter,
        upload_subject,
    };
    use crate::http::errors;
    use crate::http::middleware::RbacSubject;
    use crate::http::rate_limit::Error as RateLimitError;

    fn form_file(filename: &str, content_type: Option<&str>, content: &[u8]) -> FormFile {
        FormFile {
            filename: filename.to_string(),
            content: content.to_vec(),
            content_type: content_type.map(ToString::to_string),
        }
    }

    #[test]
    fn validates_each_supported_image_format() {
        let cases = [
            ("avatar.JpG", "image/jpeg", &b"\xff\xd8\xff\xe0"[..], "jpg"),
            ("avatar.png", "image/png", &b"\x89PNG\r\n\x1a\n"[..], "png"),
            ("avatar.webp", "image/webp", &b"RIFF\x04\x00\x00\x00WEBP"[..], "webp"),
            ("legacy.gif", "image/gif", &b"GIF87a"[..], "gif"),
            ("avatar.gif", "image/gif", &b"GIF89a"[..], "gif"),
        ];

        for (filename, content_type, content, expected_extension) in cases {
            let image = form_file(filename, Some(content_type), content)
                .validate_image()
                .expect("supported image should pass");

            assert_eq!(image.extension, expected_extension);
            assert_eq!(image.content(), content);
            assert_eq!(image.content_type(), content_type);
        }
    }

    #[test]
    fn accepts_file_at_size_limit() {
        let mut content = vec![0; MAX_UPLOAD_FILE_BYTES];
        content[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        let image = form_file("avatar.png", Some("image/png"), &content)
            .validate_image()
            .expect("file at limit should pass");

        assert_eq!(image.content().len(), MAX_UPLOAD_FILE_BYTES);
    }

    #[test]
    fn rejects_file_over_size_limit() {
        let mut content = vec![0; MAX_UPLOAD_FILE_BYTES + 1];
        content[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        let error = form_file("avatar.png", Some("image/png"), &content)
            .validate_image()
            .expect_err("oversized file should fail");

        assert_eq!(error, Error::FileTooLarge);
    }

    #[test]
    fn rejects_unsupported_extension_and_mime() {
        let extension_error = form_file("avatar.svg", Some("image/svg+xml"), b"<svg/>")
            .validate_image()
            .expect_err("unsupported extension should fail");
        let mime_error = form_file("avatar.png", Some("application/octet-stream"), b"\x89PNG\r\n\x1a\n")
            .validate_image()
            .expect_err("unsupported mime should fail");

        assert_eq!(extension_error, Error::UnsupportedExtension);
        assert_eq!(mime_error, Error::UnsupportedMime);
    }

    #[test]
    fn rejects_extension_mime_mismatch() {
        let error = form_file("avatar.png", Some("image/jpeg"), b"\x89PNG\r\n\x1a\n")
            .validate_image()
            .expect_err("mismatched type should fail");

        assert_eq!(error, Error::ExtensionMimeMismatch);
    }

    #[test]
    fn rejects_forged_png_content() {
        let error = form_file("avatar.png", Some("image/png"), b"not a png")
            .validate_image()
            .expect_err("forged image content should fail");

        assert_eq!(error, Error::UnsupportedImageContent);
    }

    #[test]
    fn rejects_detected_type_mismatch() {
        let error = form_file("avatar.png", Some("image/png"), b"\xff\xd8\xff\xe0")
            .validate_image()
            .expect_err("detected image type must match extension and mime");

        assert_eq!(error, Error::ImageContentMismatch);
    }

    #[test]
    fn rejects_empty_content() {
        let error = form_file("avatar.png", Some("image/png"), b"")
            .validate_image()
            .expect_err("empty image content should fail");

        assert_eq!(error, Error::UnsupportedImageContent);
    }

    #[test]
    fn maps_upload_validation_error_to_bad_request() {
        let error: errors::Error = Error::FileTooLarge.into();

        assert!(matches!(error, errors::Error::BadRequest(_)));
    }

    #[tokio::test]
    async fn generated_name_uses_validated_extension() {
        let image = form_file("avatar.PNG", Some("image/png"), b"\x89PNG\r\n\x1a\n")
            .validate_image()
            .expect("supported image should pass");

        let name = image.unique_name();

        assert!(name.ends_with(".png"));
        assert_eq!(name.matches('.').count(), 1);
    }

    #[test]
    fn upload_policy_limits_each_authenticated_subject() {
        let limiter = new_limiter();
        for _ in 0..10 {
            drop(limiter.admit("user:admin:1").unwrap());
        }

        assert!(matches!(limiter.admit("user:admin:1"), Err(RateLimitError::KeyExceeded { .. })));
        assert!(limiter.admit("user:admin:2").is_ok());
    }

    #[test]
    fn upload_policy_is_shared_by_all_upload_routes() {
        let first_route = limiter();
        let second_route = limiter();
        for _ in 0..10 {
            drop(first_route.admit("test:shared-upload-policy").unwrap());
        }

        assert!(matches!(
            second_route.admit("test:shared-upload-policy"),
            Err(RateLimitError::KeyExceeded { .. })
        ));
    }

    #[test]
    fn upload_rate_key_requires_authenticated_backoffice_subject() {
        let mut request = Request::new(Body::empty());
        assert_eq!(upload_subject(&request), None);

        request.extensions_mut().insert(RbacSubject("user:admin:1".to_string()));
        assert_eq!(upload_subject(&request).as_deref(), Some("user:admin:1"));
    }

    #[test]
    fn portal_uploads_use_real_account_without_backoffice_subject() {
        let mut request = Request::new(Body::empty());
        request.extensions_mut().insert(application_core::AuditActor::new(
            "ordinary-account".into(),
            "ordinary-login".into(),
            erp_core::AccountKind::Admin,
        ));
        assert_eq!(upload_subject(&request), None);
        request.extensions_mut().insert(PortalActor {
            account_id: "supplier-account-1".into(),
            account: "supplier-login".into(),
            name: "供应商维护员".into(),
            supplier_id: "supplier-1".into(),
            role: PortalRole::Maintainer,
            account_version: 1,
            binding_version: 1,
        });
        assert_eq!(upload_subject(&request).as_deref(), Some("supplier_portal:supplier-account-1"));
        assert!(request.extensions().get::<RbacSubject>().is_none());
    }

    #[test]
    fn data_transfer_limiter_rejects_third_concurrent_admission() {
        let limiter = new_data_transfer_limiter();
        let _p1 = limiter.admit("user:admin:1").unwrap();
        let _p2 = limiter.admit("user:admin:2").unwrap();
        assert!(matches!(limiter.admit("user:admin:3"), Err(RateLimitError::ConcurrencyExceeded)));
    }
}

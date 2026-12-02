/// 稳定脱敏错误；不持有 HTTP 原始错误、响应正文或凭据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("阿里云 OCR 配置无效")]
    Configuration,
    #[error("识别图片为空或超过 10 MB")]
    ImageSize,
    #[error("阿里云 OCR 请求超时")]
    Timeout,
    #[error("阿里云 OCR 网络请求失败")]
    Transport,
    #[error("阿里云 OCR 凭证无效或未获授权")]
    Authorization,
    #[error("阿里云 OCR 请求限流")]
    Throttled,
    #[error("阿里云 OCR 服务暂不可用")]
    Unavailable,
    #[error("阿里云 OCR 拒绝识别请求")]
    Rejected,
    #[error("阿里云 OCR 响应格式无效")]
    InvalidResponse,
    #[error("阿里云 OCR 响应超过限制")]
    ResponseSize,
}

/// 本客户端统一结果。
pub type Result<T> = std::result::Result<T, Error>;

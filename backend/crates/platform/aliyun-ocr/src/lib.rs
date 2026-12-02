//! 阿里云 RecognizeDocumentStructure 图片客户端，不依赖 ERP 业务领域。
mod client;
mod credentials;
mod error;
mod response;
mod signing;

pub use client::Client;
pub use credentials::Credentials;
pub use error::{Error, Result};
pub use response::Page;

/// 官方杭州公网接入点；禁止由上传请求控制目标地址。
pub const ENDPOINT: &str = "ocr-api.cn-hangzhou.aliyuncs.com";
/// OpenAPI 版本，区别于供应商算法版本。
pub const API_VERSION: &str = "2021-07-07";
/// 单张上传图片上限。
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
/// 结构化响应上限，防止无界 JSON 进入内存。
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

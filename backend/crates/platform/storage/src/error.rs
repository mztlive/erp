#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("IO错误: {0}")]
    IoError(#[from] std::io::Error),

    #[error("路径错误: {0}")]
    PathError(String),

    #[error("存储配置错误: {0}")]
    InvalidConfig(String),

    #[error("文件不存在")]
    NotFound,

    #[error("S3 存储操作失败: {0}")]
    S3(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn invalid_object_read_url() -> Self {
        Self::S3("对象读取地址无效".into())
    }

    pub(crate) fn empty_part_etag() -> Self {
        Self::S3("分片 ETag 不能为空".to_string())
    }

    pub(crate) fn non_hierarchical_public_url() -> Self {
        Self::InvalidConfig("S3 public_base_url 不能作为分层 URL".to_string())
    }

    pub(crate) fn missing_multipart_upload_id() -> Self {
        Self::S3("对象存储未返回分片上传标识".to_string())
    }

    pub(crate) fn invalid_endpoint_scheme() -> Self {
        Self::InvalidConfig("S3 endpoint 必须使用 http:// 或 https:// 绝对地址".to_string())
    }

    pub(crate) fn invalid_session_token() -> Self {
        Self::InvalidConfig("S3 session_token 不能为空或包含首尾空白".to_string())
    }

    pub(crate) fn empty_multipart_upload_id() -> Self {
        Self::S3("分片上传标识不能为空".to_string())
    }

    pub(crate) fn empty_multipart_parts() -> Self {
        Self::S3("分片列表不能为空".to_string())
    }

    pub(crate) fn invalid_part_number() -> Self {
        Self::S3("分片序号必须在 1-10000 之间".to_string())
    }

    pub(crate) fn malformed_public_url() -> Self {
        Self::InvalidConfig("S3 public_base_url 必须是合法 URL".to_string())
    }

    pub(crate) fn invalid_public_url() -> Self {
        Self::InvalidConfig("S3 public_base_url 必须是不含 query/fragment 的 HTTP(S) URL".to_string())
    }

    pub(crate) fn invalid_relative_path() -> Self {
        Self::PathError("存储路径必须是非空相对路径".to_string())
    }

    pub(crate) fn non_utf8_path() -> Self {
        Self::PathError("存储路径必须是 UTF-8".to_string())
    }

    pub(crate) fn backslash_in_path() -> Self {
        Self::PathError("存储路径不能包含反斜杠".to_string())
    }

    pub(crate) fn path_outside_base() -> Self {
        Self::PathError("存储路径不能越过基础目录".to_string())
    }

    pub(crate) fn empty_storage_path() -> Self {
        Self::PathError("存储路径不能为空".to_string())
    }

    pub(crate) fn invalid_key_prefix() -> Self {
        Self::InvalidConfig("S3 key_prefix 必须是不带首尾分隔符的相对对象键前缀".to_string())
    }
}

impl Error {
    pub(crate) fn invalid_presign_expiry() -> Self {
        Self::S3("预签名有效期必须在 1 秒至 7 天之间".into())
    }

    pub(crate) fn s3(error: impl std::fmt::Display) -> Self {
        Self::S3(error.to_string())
    }

    pub(crate) fn http(error: reqwest::Error) -> Self {
        Self::s3(error.without_url())
    }

    pub(crate) fn http_status(status: reqwest::StatusCode) -> Self {
        Self::S3(format!("对象存储返回 HTTP {status}"))
    }

    pub(crate) fn invalid_multipart_response() -> Self {
        Self::S3("对象存储返回无效的分片上传结果".into())
    }

    pub(crate) fn blank_config_field(name: &str) -> Self {
        Self::InvalidConfig(format!("S3 {name} 不能为空或包含首尾空白"))
    }
}

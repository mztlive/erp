use nacos_sdk::api::error::Error as SdkError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML parse error at byte range {span:?}; configuration content omitted")]
    Toml { span: Option<std::ops::Range<usize>> },

    #[error("Invalid configuration: {0}")]
    Invalid(String),

    #[error("Nacos request failed; check authentication, permissions and SDK connectivity")]
    Nacos,

    #[error("Nacos response rejected: code={code}, error_code={error_code}")]
    NacosResponse { code: i32, error_code: i32 },

    #[error("Nacos configuration not found; check Namespace UUID, Group and Data ID")]
    NacosNotFound,

    #[error("Nacos request timed out after 30 seconds")]
    NacosTimeout,
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<toml::de::Error> for Error {
    fn from(error: toml::de::Error) -> Self {
        // TOML 错误包含配置原文；不得把密钥带入启动错误或刷新日志。
        Self::Toml { span: error.span() }
    }
}

impl From<SdkError> for Error {
    fn from(error: SdkError) -> Self {
        // 保留协议错误码，不保留服务端自由文本或 SDK 的请求载荷。
        match error {
            SdkError::ErrResponse(_, code, error_code, _) => Self::NacosResponse { code, error_code },
            SdkError::ConfigNotFound(_) => Self::NacosNotFound,
            _ => Self::Nacos,
        }
    }
}

impl Error {
    pub(crate) fn invalid_nacos_namespace() -> Self {
        Self::Invalid("nacos_namespace 必须是 Namespace UUID".into())
    }

    pub(crate) fn invalid_nacos_address() -> Self {
        Self::Invalid("nacos_addr 必须是 host:port 客户端地址（通常为 8848），不能使用 URL".into())
    }

    pub(crate) fn empty_nacos_config() -> Self {
        Self::Invalid("Nacos 配置内容不能为空".into())
    }

    pub(crate) fn invalid_dangaoshushu_settings() -> Self {
        Self::Invalid("dangaoshushu requires a valid HTTPS origin, credentials and limits".into())
    }

    pub(crate) fn invalid_dangaoshushu_mappings() -> Self {
        Self::Invalid("dangaoshushu requires explicit, unambiguous unit and region mappings".into())
    }

    pub(crate) fn invalid_contract_ai_settings() -> Self {
        Self::Invalid("contract_ai requires a valid provider ID, base URL, API key, model and limits".into())
    }

    pub(crate) fn invalid_purchase_mail_settings() -> Self {
        Self::Invalid("purchase_mail requires HTTPS endpoint, API key, sender and timeout 1..60".into())
    }

    pub(crate) fn invalid_jd_vop_credentials() -> Self {
        Self::Invalid("jd_vop requires app credentials, account_scope, Mongo credential_id and an independent credential_encryption_key of at least 32 bytes".into())
    }

    pub(crate) fn invalid_jd_vop_encryption_key() -> Self {
        Self::Invalid("jd_vop credential_encryption_key must be independent from app.secret".into())
    }

    pub(crate) fn unverified_jd_vop_protocol() -> Self {
        Self::Invalid(
            "jd_vop execution or messages require verified evidence and matching account/app identity".into(),
        )
    }

    pub(crate) fn invalid_jd_vop_gateway_or_limits() -> Self {
        Self::Invalid("jd_vop requires HTTPS gateway and valid runtime limits".into())
    }

    pub(crate) fn invalid_ocr_credentials() -> Self {
        Self::Invalid("aliyun_ocr.credentials must contain valid AK/SK and optional STS token".into())
    }

    pub(crate) fn empty_pdftoppm_path() -> Self {
        Self::Invalid("aliyun_ocr.pdftoppm_path must not be empty".into())
    }

    pub(crate) fn invalid_xxl_job_app_name() -> Self {
        Self::Invalid("xxl_job.app_name must be 1-80 lowercase letters, digits or hyphens".into())
    }

    pub(crate) fn invalid_xxl_job_token() -> Self {
        Self::Invalid("xxl_job.access_token must contain 16-256 printable non-space ASCII bytes".into())
    }

    pub(crate) fn invalid_xxl_job_urls() -> Self {
        Self::Invalid(
            "xxl_job URLs require HTTP(S), host and no credentials/query/fragment; executor uses root path"
                .into(),
        )
    }

    pub(crate) fn nacos_options_while_disabled() -> Self {
        Self::Invalid("Nacos 参数不能与 --enable-nacos false 混用".into())
    }

    pub(crate) fn invalid_app_secret() -> Self {
        Self::Invalid(
            "app.secret must be at least 32 bytes and must not use the example placeholder".to_string(),
        )
    }

    pub(crate) fn invalid_initial_admin_password() -> Self {
        Self::Invalid("bootstrap.initial_admin_password must be 6 to 32 characters and must not use the example placeholder".to_string())
    }

    pub(crate) fn invalid_s3_session_token() -> Self {
        Self::Invalid("s3.session_token must not be empty or contain surrounding whitespace".to_string())
    }

    pub(crate) fn invalid_s3_key_prefix() -> Self {
        Self::Invalid(
            "s3.key_prefix must be a relative object-key prefix without empty, '.' or '..' segments"
                .to_string(),
        )
    }
}

impl Error {
    pub(crate) fn invalid_nacos_setting(name: &str) -> Self {
        Self::Invalid(format!("{name} 必须非空且不含首尾空白或控制字符"))
    }

    pub(crate) fn missing_environment_variable(name: &str) -> Self {
        Self::Invalid(format!("必须设置非空环境变量 {name}"))
    }

    pub(crate) fn blank_s3_field(name: &str) -> Self {
        Self::Invalid(format!("s3.{name} must not be empty or contain surrounding whitespace"))
    }

    pub(crate) fn malformed_s3_url(name: &str) -> Self {
        Self::Invalid(format!("s3.{name} must be a valid URL"))
    }

    pub(crate) fn invalid_s3_url(name: &str) -> Self {
        Self::Invalid(format!("s3.{name} must be an HTTP(S) URL without query or fragment"))
    }
}

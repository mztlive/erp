use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aws_sigv4::http_request::SignableBody;
use bytes::Bytes;
use futures_util::{Stream, TryStreamExt};
use reqwest::{Method, Response, StatusCode};
use url::Url;

use crate::client::{Body, S3Client};
use crate::content_cache::ContentCache;
use crate::cos::original_image_uri;
use crate::path::{is_blank_or_padded, normalize_prefix, object_key_path};
use crate::{Error, Result, multipart};

/// 分片序号下限（S3 取值 1 起）。
const MIN_PART_NUMBER: i32 = 1;
/// 分片序号上限（S3 取值最大 10000）。
const MAX_PART_NUMBER: i32 = 10_000;

/// 创建 S3 客户端所需的启动配置。
#[derive(Clone)]
pub struct S3StorageConfig {
    /// 存放对象的 bucket。
    pub bucket: String,
    /// AWS region 或 S3-compatible 服务约定的签名 region。
    pub region: String,
    /// 自定义 endpoint；AWS S3 可留空。
    pub endpoint: Option<String>,
    /// 访问密钥 ID。
    pub access_key_id: String,
    /// 访问密钥。
    pub secret_access_key: String,
    /// 临时凭证的 session token。
    pub session_token: Option<String>,
    /// 所有对象键的可选前缀。
    pub key_prefix: Option<String>,
    /// 对外返回的 CDN 或 bucket 公开访问基础 URL。
    pub public_base_url: String,
    /// 是否强制 path-style URL，MinIO 等兼容服务通常需要开启。
    pub force_path_style: bool,
}

impl S3StorageConfig {
    /// 用 bucket、签名 region、访问密钥和公开访问基址组装基本配置，供应用启动时创建共享客户端。
    /// 默认使用 AWS 区域端点和虚拟主机寻址，不设 session token 或对象键前缀；连接参数由部署按需补充。
    pub fn new(
        bucket: impl Into<String>,
        region: impl Into<String>,
        access_key_id: impl Into<String>,
        secret_access_key: impl Into<String>,
        public_base_url: impl Into<String>,
    ) -> Self {
        Self {
            bucket: bucket.into(),
            region: region.into(),
            endpoint: None,
            access_key_id: access_key_id.into(),
            secret_access_key: secret_access_key.into(),
            session_token: None,
            key_prefix: None,
            public_base_url: public_base_url.into(),
            force_path_style: false,
        }
    }

    /// 连接 MinIO 等 S3 兼容服务时指定其 HTTP(S) API 端点；对外访问地址仍由 `public_base_url` 决定。
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    /// 在同一 bucket 内隔离不同部署的文件时设置统一的对象键前缀，读写和公开 URL 都将使用它。
    pub fn with_key_prefix(mut self, key_prefix: impl Into<String>) -> Self {
        self.key_prefix = Some(key_prefix.into());
        self
    }

    /// 兼容服务要求在路径中而非子域名中传 bucket 时启用 path-style 寻址。
    pub fn with_force_path_style(mut self, force_path_style: bool) -> Self {
        self.force_path_style = force_path_style;
        self
    }
}

/// 支持 SigV4 签名的 S3 对象存储实现。
#[derive(Clone)]
pub struct S3Storage {
    client: S3Client,
    key_prefix: Option<String>,
    public_base_url: Url,
    content_cache: Arc<Mutex<ContentCache>>,
}

/// 已直传分片的序号与 ETag，用于合并分片上传。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedPart {
    /// 分片序号（1 起）。
    pub part_number: i32,
    /// 分片 PUT 响应 `ETag` 头（可带引号，合并时自动去除）。
    pub etag: String,
}

impl UploadedPart {
    // 校验和提交分片列表共用去引号后的 ETag，兼容浏览器从分片 PUT 响应头读到的带引号值。
    pub(super) fn normalized_etag(&self) -> &str {
        self.etag.trim_matches('"')
    }

    // 合并前拒绝超出 1～10000 的分片号和去引号后为空白的 ETag，避免把无效分片清单发给 S3。
    fn validate(&self) -> Result<()> {
        validate_part_number(self.part_number)?;
        if self.normalized_etag().trim().is_empty() {
            return Err(Error::empty_part_etag());
        }
        Ok(())
    }
}

impl S3Storage {
    /// 应用启动时用部署配置创建 S3 客户端并复用，避免为每次请求重复建立客户端和连接池。
    ///
    /// # Errors
    /// 必填的 bucket、region、访问密钥或已提供的 session token 为空或含首尾空白时，返回
    /// [`Error::InvalidConfig`]。自定义端点须是带主机的 HTTP(S) 绝对地址，公开基址还不得带查询或片段。
    /// 对象键前缀不得为空白、包含首尾空白或斜杠、反斜杠、空段、`.` 或 `..`。
    pub fn new(mut config: S3StorageConfig) -> Result<Self> {
        let public_base_url = validate_config(&config)?;
        let key_prefix = normalize_prefix(config.key_prefix.take())?;

        Ok(Self {
            client: S3Client::new(config)?,
            key_prefix,
            public_base_url,
            content_cache: Arc::new(Mutex::new(ContentCache::default())),
        })
    }

    /// 调用方只有借用的缓冲区时，将小文件及可选的已校验 MIME 类型写入相对对象路径。
    /// 本入口会复制整个缓冲区；持有 `Vec<u8>` 时用 [`Self::save_owned_with_content_type`]，
    /// 大文件走 [`Self::create_multipart_upload`] 开始的直传流程。错误与缓存失效规则同持有所有权的入口。
    pub async fn save_with_content_type<P: AsRef<Path>>(
        &self,
        path: P,
        content: &[u8],
        content_type: Option<&str>,
    ) -> Result<()> {
        self.save_owned_with_content_type(path, content.to_vec(), content_type).await
    }

    /// 将已缓冲文件的 `Vec<u8>` 转给 HTTP 客户端构造上传请求，避免再复制整份文件。
    /// 调用前应先完成类型校验、大小记录和指纹计算。对象键校验通过后，发起 PUT 前后均尝试使同键缓存失效；
    /// 即使 PUT 失败也不保留旧缓存，缓存锁中毒时跳过失效。请求取消时由对象存储决定上传是否已经提交。
    ///
    /// # Errors
    /// 相对路径非法时返回 [`Error::PathError`]，不影响缓存；上传失败返回 [`Error::S3`]。
    pub async fn save_owned_with_content_type<P: AsRef<Path>>(
        &self,
        path: P,
        content: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<()> {
        self.save_body(path.as_ref(), Body::Bytes(&Bytes::from(content)), content_type).await
    }

    /// 流式上传本地文件。文件必须在请求结束前保持存在且内容不变，供客户端在重试时重新打开。
    pub async fn save_file_with_content_type(
        &self,
        path: impl AsRef<Path>,
        file: impl AsRef<Path>,
        content_type: Option<&str>,
    ) -> Result<()> {
        self.save_body(path.as_ref(), Body::File(file.as_ref()), content_type).await
    }

    async fn save_body(&self, path: &Path, body: Body<'_>, content_type: Option<&str>) -> Result<()> {
        let key = self.object_key(path)?;
        self.invalidate_content(&key);

        let started = Instant::now();
        let result = self
            .client
            .send(Method::PUT, self.client.url(&key), content_type, body)
            .await
            .and_then(require_success);

        self.invalidate_content(&key);
        record_operation("put_object", started, result.is_ok());
        result?;
        Ok(())
    }

    /// 应用可在启动时限时发送 `HeadBucket`，为共享客户端预建连接，不读写任何对象。
    /// 请求失败返回 [`Error::S3`]；即使被拒绝也可能已建立可复用的 TLS 连接，预热结果不应决定启动资格。
    pub async fn warm_connection(&self) -> Result<()> {
        let started = Instant::now();
        let result = self
            .client
            .send(Method::HEAD, self.client.url(""), None, Body::Empty)
            .await
            .and_then(require_success);
        record_operation("head_bucket_warmup", started, result.is_ok());
        result?;
        Ok(())
    }

    /// 为需要公开分发的对象生成 CDN 或 bucket URL，按路径段编码并保留公开基址和配置的键前缀。
    /// 传入与存储读写相同的相对路径，无需自行拼接或编码；不检查对象是否存在，也不改变访问权限。
    ///
    /// # Errors
    /// 对象路径非法时返回 [`Error::PathError`]；基址不可用于追加路径段时返回 [`Error::InvalidConfig`]。
    pub fn public_url<P: AsRef<Path>>(&self, path: P) -> Result<String> {
        let key = self.object_key(path.as_ref())?;

        let mut url = self.public_base_url.clone();
        let mut segments = url.path_segments_mut().map_err(|_| Error::non_hierarchical_public_url())?;
        segments.pop_if_empty();
        for segment in key.split('/') {
            segments.push(segment);
        }
        drop(segments);
        Ok(url.to_string())
    }

    /// 将 S3 对象完整读入内存，不使用不可变字节缓存；适用于小对象，尤其是可能更新的内容。
    /// 处理大对象时改用 [`Self::read_stream`]，避免整份数据常驻内存。
    ///
    /// # Errors
    /// 路径非法返回 [`Error::PathError`]，对象不存在返回 [`Error::NotFound`]，其余 GET 或正文读取失败返回 [`Error::S3`]。
    pub async fn read<P: AsRef<Path>>(&self, path: P) -> Result<Vec<u8>> {
        let key = self.object_key(path.as_ref())?;
        self.read_key(&key).await
    }

    async fn read_key(&self, key: &str) -> Result<Vec<u8>> {
        let response = self.get_object(key).await?;

        let started = Instant::now();
        let body = response.bytes().await.map_err(Error::http);
        record_operation("get_object_body", started, body.is_ok());
        Ok(body?.to_vec())
    }

    /// 按相对对象路径和已登记指纹复用不可变对象的完整字节，减少对重复下载的 GET 请求。
    /// 仅用于新键保存、内容不可覆盖的受控对象；每次调用仍须做当前业务授权、文件治理校验及敏感读取审计，
    /// 交付前重验权限、文件状态和版本。缓存不保存授权、审计结果或 HTTP 响应。
    ///
    /// 只缓存成功 GET 的正文，绝对期限 30 秒，单对象最多 512 KiB、总量 8 MiB、最多 256 项。
    /// 指纹变化或经本客户端写入、删除时失效；外部或跨进程同键变更可能在期限内不可见，也不保证同键读写线性化。
    /// 可变对象继续用 [`Self::read`]；缓存锁中毒只退回直接读取，路径及读取错误与该方法相同。
    pub async fn read_immutable<P: AsRef<Path>>(&self, path: P, fingerprint: &str) -> Result<Vec<u8>> {
        let key = self.object_key(path.as_ref())?;
        let generation = self.content_cache.lock().ok().and_then(|cache| cache.generation());
        if !fingerprint.is_empty()
            && let Some(bytes) = self
                .content_cache
                .lock()
                .ok()
                .and_then(|mut cache| cache.read(&key, fingerprint, Instant::now()))
        {
            tracing::info!(operation = "immutable_content", cache_hit = true, "storage content read");
            return Ok(bytes);
        }

        let bytes = self.read_key(&key).await?;
        // 缓存锁中毒不改变原对象读取的成功结果。
        if let Ok(mut cache) = self.content_cache.lock() {
            cache.insert_if_current(generation, key, fingerprint.to_string(), &bytes, Instant::now());
        }
        tracing::info!(operation = "immutable_content", cache_hit = false, "storage content read");
        Ok(bytes)
    }

    /// 为大文件下载或逐块处理打开 S3 字节流，避免先把完整对象读入内存。
    ///
    /// # Errors
    /// 路径非法返回 [`Error::PathError`]，对象不存在返回 [`Error::NotFound`]，其他 GET 失败返回 [`Error::S3`]。
    pub async fn read_stream<P: AsRef<Path>>(
        &self,
        path: P,
    ) -> Result<impl Stream<Item = Result<Bytes>> + Send + Unpin> {
        let key = self.object_key(path.as_ref())?;
        Ok(self.get_object(&key).await?.bytes_stream().map_err(Error::http))
    }

    async fn get_object(&self, key: &str) -> Result<Response> {
        let mut url = self.client.url(key);
        if let Some(uri) = original_image_uri(url.as_str())? {
            url = Url::parse(&uri).map_err(|_| Error::invalid_object_read_url())?;
        }

        let started = Instant::now();
        let result = self.client.send(Method::GET, url, None, Body::Empty).await;
        let result = match result {
            Ok(response) => require_object(response, "NoSuchKey").await,
            Err(error) => Err(error),
        };
        record_operation("get_object_headers", started, result.is_ok());
        result
    }

    /// 在浏览器开始直传大文件前，为相对对象路径创建上传会话，可指定最终对象的 MIME 类型。
    /// 返回的上传 ID 用来签发分片 PUT 地址、完成上传或取消；文件字节由浏览器直接传给对象存储。
    ///
    /// # Errors
    /// 路径非法返回 [`Error::PathError`]；初始化请求失败或响应缺少上传 ID 时返回 [`Error::S3`]。
    pub async fn create_multipart_upload<P: AsRef<Path>>(
        &self,
        path: P,
        content_type: Option<&str>,
    ) -> Result<String> {
        let key = self.object_key(path.as_ref())?;
        let mut url = self.client.url(&key);
        url.query_pairs_mut().append_pair("uploads", "");
        let response = self.client.send(Method::POST, url, content_type, Body::Empty).await?;
        let body = require_success(response)?.text().await.map_err(Error::http)?;
        multipart::upload_id(&body)
    }

    /// 上传会话建立后，为指定分片签发有时限的 PUT 地址；浏览器应直接上传，不附加应用鉴权头。
    /// 对象存储桶的跨域策略须暴露响应 `ETag`，浏览器才能将分片凭据交回服务端用于合并。
    ///
    /// # Errors
    /// 路径非法返回 [`Error::PathError`]；序号不在 1～10000、有效期超出 1 秒至 7 天或签名失败时返回 [`Error::S3`]。
    pub async fn presign_upload_part<P: AsRef<Path>>(
        &self,
        path: P,
        upload_id: &str,
        part_number: i32,
        expires_in: Duration,
    ) -> Result<String> {
        validate_part_number(part_number)?;
        let key = self.object_key(path.as_ref())?;
        if !(Duration::from_secs(1)..=Duration::from_secs(604_800)).contains(&expires_in) {
            return Err(Error::invalid_presign_expiry());
        }

        let mut url = self.client.url(&key);
        url.query_pairs_mut()
            .append_pair("partNumber", &part_number.to_string())
            .append_pair("uploadId", upload_id);
        let request =
            self.client.request(Method::PUT, url, None, SignableBody::UnsignedPayload, Some(expires_in))?;
        Ok(request.uri().to_string())
    }

    /// 浏览器上传全部分片后，使用上传 ID 和各分片的 ETag 将它们合并为最终对象。
    /// 调用方须按序号升序提供分片；此处去除 ETag 引号，不排序也不去重。
    /// 请求发送前后均尝试使同键缓存失效，不因合并失败保留旧缓存；缓存锁中毒时跳过失效。
    ///
    /// # Errors
    /// 空白上传 ID、空分片列表、序号不在 1～10000 或去引号后为空白的 ETag 返回 [`Error::S3`]，缓存不变。
    /// 路径非法返回 [`Error::PathError`]，缓存不变；合并请求失败也返回 [`Error::S3`]。
    pub async fn complete_multipart_upload<P: AsRef<Path>>(
        &self,
        path: P,
        upload_id: &str,
        parts: Vec<UploadedPart>,
    ) -> Result<()> {
        validate_complete_parts(upload_id, &parts)?;
        let key = self.object_key(path.as_ref())?;
        self.invalidate_content(&key);

        let started = Instant::now();
        let result = self.complete_upload(&key, upload_id, &parts).await;

        self.invalidate_content(&key);
        record_operation("complete_multipart_upload", started, result.is_ok());
        result
    }

    async fn complete_upload(&self, key: &str, upload_id: &str, parts: &[UploadedPart]) -> Result<()> {
        let body = multipart::complete_request(parts)?;
        let mut url = self.client.url(key);
        url.query_pairs_mut().append_pair("uploadId", upload_id);
        let response =
            self.client.send(Method::POST, url, Some("application/xml"), Body::Bytes(&body)).await?;
        let body = require_success(response)?.text().await.map_err(Error::http)?;
        multipart::completed(&body)
    }

    /// 直传流程放弃或无法继续时按相对路径和上传 ID 取消会话，清理存储侧已上传但未合并的分片。
    /// 路径非法返回 [`Error::PathError`]，取消请求失败返回 [`Error::S3`]。
    pub async fn abort_multipart_upload<P: AsRef<Path>>(&self, path: P, upload_id: &str) -> Result<()> {
        let key = self.object_key(path.as_ref())?;
        let mut url = self.client.url(&key);
        url.query_pairs_mut().append_pair("uploadId", upload_id);
        let response = self.client.send(Method::DELETE, url, None, Body::Empty).await?;
        require_object(response, "NoSuchUpload").await?;
        Ok(())
    }

    /// 在业务流程确定不再保留文件后，按相对路径删除存储对象，先用 `HeadObject` 确认对象存在。
    /// 对象键校验通过便尝试使同键缓存失效，不因后续检查或删除失败保留旧缓存；缓存锁中毒时跳过失效。
    ///
    /// # Errors
    /// 路径非法返回 [`Error::PathError`]，缓存不变；对象已不存在返回 [`Error::NotFound`]，检查或删除失败返回 [`Error::S3`]。
    pub async fn delete<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let key = self.object_key(path.as_ref())?;
        self.invalidate_content(&key);

        let url = self.client.url(&key);
        let response = self.client.send(Method::HEAD, url.clone(), None, Body::Empty).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err(Error::NotFound);
        }
        require_success(response)?;

        let result = self.client.send(Method::DELETE, url, None, Body::Empty).await.and_then(require_success);

        self.invalidate_content(&key);
        result?;
        Ok(())
    }

    // 对象变更前后同步推进缓存代次并移除同键字节，不跨网络 await 持锁；锁中毒时跳过缓存操作。
    fn invalidate_content(&self, key: &str) {
        if let Ok(mut cache) = self.content_cache.lock() {
            cache.invalidate(key);
        }
    }

    // 读写或构造公开 URL 前统一校验相对路径并加上配置前缀，确保指向同一个 S3 对象。
    fn object_key(&self, path: &Path) -> Result<String> {
        let path = object_key_path(path)?;
        Ok(self.key_prefix.as_ref().map(|prefix| format!("{prefix}/{path}")).unwrap_or(path))
    }
}

// S3 请求或正文读取结束后记录该阶段的耗时和成功状态，不记录内容、对象键、签名或凭证。
fn record_operation(operation: &str, started: Instant, success: bool) {
    tracing::info!(
        operation,
        elapsed_ms = started.elapsed().as_secs_f64() * 1000.0,
        success,
        "storage operation completed"
    );
}

// 创建客户端前检查 bucket、签名参数、显式端点和公开基址，避免将配置错误拖到首次请求才发现。
// 解析出的公开基址供后续拼接对象 URL；配置不合法返回 InvalidConfig。
fn validate_config(config: &S3StorageConfig) -> Result<Url> {
    for (name, value) in [
        ("bucket", config.bucket.as_str()),
        ("region", config.region.as_str()),
        ("access_key_id", config.access_key_id.as_str()),
        ("secret_access_key", config.secret_access_key.as_str()),
    ] {
        if is_blank_or_padded(value) {
            return Err(Error::blank_config_field(name));
        }
    }

    if config.endpoint.as_deref().is_some_and(|endpoint| !is_valid_endpoint(endpoint)) {
        return Err(Error::invalid_endpoint_scheme());
    }
    if config.session_token.as_ref().is_some_and(|token| is_blank_or_padded(token)) {
        return Err(Error::invalid_session_token());
    }

    public_base_url(&config.public_base_url)
}

// 发合并请求前检查上传 ID 及每个分片的序号和 ETag，拒绝空清单；不负责排序或去重。
fn validate_complete_parts(upload_id: &str, parts: &[UploadedPart]) -> Result<()> {
    if upload_id.trim().is_empty() {
        return Err(Error::empty_multipart_upload_id());
    }
    if parts.is_empty() {
        return Err(Error::empty_multipart_parts());
    }
    for part in parts {
        part.validate()?;
    }
    Ok(())
}

// 预签名和合并使用同一 S3 分片号范围（1～10000），避免签出无法合并的分片。
fn validate_part_number(part_number: i32) -> Result<()> {
    if !(MIN_PART_NUMBER..=MAX_PART_NUMBER).contains(&part_number) {
        return Err(Error::invalid_part_number());
    }
    Ok(())
}

// 自定义 API 端点和公开基址共用协议检查；主机及查询参数等限制由各自入口判断。
fn is_http_scheme(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

// 在装配客户端时解析公开基址，去掉路径末尾斜杠供对象键拼接；拒绝带查询或片段的基址，
// 避免把基址参数或锚点错误地传给每个公开对象 URL。
fn public_base_url(value: &str) -> Result<Url> {
    let mut url = Url::parse(value).map_err(|_| Error::malformed_public_url())?;
    if !is_http_scheme(&url) || url.host_str().is_none() || url.query().is_some() || url.fragment().is_some()
    {
        return Err(Error::invalid_public_url());
    }

    let path = url.path().trim_end_matches('/').to_string();
    url.set_path(&path);
    Ok(url)
}

// 创建客户端前确认自定义端点有可连接的主机以及 HTTP(S) 协议；不套用公开基址额外的限制。
fn is_valid_endpoint(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    is_http_scheme(&url) && url.host_str().is_some_and(|host| !host.is_empty())
}

fn require_success(response: Response) -> Result<Response> {
    let status = response.status();
    if !status.is_success() {
        return Err(Error::http_status(status));
    }
    Ok(response)
}

async fn require_object(response: Response, missing_code: &str) -> Result<Response> {
    if response.status() != StatusCode::NOT_FOUND {
        return require_success(response);
    }
    let body = response.text().await.map_err(Error::http)?;
    if multipart::has_error_code(&body, missing_code) {
        return Err(Error::NotFound);
    }
    Err(Error::http_status(StatusCode::NOT_FOUND))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::net::SocketAddr;

    use axum::Router;
    use axum::body::{Body as HttpBody, to_bytes};
    use axum::extract::Request;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use super::*;

    const TEST_BUCKET: &str = "erp-assets";
    const TEST_PREFIX: &str = "tenant-a/uploads";
    const TEST_PUBLIC_BASE_URL: &str = "https://cdn.example.com/assets";

    struct MockS3 {
        addr: SocketAddr,
        requests: mpsc::UnboundedReceiver<http::Request<Bytes>>,
        task: JoinHandle<()>,
    }

    impl MockS3 {
        async fn start(responses: &[(StatusCode, &'static str)]) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let responses = Arc::new(Mutex::new(VecDeque::from(responses.to_vec())));
            let (sender, requests) = mpsc::unbounded_channel();
            let app = Router::new().fallback(move |request: Request| {
                let sender = sender.clone();
                let responses = responses.clone();
                async move {
                    let (parts, body) = request.into_parts();
                    let body = to_bytes(body, 1024 * 1024).await.unwrap();
                    sender.send(http::Request::from_parts(parts, body)).unwrap();
                    let (status, body) =
                        responses.lock().unwrap().pop_front().unwrap_or((StatusCode::OK, ""));
                    http::Response::builder().status(status).body(HttpBody::from(body)).unwrap()
                }
            });
            let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            Self { addr, requests, task }
        }

        fn request(&mut self) -> http::Request<Bytes> {
            self.requests.try_recv().expect("应捕获一个 S3 请求")
        }
    }

    impl Drop for MockS3 {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn test_config() -> S3StorageConfig {
        S3StorageConfig::new(
            TEST_BUCKET,
            "us-east-1",
            "test-access-key",
            "test-secret-key",
            TEST_PUBLIC_BASE_URL,
        )
        .with_key_prefix(TEST_PREFIX)
        .with_force_path_style(true)
    }

    async fn test_storage(responses: &[(StatusCode, &'static str)]) -> (S3Storage, MockS3) {
        let mock = MockS3::start(responses).await;
        let storage = S3Storage::new(test_config().with_endpoint(format!("http://{}", mock.addr))).unwrap();
        (storage, mock)
    }

    // 捕获客户端生成的 PUT，验证 bucket 和前缀正确，并确保上传正文与已校验 MIME 原样送出。
    #[tokio::test]
    async fn saves_object_with_configured_prefix() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;

        storage.save_with_content_type("images/example.png", b"image-bytes", Some("image/png")).await?;

        let request = mock.request();
        assert_eq!(request.method(), "PUT");
        assert_eq!(request.uri().path(), "/erp-assets/tenant-a/uploads/images/example.png");
        assert_eq!(request.body().as_ref(), b"image-bytes");
        assert_eq!(request.headers().get("content-type").unwrap(), "image/png");
        Ok(())
    }

    // 以捕获的 GET 确认读取沿用保存时的 bucket 和键前缀，不会查到另一个对象。
    #[tokio::test]
    async fn reads_object_with_configured_prefix() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;

        let content = storage.read("images/example.png").await?;

        let request = mock.request();
        assert!(content.is_empty());
        assert_eq!(request.method(), "GET");
        assert_eq!(request.uri().path(), "/erp-assets/tenant-a/uploads/images/example.png");
        Ok(())
    }

    #[tokio::test]
    async fn maps_only_missing_keys_to_not_found() -> Result<()> {
        let (storage, _mock) = test_storage(&[
            (StatusCode::NOT_FOUND, "<Error><Code>NoSuchKey</Code></Error>"),
            (StatusCode::NOT_FOUND, "<Error><Code>NoSuchBucket</Code></Error>"),
        ])
        .await;

        assert!(matches!(storage.read("missing.jpg").await, Err(Error::NotFound)));
        assert!(matches!(storage.read("missing.jpg").await, Err(Error::S3(_))));
        Ok(())
    }

    #[tokio::test]
    async fn retries_stream_upload_from_start_and_reads_it_as_chunks() -> Result<()> {
        use std::io::Write;

        let (storage, mut mock) = test_storage(&[
            (StatusCode::SERVICE_UNAVAILABLE, ""),
            (StatusCode::OK, ""),
            (StatusCode::OK, "workbook"),
        ])
        .await;
        let mut file = tempfile::NamedTempFile::new()?;
        file.write_all(b"workbook")?;
        storage.save_file_with_content_type("imports/中 文+%.xlsx", file.path(), None).await?;

        for _ in 0..2 {
            let put = mock.request();
            assert_eq!(put.method(), Method::PUT);
            assert_eq!(
                put.uri().path(),
                "/erp-assets/tenant-a/uploads/imports/%E4%B8%AD%20%E6%96%87%2B%25.xlsx"
            );
            assert_eq!(put.headers()["content-length"], "8");
            assert_eq!(put.body().as_ref(), b"workbook");
        }
        let chunks: Vec<Bytes> = storage.read_stream("imports/中 文+%.xlsx").await?.try_collect().await?;
        assert_eq!(chunks.concat(), b"workbook");
        Ok(())
    }

    // COS 原图参数参与签名，且请求保留对象路径的百分号编码。
    #[tokio::test]
    async fn reads_cos_original_image_with_signed_query() -> Result<()> {
        let mut mock = MockS3::start(&[]).await;
        let host = "cos.ap-guangzhou.myqcloud.com";
        let mut config = test_config().with_endpoint(format!("http://{host}:{}", mock.addr.port()));
        config.region = "ap-guangzhou".into();
        let mut storage = S3Storage::new(config)?;
        storage.client.resolve_test_host(host, mock.addr)?;

        storage.read_immutable("receipts/bank copy.png", "registered-fingerprint").await?;

        let request = mock.request();
        assert_eq!(request.method(), "GET");
        assert_eq!(request.uri().path(), "/erp-assets/tenant-a/uploads/receipts/bank%20copy.png");
        assert_eq!(request.uri().query(), Some("ci-process=originImage"));
        assert!(request.headers().get("authorization").is_some());
        Ok(())
    }

    // 先确认成功读取发出 GET，再用同一指纹重读，并检查缓存入口仍拒绝含父目录的路径。
    #[tokio::test]
    async fn immutable_content_reuses_only_a_successful_get() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;
        assert_eq!(storage.read_immutable("images/private.png", "current-hmac").await?, Vec::<u8>::new());
        let request = mock.request();
        assert_eq!(request.method(), "GET");
        assert_eq!(storage.read_immutable("images/private.png", "current-hmac").await?, Vec::<u8>::new());

        let rejected = storage.read_immutable("../images/private.png", "current-hmac").await;
        assert!(matches!(rejected, Err(Error::PathError(_))));
        assert!(mock.requests.try_recv().is_err());
        Ok(())
    }

    // 预填同键旧字节，验证转移所有权的上传发送新正文，并在请求结束后不再命中旧缓存。
    #[tokio::test]
    async fn owned_upload_invalidates_previous_content() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;
        let key = storage.object_key(Path::new("images/private.png"))?;
        storage.content_cache.lock().unwrap().insert(key.clone(), "old".into(), b"old", Instant::now());

        storage
            .save_owned_with_content_type("images/private.png", b"new".to_vec(), Some("image/png"))
            .await?;

        let request = mock.request();
        assert_eq!(request.method(), "PUT");
        assert_eq!(request.body().as_ref(), b"new");
        assert_eq!(storage.content_cache.lock().unwrap().read(&key, "old", Instant::now()), None);
        Ok(())
    }

    // 验证公开 CDN 地址保留基址路径和对象键前缀，并按路径段编码中文和空格。
    #[test]
    fn builds_public_url_from_complete_object_key() -> Result<()> {
        let mut config = test_config();
        config.public_base_url.push('/');
        let storage = S3Storage::new(config)?;

        let url = storage.public_url("images/中 文.png")?;
        assert_eq!(url, "https://cdn.example.com/assets/tenant-a/uploads/images/%E4%B8%AD%20%E6%96%87.png");
        Ok(())
    }

    // 验证上传入口拒绝含父目录的路径，防止绕过对象键的相对路径约定。
    #[tokio::test]
    async fn rejects_parent_directory_object_key() -> Result<()> {
        let storage = S3Storage::new(test_config())?;
        let result = storage.save_with_content_type("../escaped.txt", b"escaped", None).await;
        assert!(matches!(result, Err(Error::PathError(_))));
        Ok(())
    }

    // 用空 bucket 验证启动时即拒绝不完整配置，不把错误留到首个 S3 请求。
    #[test]
    fn rejects_incomplete_s3_config() {
        let result = S3Storage::new(S3StorageConfig::new(
            "",
            "us-east-1",
            "access-key",
            "secret-key",
            "https://cdn.example.com",
        ));

        assert!(matches!(result, Err(Error::InvalidConfig(_))));
    }

    // 确认基本配置可叠加兼容端点、键前缀和 path-style 设置，且未提供的 session token 保持空缺。
    #[test]
    fn storage_config_constructor_sets_required_fields() {
        let config = S3StorageConfig::new(
            TEST_BUCKET,
            "us-east-1",
            "access-key",
            "secret-key",
            "https://cdn.example.com",
        )
        .with_endpoint("https://s3.example.com")
        .with_key_prefix(TEST_PREFIX)
        .with_force_path_style(true);

        assert_eq!(config.bucket, TEST_BUCKET);
        assert_eq!(config.endpoint.as_deref(), Some("https://s3.example.com"));
        assert_eq!(config.key_prefix.as_deref(), Some(TEST_PREFIX));
        assert!(config.force_path_style);
        assert!(config.session_token.is_none());
    }

    #[test]
    fn builds_default_virtual_host_and_custom_ip_path_style() -> Result<()> {
        let config = test_config().with_force_path_style(false);
        let storage = S3Storage::new(config.clone())?;
        assert_eq!(
            storage.client.url("path/file").as_str(),
            "https://erp-assets.s3.us-east-1.amazonaws.com/path/file"
        );

        let storage = S3Storage::new(config.with_endpoint("http://127.0.0.1:9000/api"))?;
        assert_eq!(
            storage.client.url("path/file").as_str(),
            "http://127.0.0.1:9000/api/erp-assets/path/file"
        );
        Ok(())
    }

    // 捕获分片初始化的 POST，确认直传会话与普通上传使用相同的对象键前缀。
    #[tokio::test]
    async fn creates_multipart_upload_with_configured_prefix() -> Result<()> {
        let (storage, mut mock) = test_storage(&[(
            StatusCode::OK,
            "<InitiateMultipartUploadResult><UploadId>upload-id</UploadId></InitiateMultipartUploadResult>",
        )])
        .await;

        let upload_id =
            storage.create_multipart_upload("imports/req-1.xlsx", Some("application/octet-stream")).await?;

        let request = mock.request();
        assert_eq!(upload_id, "upload-id");
        assert_eq!(request.method(), "POST");
        assert_eq!(request.uri().path(), "/erp-assets/tenant-a/uploads/imports/req-1.xlsx");
        assert_eq!(request.uri().query(), Some("uploads="));
        assert_eq!(request.headers()["content-type"], "application/octet-stream");
        Ok(())
    }

    #[tokio::test]
    async fn completes_multipart_upload_with_explicit_parts_and_escaped_etags() -> Result<()> {
        let (storage, mut mock) = test_storage(&[(
            StatusCode::OK,
            r#"<CompleteMultipartUploadResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><ETag>result</ETag></CompleteMultipartUploadResult>"#,
        )])
        .await;

        storage
            .complete_multipart_upload(
                "imports/req-1.xlsx",
                "upload-id",
                vec![UploadedPart { part_number: 3, etag: "\"etag&3\"".to_string() }],
            )
            .await?;

        let request = mock.request();
        assert_eq!(request.method(), "POST");
        let body = std::str::from_utf8(request.body()).unwrap();
        assert!(body.contains("<PartNumber>3</PartNumber>"));
        assert!(body.contains("<ETag>etag&amp;3</ETag>"));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_complete_error_inside_success_status() -> Result<()> {
        let (storage, mut mock) =
            test_storage(&[(StatusCode::OK, " \n<Error><Code>InvalidPart</Code></Error>")]).await;
        let result = storage
            .complete_multipart_upload(
                "imports/req-1.xlsx",
                "upload-id",
                vec![UploadedPart { part_number: 1, etag: "etag-1".to_string() }],
            )
            .await;
        assert!(matches!(result, Err(Error::S3(_))));
        assert_eq!(mock.request().method(), Method::POST);
        Ok(())
    }

    // 捕获取消会话的 DELETE，确认清理的是带配置前缀的目标对象所对应的分片。
    #[tokio::test]
    async fn aborts_multipart_upload() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;

        storage.abort_multipart_upload("imports/req-1.xlsx", "upload-id").await?;

        let request = mock.request();
        assert_eq!(request.method(), "DELETE");
        assert_eq!(request.uri().path(), "/erp-assets/tenant-a/uploads/imports/req-1.xlsx");
        assert_eq!(request.uri().query(), Some("uploadId=upload-id"));
        Ok(())
    }

    // 在本地验证预签名地址绑定上传 ID 和分片号。
    #[tokio::test]
    async fn presigns_upload_part_without_network() -> Result<()> {
        let mut config = test_config();
        config.session_token = Some("temporary+/token".into());
        let storage = S3Storage::new(config)?;

        let url = storage
            .presign_upload_part("imports/req-1.xlsx", "upload-id", 2, Duration::from_secs(7200))
            .await?;

        let query: std::collections::HashMap<_, _> =
            Url::parse(&url).unwrap().query_pairs().into_owned().collect();
        assert_eq!(query["partNumber"], "2");
        assert_eq!(query["uploadId"], "upload-id");
        assert_eq!(query["X-Amz-Security-Token"], "temporary+/token");
        assert_eq!(query["X-Amz-SignedHeaders"], "host");
        assert_eq!(query["X-Amz-Signature"].len(), 64);
        Ok(())
    }

    // 验证没有任何分片可提交的会话会在合并前被拒绝。
    #[tokio::test]
    async fn rejects_complete_with_empty_parts() -> Result<()> {
        let storage = S3Storage::new(test_config())?;
        let result = storage.complete_multipart_upload("imports/req-1.xlsx", "upload-id", vec![]).await;
        assert!(matches!(result, Err(Error::S3(_))));
        Ok(())
    }

    // 用序号 0 验证预签名不会为超出 S3 序号范围的分片生成 PUT 地址。
    #[tokio::test]
    async fn rejects_presign_with_invalid_part_number() -> Result<()> {
        let storage = S3Storage::new(test_config())?;
        let result =
            storage.presign_upload_part("imports/req-1.xlsx", "upload-id", 0, Duration::from_secs(60)).await;
        assert!(matches!(result, Err(Error::S3(_))));
        Ok(())
    }

    // 分别传入空白上传 ID、非法序号和空白 ETag，确认合并在本地拒绝，客户端不发送任何请求。
    #[tokio::test]
    async fn rejects_complete_with_invalid_upload_id_or_parts() -> Result<()> {
        let (storage, mut mock) = test_storage(&[]).await;

        let result = storage
            .complete_multipart_upload(
                "imports/req-1.xlsx",
                "  ",
                vec![UploadedPart { part_number: 1, etag: "etag-1".to_string() }],
            )
            .await;
        assert!(matches!(result, Err(Error::S3(_))));

        let result = storage
            .complete_multipart_upload(
                "imports/req-1.xlsx",
                "upload-id",
                vec![UploadedPart { part_number: 0, etag: "etag-1".to_string() }],
            )
            .await;
        assert!(matches!(result, Err(Error::S3(_))));

        let result = storage
            .complete_multipart_upload(
                "imports/req-1.xlsx",
                "upload-id",
                vec![UploadedPart { part_number: 1, etag: "  ".to_string() }],
            )
            .await;
        assert!(matches!(result, Err(Error::S3(_))));

        assert!(mock.requests.try_recv().is_err());
        Ok(())
    }
}

use std::path::Path;
use std::time::{Duration, SystemTime};

use aws_credential_types::Credentials;
use aws_sigv4::http_request::{
    PayloadChecksumKind, PercentEncodingMode, SignableBody, SignableRequest, SignatureLocation,
    SigningSettings, UriPathNormalizationMode, sign,
};
use aws_sigv4::sign::v4;
use aws_smithy_runtime_api::client::identity::Identity;
use bytes::Bytes;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::{Client, Method, Response, StatusCode};
use url::{Host, Url};

use crate::s3::S3StorageConfig;
use crate::{Error, Result};

const S3_SEGMENT_ENCODING: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');
const OBJECT_KEY_ENCODING: &AsciiSet = &S3_SEGMENT_ENCODING.remove(b'/');

#[derive(Clone)]
pub(super) struct S3Client {
    http: Client,
    bucket_url: Url,
    region: String,
    identity: Identity,
}

#[derive(Clone, Copy)]
pub(super) enum Body<'a> {
    Empty,
    Bytes(&'a Bytes),
    File(&'a Path),
}

impl S3Client {
    pub(super) fn new(config: S3StorageConfig) -> Result<Self> {
        let bucket_url = bucket_url(&config)?;
        let identity = Credentials::new(
            config.access_key_id,
            config.secret_access_key,
            config.session_token,
            None,
            "erp-config",
        )
        .into();
        let http = http_client().build().map_err(Error::http)?;
        Ok(Self { http, bucket_url, region: config.region, identity })
    }

    #[cfg(test)]
    pub(super) fn resolve_test_host(&mut self, host: &str, address: std::net::SocketAddr) -> Result<()> {
        self.http = http_client().resolve(host, address).build().map_err(Error::http)?;
        Ok(())
    }

    pub(super) fn url(&self, key: &str) -> Url {
        let mut url = self.bucket_url.clone();
        if !key.is_empty() {
            let key = utf8_percent_encode(key, OBJECT_KEY_ENCODING);
            url.set_path(&format!("{}/{}", url.path().trim_end_matches('/'), key));
        }
        url
    }

    pub(super) fn request(
        &self,
        method: Method,
        url: Url,
        content_type: Option<&str>,
        body: SignableBody<'_>,
        expires_in: Option<Duration>,
    ) -> Result<http::Request<()>> {
        let mut request = http::Request::builder().method(method).uri(url.as_str());
        if let Some(content_type) = content_type {
            request = request.header(CONTENT_TYPE, content_type);
        }
        let mut request = request.body(()).map_err(Error::s3)?;
        let mut settings = SigningSettings::default();
        settings.percent_encoding_mode = PercentEncodingMode::Single;
        settings.uri_path_normalization_mode = UriPathNormalizationMode::Disabled;
        if let Some(expires_in) = expires_in {
            settings.signature_location = SignatureLocation::QueryParams;
            settings.expires_in = Some(expires_in);
        } else {
            settings.payload_checksum_kind = PayloadChecksumKind::XAmzSha256;
        }

        let params = v4::SigningParams::builder()
            .identity(&self.identity)
            .region(&self.region)
            .name("s3")
            .time(SystemTime::now())
            .settings(settings)
            .build()
            .map_err(Error::s3)?;
        let signable = SignableRequest::new(
            request.method().as_str(),
            url.as_str(),
            content_type.map(|value| (CONTENT_TYPE.as_str(), value)).into_iter(),
            body,
        )
        .map_err(Error::s3)?;
        let (instructions, _) = sign(signable, &params.into()).map_err(Error::s3)?.into_parts();
        instructions.apply_to_request_http1x(&mut request);
        Ok(request)
    }

    pub(super) async fn send(
        &self,
        method: Method,
        url: Url,
        content_type: Option<&str>,
        body: Body<'_>,
    ) -> Result<Response> {
        // 创建和合并会话的结果可能已提交，收到不明确的响应时不自动重放 POST。
        let mut retry_delays = [Duration::from_millis(100), Duration::from_millis(200)].into_iter();
        loop {
            let payload = match body {
                Body::Empty => SignableBody::empty(),
                Body::Bytes(bytes) => SignableBody::Bytes(bytes),
                Body::File(_) => SignableBody::UnsignedPayload,
            };
            let (request, _) =
                self.request(method.clone(), url.clone(), content_type, payload, None)?.into_parts();
            let request = self.http.request(request.method, url.clone()).headers(request.headers);
            let request = match body {
                Body::Empty => request,
                Body::Bytes(bytes) => request.body(bytes.clone()),
                Body::File(path) => {
                    let file = tokio::fs::File::open(path).await.map_err(Error::s3)?;
                    let size = file.metadata().await.map_err(Error::s3)?.len();
                    request.header(CONTENT_LENGTH, size).body(file)
                },
            };

            let result = request.send().await;
            let retryable = match &result {
                Ok(response) => matches!(
                    response.status(),
                    StatusCode::TOO_MANY_REQUESTS
                        | StatusCode::INTERNAL_SERVER_ERROR
                        | StatusCode::BAD_GATEWAY
                        | StatusCode::SERVICE_UNAVAILABLE
                        | StatusCode::GATEWAY_TIMEOUT
                ),
                Err(error) => error.is_connect() || error.is_timeout() || error.is_request(),
            };
            if retryable
                && method != Method::POST
                && let Some(delay) = retry_delays.next()
            {
                tokio::time::sleep(delay).await;
                continue;
            }
            return result.map_err(Error::http);
        }
    }
}

fn http_client() -> reqwest::ClientBuilder {
    Client::builder()
        .use_rustls_tls()
        .tls_built_in_webpki_certs(false)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(Duration::from_secs(3))
}

fn bucket_url(config: &S3StorageConfig) -> Result<Url> {
    let mut url = match &config.endpoint {
        Some(endpoint) => Url::parse(endpoint),
        None => {
            let suffix = match config.region.as_str() {
                region if region.starts_with("cn-") => "amazonaws.com.cn",
                region if region.starts_with("us-iso-") => "c2s.ic.gov",
                region if region.starts_with("us-isob-") => "sc2s.sgov.gov",
                region if region.starts_with("us-isof-") => "csp.hci.ic.gov",
                region if region.starts_with("eu-isoe-") => "cloud.adc-e.uk",
                region if region.starts_with("eusc-") => "amazonaws.eu",
                _ => "amazonaws.com",
            };
            Url::parse(&format!("https://s3.{}.{suffix}", config.region))
        },
    }
    .map_err(|_| Error::invalid_endpoint_scheme())?;
    let virtual_hosted = !config.force_path_style
        && config.bucket.len() >= 3
        && config.bucket.len() <= 63
        && config.bucket.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
        && config.bucket.parse::<std::net::IpAddr>().is_err()
        && (url.scheme() == "http" || !config.bucket.contains('.'));
    if virtual_hosted && let Some(Host::Domain(host)) = url.host() {
        url.set_host(Some(&format!("{}.{host}", config.bucket)))
            .map_err(|_| Error::invalid_endpoint_scheme())?;
    } else {
        let bucket = utf8_percent_encode(&config.bucket, S3_SEGMENT_ENCODING);
        url.set_path(&format!("{}/{bucket}", url.path().trim_end_matches('/')));
    }
    url.set_fragment(None);
    Ok(url)
}

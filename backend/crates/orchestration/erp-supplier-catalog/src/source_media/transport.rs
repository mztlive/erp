//! 按供应商提供的图片链接下载，限制请求时长和响应体大小。

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::{Client, Url};
use tokio::time::timeout;

use super::{DownloadedSourceImage, SourceImageTransport};
use crate::{Error, Result};

pub(super) const MAX_SOURCE_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// 直接读取供应商的公网 HTTP/HTTPS 图片链接，禁用重定向并校验 DNS 解析为公网 IP。
pub struct HttpSourceImages {
    client: Client,
}

struct PublicDnsResolver;

impl Resolve for PublicDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addrs = tokio::net::lookup_host((name.as_str(), 0))
                .await
                .map_err(|err| Box::new(err) as Box<dyn std::error::Error + Send + Sync>)?
                .collect::<Vec<_>>();
            if addrs.is_empty() || addrs.iter().any(|addr| !is_public_ip(addr.ip())) {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "blocked non-public ip address",
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

impl HttpSourceImages {
    /// 创建可复用的图片下载客户端。
    ///
    /// 无；无需登记图片域名。
    ///
    /// 不执行网络请求的来源读取器。
    ///
    /// HTTP 客户端初始化失败时返回错误。
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(Arc::new(PublicDnsResolver))
            .connect_timeout(Duration::from_secs(5))
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|_| crate::errors::messages::source_media::source_image_failed())?;
        Ok(Self { client })
    }

    async fn fetch(&self, value: &str) -> Result<DownloadedSourceImage> {
        read_response(&self.client, source_url(value)?).await
    }
}

#[async_trait]
impl SourceImageTransport for HttpSourceImages {
    async fn download(&self, url: &str) -> Result<DownloadedSourceImage> {
        timeout(REQUEST_TIMEOUT, self.fetch(url))
            .await
            .map_err(|_| crate::errors::messages::source_media::supplier_image_read_blocked())?
    }
}

async fn read_response(client: &Client, url: Url) -> Result<DownloadedSourceImage> {
    let mut response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|_| crate::errors::messages::source_media::supplier_image_failed())?;
    if !response.status().is_success() {
        return Err(crate::errors::messages::source_media::supplier_image_blocked());
    }
    if response.content_length().is_some_and(|length| length > u64::from(10_u32 * 1024 * 1024)) {
        return Err(image_size_error());
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned);
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| read_error())? {
        if bytes.len().saturating_add(chunk.len()) > MAX_SOURCE_IMAGE_BYTES {
            return Err(image_size_error());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(DownloadedSourceImage { bytes, content_type })
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    let is_benchmark = octets[0] == 198 && (octets[1] & 0b1111_1110) == 18;
    let is_doc = (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113);
    let is_ietf_protocol = octets[0] == 192 && octets[1] == 0 && octets[2] == 0;
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || is_cgnat
        || is_benchmark
        || is_doc
        || is_ietf_protocol
        || octets[0] >= 240)
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_public_ipv4(mapped);
    }
    let segments = ip.segments();
    let is_ula = (segments[0] & 0xfe00) == 0xfc00;
    let is_link_local = (segments[0] & 0xffc0) == 0xfe80;
    let is_doc = segments[0] == 0x2001 && segments[1] == 0x0db8;
    !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || is_ula || is_link_local || is_doc)
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

fn is_blocked_domain(host: &str) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    lower.is_empty()
        || lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower.parse::<IpAddr>().is_ok_and(|ip| !is_public_ip(ip))
}

fn source_url(value: &str) -> Result<Url> {
    let url = Url::parse(value)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or_else(crate::errors::messages::source_media::supplier_image_invalid)?;
    let valid_host = url.host_str().is_some_and(|raw| {
        let host = raw.trim_start_matches('[').trim_end_matches(']');
        if let Ok(ip) = host.parse::<IpAddr>() { is_public_ip(ip) } else { !is_blocked_domain(host) }
    });
    if !valid_host {
        return Err(crate::errors::messages::source_media::supplier_image_invalid());
    }
    Ok(url)
}

fn image_size_error() -> Error {
    crate::errors::messages::source_media::supplier_product_exceeded()
}

fn read_error() -> Error {
    crate::errors::messages::source_media::supplier_image_failed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_links_need_no_host_registration_and_preserve_signed_queries() {
        for value in [
            "https://cdn.example.com/p.png?signature=one%2Ftwo&expires=123",
            "http://other.example.com:8080/p.png",
            "https://cdn.example.com:444/p.png",
            "https://93.184.216.34/p.png",
        ] {
            assert_eq!(source_url(value).unwrap().as_str(), value);
        }
    }

    #[test]
    fn private_loopback_and_non_http_links_are_rejected() {
        for value in [
            "",
            "relative/image.png",
            "https://",
            "file:///image.png",
            "ftp://cdn.example.com/p.png",
            "http://127.0.0.1:8080/p.png",
            "http://10.2.1.1/p.png",
            "http://169.254.169.254/latest",
            "http://100.64.0.1/p.png",
            "http://[::1]:8080/p.png",
            "http://[::ffff:127.0.0.1]/p.png",
            "http://localhost/p.png",
            "http://service.internal/p.png",
        ] {
            assert!(matches!(source_url(value), Err(Error::ValidationError(_))), "{value}");
        }
    }
}

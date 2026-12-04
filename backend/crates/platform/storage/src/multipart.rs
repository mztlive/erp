use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, UploadedPart};

#[derive(Deserialize)]
enum MultipartResponse {
    InitiateMultipartUploadResult {
        #[serde(rename = "UploadId", default)]
        upload_id: String,
    },
    CompleteMultipartUploadResult {},
    Error {
        #[serde(rename = "Code", default)]
        code: String,
    },
}

#[derive(Serialize)]
#[serde(rename = "CompleteMultipartUpload")]
struct CompleteUpload<'a> {
    #[serde(rename = "Part")]
    parts: Vec<Part<'a>>,
}

#[derive(Serialize)]
struct Part<'a> {
    #[serde(rename = "PartNumber")]
    number: i32,
    #[serde(rename = "ETag")]
    etag: &'a str,
}

pub(super) fn complete_request(parts: &[UploadedPart]) -> Result<Bytes> {
    let parts =
        parts.iter().map(|part| Part { number: part.part_number, etag: part.normalized_etag() }).collect();
    quick_xml::se::to_string(&CompleteUpload { parts }).map(Bytes::from).map_err(Error::s3)
}

pub(super) fn upload_id(body: &str) -> Result<String> {
    match parse_response(body)? {
        MultipartResponse::InitiateMultipartUploadResult { upload_id } if !upload_id.trim().is_empty() => {
            Ok(upload_id)
        },
        MultipartResponse::InitiateMultipartUploadResult { .. } => Err(Error::missing_multipart_upload_id()),
        _ => Err(Error::invalid_multipart_response()),
    }
}

pub(super) fn completed(body: &str) -> Result<()> {
    // S3 可以在发送 HTTP 200 后以 XML Error 表示合并失败。
    match parse_response(body)? {
        MultipartResponse::CompleteMultipartUploadResult {} => Ok(()),
        _ => Err(Error::invalid_multipart_response()),
    }
}

pub(super) fn has_error_code(body: &str, expected: &str) -> bool {
    matches!(parse_response(body), Ok(MultipartResponse::Error { code }) if code == expected)
}

fn parse_response(body: &str) -> Result<MultipartResponse> {
    quick_xml::de::from_str(body).map_err(|_| Error::invalid_multipart_response())
}

//! 在临时文件中保留工作簿原文，让 ZIP 解析与归档共用一次有界写入。

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use erp_catalog::MAX_PRODUCT_IMPORT_FILE_BYTES;
use futures_util::TryStreamExt;
use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempPath};
use tokio::io::AsyncWriteExt;

use super::ProductImportProcess;
use super::parse::{ParsedProductSheet, parse_product_quote_reader};
use crate::errors::messages::product_import as feedback;
use crate::{Error, Result};

/// 商品工作簿分块上传缓存；超过文件上限时停止写入，丢弃时自动移除临时文件。
pub struct ProductWorkbookUpload {
    file: tokio::fs::File,
    path: TempPath,
    bytes: u64,
    digest: Sha256,
    signature: [u8; 2],
}

impl ProductWorkbookUpload {
    /// 创建仅供本次上传使用的临时文件。
    pub async fn new() -> Result<Self> {
        let (file, path) = tokio::task::spawn_blocking(NamedTempFile::new)
            .await
            .map_err(temporary_file_error)?
            .map_err(temporary_file_error)?
            .into_parts();
        Ok(Self {
            file: tokio::fs::File::from_std(file),
            path,
            bytes: 0,
            digest: Sha256::new(),
            signature: [0; 2],
        })
    }

    /// 写入一个上传分块，保留实际大小和流式计算的内容指纹。
    pub async fn write_chunk(&mut self, chunk: &[u8]) -> Result<()> {
        let size = self.bytes.saturating_add(chunk.len() as u64);
        if size > MAX_PRODUCT_IMPORT_FILE_BYTES {
            return Err(Error::ValidationError(feedback::XLSX_FILE_EXCEEDED.into()));
        }
        if self.bytes < 2 {
            let start = self.bytes as usize;
            let count = chunk.len().min(2 - start);
            self.signature[start..start + count].copy_from_slice(&chunk[..count]);
        }
        self.file.write_all(chunk).await.map_err(temporary_file_error)?;
        self.bytes = size;
        self.digest.update(chunk);
        Ok(())
    }

    pub(super) async fn finish(mut self, expected_bytes: Option<u64>) -> Result<WorkbookFile> {
        if expected_bytes.is_some_and(|size| size != self.bytes) {
            return Err(feedback::file_mismatch());
        }
        if self.bytes < 4 || &self.signature != b"PK" {
            return Err(feedback::read_unreadable());
        }
        self.file.flush().await.map_err(temporary_file_error)?;
        Ok(WorkbookFile {
            path: Arc::new(self.path),
            bytes: self.bytes,
            digest: hex::encode(self.digest.finalize()),
        })
    }
}

/// 已完成写入的工作簿，拥有临时文件直到解析、上传及媒体提取结束。
#[derive(Debug, Clone)]
pub(super) struct WorkbookFile {
    path: Arc<TempPath>,
    pub bytes: u64,
    pub digest: String,
}

impl WorkbookFile {
    pub(super) fn path(&self) -> &Path {
        self.path.as_ref().as_ref()
    }

    pub(super) async fn parse(&self) -> Result<ParsedProductSheet> {
        let file = self.clone();
        tokio::task::spawn_blocking(move || {
            let input = File::open(file.path()).map_err(temporary_file_error)?;
            parse_product_quote_reader(input)
        })
        .await
        .map_err(|_| feedback::parse_import_file_failed())?
    }
}

impl ProductImportProcess {
    // 直传合并与旧任务回退都逐块下载。直传使用申报长度作为更小的写入上限。
    pub(super) async fn download_workbook(
        &self,
        object_key: &str,
        expected_bytes: Option<u64>,
    ) -> Result<WorkbookFile> {
        let mut stream = self.storage.read_stream(object_key).await.map_err(|error| match error {
            storage::Error::NotFound if expected_bytes.is_some() => feedback::file_not_found(),
            storage::Error::NotFound => feedback::import_file_not_found(),
            error => object_read_error(error),
        })?;
        let mut upload = ProductWorkbookUpload::new().await?;
        while let Some(chunk) = stream.try_next().await.map_err(object_read_error)? {
            if expected_bytes.is_some_and(|size| upload.bytes.saturating_add(chunk.len() as u64) > size) {
                return Err(feedback::file_mismatch());
            }
            upload.write_chunk(&chunk).await?;
        }
        upload.finish(expected_bytes).await
    }
}

fn object_read_error(error: impl std::fmt::Display) -> Error {
    Error::Internal(crate::errors::formatting::product_import!(read_import_failed, error = error))
}

pub(super) fn temporary_file_error(error: impl std::fmt::Display) -> Error {
    Error::Internal(crate::errors::formatting::product_import!(temporary_file_failed, error = error))
}

#[cfg(test)]
pub(super) async fn test_workbook(bytes: &[u8]) -> WorkbookFile {
    let mut writer = ProductWorkbookUpload::new().await.unwrap();
    writer.write_chunk(bytes).await.unwrap();
    writer.finish(None).await.unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn chunked_upload_preserves_bytes_digest_and_lifetime() {
        let mut writer = ProductWorkbookUpload::new().await.unwrap();
        writer.write_chunk(b"P").await.unwrap();
        writer.write_chunk(b"Ktest").await.unwrap();
        let file = writer.finish(Some(6)).await.unwrap();
        let path = file.path().to_path_buf();
        assert_eq!(std::fs::read(&path).unwrap(), b"PKtest");
        assert_eq!(file.digest, hex::encode(Sha256::digest(b"PKtest")));
        drop(file);
        assert!(!path.try_exists().unwrap());
    }

    #[tokio::test]
    async fn upload_rejects_declared_length_mismatch_and_removes_temporary_file() {
        let mut writer = ProductWorkbookUpload::new().await.unwrap();
        let path = writer.path.to_path_buf();
        writer.write_chunk(b"PKtest").await.unwrap();
        assert!(matches!(writer.finish(Some(10)).await, Err(Error::ValidationError(_))));
        assert!(!path.try_exists().unwrap());
    }
}

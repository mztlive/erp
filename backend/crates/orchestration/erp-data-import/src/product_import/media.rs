//! 有界提取报价表媒体；ZIP 目录、近期媒体与摘要在阻塞工作中复用。

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Write};
use std::sync::Arc;

use erp_catalog::entity::catalog::product_import::dispimg_id;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use tokio::task::spawn_blocking;
use zip::ZipArchive;

use super::parse::{ParsedProductRow, ParsedProductSheet};
use super::workbook::{WorkbookFile, temporary_file_error};
use crate::Result;
use crate::xlsx::ArchiveLimits;

/// 临时图片缓存同时受条数与磁盘字节数限制；大图仅保留当前行引用。
const MEDIA_CACHE_BYTES: usize = 8 * 1024 * 1024;
/// 缺失或无法识别的条目也占缓存条数，避免缓存无限增长。
const MEDIA_CACHE_ENTRIES: usize = 16;

/// 一张完成格式检测与摘要计算的图片；同路径的多个单元格共享字节。
pub(super) struct PreparedImage {
    /// 已解压的原始图片，上传时流式读取。
    pub file: NamedTempFile,
    pub byte_size: u64,
    /// 识别出的 MIME。
    pub content_type: &'static str,
    /// 与原实现一致的扩展名。
    pub extension: &'static str,
    /// 图片内容 SHA256（十六进制）。
    pub digest: String,
}

/// 一份工作簿的媒体读取状态；每次仅提取一个媒体并归还给串行上传步骤。
pub(super) struct WorkbookMedia {
    archive: Option<ZipArchive<File>>,
    cache: VecDeque<(String, Option<Arc<PreparedImage>>)>,
    cached_bytes: usize,
}

impl WorkbookMedia {
    // 在阻塞任务中打开 ZIP；损坏工作簿与原逐图读取一致，图片均跳过。
    //
    // `workbook`：已完整写入的源工作簿。
    //
    // 返回拥有 ZIP 目录与有界缓存的读取状态。
    //
    // 阻塞任务异常终止时返回内部错误。
    pub(super) async fn open(workbook: &WorkbookFile) -> Result<Self> {
        let workbook = workbook.clone();
        spawn_blocking(move || {
            let file = File::open(workbook.path()).map_err(temporary_file_error)?;
            Ok(Self { archive: ZipArchive::new(file).ok(), cache: VecDeque::new(), cached_bytes: 0 })
        })
        .await
        .map_err(|_| crate::errors::messages::product_import::read_import_failed())?
    }

    // 将单个媒体解压、检测与摘要交给一个阻塞任务，完成后归还同一 ZIP 状态。
    //
    // `path`：当前模板单元格对应的 ZIP 内媒体路径。
    //
    // 返回同一读取状态与该媒体；缺失、损坏或格式未知时返回空媒体。
    //
    // 阻塞任务异常终止时返回内部错误。取消读取最多留下一个媒体的阻塞工作，
    // 不读取后续媒体，也不执行上传。
    pub(super) async fn read(mut self, path: String) -> Result<(Self, Option<Arc<PreparedImage>>)> {
        spawn_blocking(move || {
            let image = self.image(&path)?;
            Ok((self, image))
        })
        .await
        .map_err(|_| crate::errors::messages::product_import::read_import_failed())?
    }

    // 测试查询实际缓存状态，以验证上传首错后没有提前读取后续媒体。
    #[cfg(test)]
    pub(super) fn has_cached(&self, path: &str) -> bool {
        self.cache.iter().any(|(cached, _)| cached == path)
    }

    // 复用最近媒体；无法读取或格式不支持时保持逐图跳过。
    fn image(&mut self, path: &str) -> Result<Option<Arc<PreparedImage>>> {
        if let Some((_, image)) = self.cache.iter().find(|(cached, _)| cached == path) {
            return Ok(image.clone());
        }

        let image = match &mut self.archive {
            Some(archive) => prepare_image(archive, path)?.map(Arc::new),
            None => None,
        };
        let byte_size = image.as_ref().map_or(0, |image| image.byte_size as usize);
        if byte_size <= MEDIA_CACHE_BYTES {
            self.retain_image(path, image.clone(), byte_size);
        }
        Ok(image)
    }

    // 写入有限近期缓存，淘汰最早条目直至条数和解压字节数均符合上限。
    fn retain_image(&mut self, path: &str, image: Option<Arc<PreparedImage>>, byte_size: usize) {
        while self.cache.len() >= MEDIA_CACHE_ENTRIES || self.cached_bytes + byte_size > MEDIA_CACHE_BYTES {
            if let Some((_, old)) = self.cache.pop_front() {
                self.cached_bytes -= old.map_or(0, |image| image.byte_size as usize);
            }
        }
        self.cached_bytes += byte_size;
        self.cache.push_back((path.to_string(), image));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowImageRole {
    MainAndCarousel,
    Carousel,
    SharedMain,
}

// 同规格行的主图兼作轮播图；共用主图只补 SKU，避免在商品轮播中重复追加。
pub(super) fn row_media_targets(
    row: &ParsedProductRow,
    sheet: &ParsedProductSheet,
) -> Vec<(RowImageRole, String)> {
    let mut targets: Vec<_> = row
        .cells
        .iter()
        .enumerate()
        .take(5)
        .skip(2)
        .filter_map(|(column, cell)| {
            let id = dispimg_id(cell)?;
            let role = if column == 2 { RowImageRole::MainAndCarousel } else { RowImageRole::Carousel };
            Some((role, sheet.image_targets.get(id)?.clone()))
        })
        .collect();
    if let Some(path) = &row.shared_main_image {
        targets.push((RowImageRole::SharedMain, path.clone()));
    }
    targets
}

// 保持坏图或未知格式的跳过语义，临时文件 I/O 故障交给调用方补偿。
fn prepare_image(archive: &mut ZipArchive<File>, path: &str) -> Result<Option<PreparedImage>> {
    let Ok(source) = archive.by_name(path) else { return Ok(None) };
    let limit = ArchiveLimits::PRODUCT.entry_bytes;
    let mut source = source.take(limit + 1);
    let mut signature = Vec::with_capacity(12);
    if (&mut source).take(12).read_to_end(&mut signature).is_err() {
        return Ok(None);
    }
    let Some((content_type, extension)) = detect_image(&signature) else {
        return Ok(None);
    };

    let mut file = NamedTempFile::new().map_err(temporary_file_error)?;
    file.write_all(&signature).map_err(temporary_file_error)?;
    let mut digest = Sha256::new();
    digest.update(&signature);
    let mut byte_size = signature.len() as u64;
    let mut chunk = [0; 64 * 1024];
    loop {
        let Ok(read) = source.read(&mut chunk) else { return Ok(None) };
        if read == 0 {
            break;
        }
        byte_size += read as u64;
        if byte_size > limit {
            return Ok(None);
        }
        file.write_all(&chunk[..read]).map_err(temporary_file_error)?;
        digest.update(&chunk[..read]);
    }
    let digest = hex::encode(digest.finalize());
    Ok(Some(PreparedImage { file, byte_size, content_type, extension, digest }))
}

// 按原文件签名识别受支持图片，不根据扩展名接受其他格式。
fn detect_image(content: &[u8]) -> Option<(&'static str, &'static str)> {
    if content.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", "png"));
    }
    if content.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(("image/jpeg", "jpg"));
    }
    if content.starts_with(b"GIF87a") || content.starts_with(b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if content.len() >= 12 && content.starts_with(b"RIFF") && &content[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::{
        Arc, Digest, MEDIA_CACHE_BYTES, MEDIA_CACHE_ENTRIES, RowImageRole, Sha256, WorkbookFile,
        WorkbookMedia, row_media_targets,
    };
    use crate::product_import::parse::{ParsedProductRow, ParsedProductSheet};
    use crate::product_import::workbook::test_workbook;

    /// 生成临时工作簿，覆盖实际生产解压与格式识别路径。
    async fn workbook(entries: &[(&str, Vec<u8>)]) -> WorkbookFile {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(bytes).unwrap();
        }
        test_workbook(&writer.finish().unwrap().into_inner()).await
    }

    // 验证：同路径跨单元格与跨行共享图片和摘要，不复制整份源工作簿。
    #[tokio::test]
    async fn media_reuses_archive_and_shared_paths() {
        let png = b"\x89PNG\r\n\x1a\ncontents".to_vec();
        let source = workbook(&[("xl/media/a.png", png.clone())]).await;
        let reader = WorkbookMedia::open(&source).await.unwrap();
        let (reader, first) = reader.read("xl/media/a.png".into()).await.unwrap();
        let first = first.unwrap();
        assert_eq!(std::fs::read(first.file.path()).unwrap(), png);
        assert_eq!(first.byte_size, png.len() as u64);
        assert_eq!(first.digest, hex::encode(Sha256::digest(&png)));
        assert_eq!(first.content_type, "image/png");

        let (_, second) = reader.read("xl/media/a.png".into()).await.unwrap();
        assert!(Arc::ptr_eq(&first, &second.unwrap()));
    }

    // 验证：缺媒体、坏格式、坏压缩包均保持跳过，之后正常媒体继续被提取。
    #[tokio::test]
    async fn media_skips_missing_unsupported_and_corrupt_sources() {
        let source =
            workbook(&[("bad", b"invalid-image".to_vec()), ("good", b"GIF89apayload".to_vec())]).await;
        let reader = WorkbookMedia::open(&source).await.unwrap();
        let (reader, missing) = reader.read("missing".into()).await.unwrap();
        assert!(missing.is_none());
        let (reader, invalid) = reader.read("bad".into()).await.unwrap();
        assert!(invalid.is_none());
        let (_, valid) = reader.read("good".into()).await.unwrap();
        assert_eq!(valid.unwrap().extension, "gif");

        let invalid_workbook = test_workbook(b"PK-not-zip").await;
        let reader = WorkbookMedia::open(&invalid_workbook).await.unwrap();
        let (_, invalid) = reader.read("good".into()).await.unwrap();
        assert!(invalid.is_none());
    }

    // 验证：近期缓存始终有界，超限图片只在当前上传步骤驻留并立即允许释放。
    #[tokio::test]
    async fn media_cache_is_bounded_by_entries_and_bytes() {
        let mut large = b"\x89PNG\r\n\x1a\n".to_vec();
        large.resize(MEDIA_CACHE_BYTES + 1, 0);
        let mut medium_a = b"GIF89a".to_vec();
        medium_a.resize(4 * 1024 * 1024, 0);
        let mut medium_b = b"GIF87a".to_vec();
        medium_b.resize(5 * 1024 * 1024, 0);
        let source = workbook(&[("large", large), ("medium-a", medium_a), ("medium-b", medium_b)]).await;
        let reader = WorkbookMedia::open(&source).await.unwrap();

        let (mut reader, image) = reader.read("large".into()).await.unwrap();
        let image = image.unwrap();
        let image_path = image.file.path().to_path_buf();
        let weak = Arc::downgrade(&image);
        assert_eq!(reader.cached_bytes, 0);
        assert!(reader.cache.is_empty());
        drop(image);
        assert!(!image_path.try_exists().unwrap());
        assert!(weak.upgrade().is_none());

        for index in 0..MEDIA_CACHE_ENTRIES + 5 {
            (reader, _) = reader.read(format!("missing-{index}")).await.unwrap();
            assert!(reader.cache.len() <= MEDIA_CACHE_ENTRIES);
            assert!(reader.cached_bytes <= MEDIA_CACHE_BYTES);
        }

        let (reader, medium) = reader.read("medium-a".into()).await.unwrap();
        let weak = Arc::downgrade(&medium.unwrap());
        let (reader, _) = reader.read("medium-b".into()).await.unwrap();
        assert!(weak.upgrade().is_none());
        assert_eq!(reader.cached_bytes, 5 * 1024 * 1024);
        assert!(reader.cached_bytes <= MEDIA_CACHE_BYTES);
    }

    // 验证：目标采集仅保留模板图片列顺序，未知引用或其他列不进入提取批次。
    #[test]
    fn media_targets_limit_each_row_to_three_columns() {
        let sheet = ParsedProductSheet {
            rows: Vec::new(),
            image_targets: HashMap::from([
                ("ID_A".into(), "a".into()),
                ("ID_B".into(), "b".into()),
                ("ID_C".into(), "c".into()),
            ]),
        };
        let cells =
            ["ID_A", "ID_A", "ID_C", "ID_A", "ID_B", "ID_A"].map(|id| format!("=DISPIMG(\"{id}\",1)"));
        let row = ParsedProductRow { row_number: 2, cells: cells.to_vec(), shared_main_image: None };
        assert_eq!(
            row_media_targets(&row, &sheet),
            [
                (RowImageRole::MainAndCarousel, "c".into()),
                (RowImageRole::Carousel, "a".into()),
                (RowImageRole::Carousel, "b".into()),
            ]
        );
    }
}

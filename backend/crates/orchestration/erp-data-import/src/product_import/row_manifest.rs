//! 提交时预提行图片并构建行级清单；小清单随任务事务保存，较大清单沿用对象存储。
//! 执行优先读取私有输入，旧任务或损坏清单按对象清单、源文件顺序回退。

use std::collections::HashMap;

use application_core::command::CommandFingerprint;
use async_trait::async_trait;
use erp_core::ids::FileAssetId;
use erp_support::repository::bulk_job::{BACKGROUND_JOB_INPUT_LIMIT, BackgroundJobInput};
use erp_support::{
    PENDING_FILE_REFERENCE_PREFIX, PendingFileAssetRequest, RegisterFileAssetRequest, RetentionClass,
    SensitivityClass, content_fingerprint,
};
use serde::{Deserialize, Serialize};
use storage::S3Storage;

use super::images::RowMedia;
use super::legacy;
use super::media::{PreparedImage, RowImageRole, WorkbookMedia, row_media_targets};
use super::parse::ParsedProductSheet;
use super::workbook::WorkbookFile;
use crate::errors::messages::product_import as feedback;
use crate::{Error, Result};

/// 行级清单版本号；版本 4 增加公司参考价，版本 1–3 保留原列序和价格语义。
const ROW_MANIFEST_VERSION: u32 = 4;
/// 私有输入信封标识保持稳定；行列布局由清单自身版本区分。
pub(super) const ROW_MANIFEST_INPUT_FORMAT: &str = "product_import_rows_v1";
/// 行级清单对象键前缀。
const ROW_MANIFEST_KEY_PREFIX: &str = "product-import-rows";
/// 预提图片对象键前缀。
const ROW_IMAGE_KEY_PREFIX: &str = "product-import-images";

/// 行级清单；与任务请求身份绑定，私有输入及对象存储共用相同 JSON 格式。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RowManifest {
    /// 清单版本。
    pub version: u32,
    /// 幂等请求身份。
    pub request_id: String,
    /// 逐行数据。
    pub rows: Vec<RowManifestRow>,
}

/// 清单中的一行。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct RowManifestRow {
    /// Excel 行号（1 起，含表头）。
    pub row_number: u32,
    /// 按模板列序的单元格文本。
    pub cells: Vec<String>,
    /// 主图（第 3 列图片同时登记为 SKU 主图与轮播首图）。
    pub main_image: Option<ManifestImage>,
    /// 轮播图。
    pub carousel: Vec<ManifestCarouselImage>,
    /// 图片预提失败说明；有值时执行阶段直接记该行失败。
    pub media_error: Option<String>,
}

/// 清单中的已上传图片。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ManifestImage {
    /// 临时文件引用（行内产品命令使用）。
    pub reference: String,
    /// 已上传对象的登记命令（对象已在存储中，执行阶段只登记）。
    pub registration: RegisterFileAssetRequest,
}

/// 清单中的轮播图。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ManifestCarouselImage {
    /// 临时文件引用。
    pub reference: String,
    /// 轮播顺序。
    pub sort_order: i32,
    /// 已上传对象的登记命令。
    pub registration: RegisterFileAssetRequest,
}

/// 清单构建产物。
pub(super) struct BuiltRowManifest {
    /// 行级清单。
    pub manifest: RowManifest,
    /// 已上传对象键（含图片与清单键本身调用方写入后追加），用于失败补偿。
    pub uploaded_object_keys: Vec<String>,
}

// 由请求身份推导行级清单对象键。
//
// `request_id`：幂等请求身份。
//
// 返回 `product-import-rows/{request_id}.json`。
//
// `request_id` 为空、超过 64 字符或含非字母数字、`-`、`_` 以外的字符时返回 `ValidationError`。
pub(super) fn manifest_object_key(request_id: &str) -> Result<String> {
    validate_request_id(request_id)?;
    Ok(format!("{ROW_MANIFEST_KEY_PREFIX}/{request_id}.json"))
}

// 提交时预提各行图片并构建行级清单（图片即时上传，执行阶段只登记）。
//
// - `secret`：内容指纹密钥
// - `request_id`：幂等请求身份（推导清单与图片对象键）
// - `parsed`：已解析报价表
// - `xlsx`：源工作簿（仅本次读取，执行阶段不再需要）
//
// 返回行级清单与已上传对象键（调用方负责写清单与失败补偿）。
//
// 请求身份非法时返回错误；单行图片上传失败记入该行，不阻断其他行。
pub(super) async fn build_row_manifest(
    storage: &S3Storage,
    secret: &[u8],
    request_id: &str,
    parsed: &ParsedProductSheet,
    xlsx: &WorkbookFile,
) -> Result<BuiltRowManifest> {
    validate_request_id(request_id)?;
    let mut reader = WorkbookMedia::open(xlsx).await?;
    let writer = StoredManifestImages { storage, secret, request_id };
    let mut rows = Vec::with_capacity(parsed.rows.len());
    let mut uploaded_object_keys = Vec::new();

    for row in &parsed.rows {
        let mut entry =
            RowManifestRow { row_number: row.row_number, cells: row.cells.clone(), ..Default::default() };
        reader = match upload_manifest_row(
            &writer,
            &mut entry,
            reader,
            row_media_targets(row, parsed),
            &mut uploaded_object_keys,
        )
        .await
        {
            Ok(reader) => reader,
            Err(error) => {
                delete_manifest_objects(storage, &uploaded_object_keys).await;
                return Err(error);
            },
        };
        rows.push(entry);
    }

    Ok(BuiltRowManifest {
        manifest: RowManifest { version: ROW_MANIFEST_VERSION, request_id: request_id.to_string(), rows },
        uploaded_object_keys,
    })
}

// 准备行级清单；小清单返回私有输入，达到独立容量边界时写入原对象存储。
//
// `manifest`：行级清单。
//
// 返回私有输入及对象键，两者恰一项有值；对象键由调用方纳入原失败补偿。
//
// 请求身份非法或写入失败时返回错误。
pub(super) async fn prepare_row_manifest(
    storage: &S3Storage,
    manifest: &RowManifest,
) -> Result<(Option<BackgroundJobInput>, Option<String>)> {
    match manifest_payload(manifest)? {
        ManifestPayload::Input(input) => Ok((Some(input), None)),
        ManifestPayload::Object(bytes) => {
            let key = manifest_object_key(&manifest.request_id)?;
            storage.save_owned_with_content_type(&key, bytes, Some("application/json")).await.map_err(
                |error| {
                    Error::Internal(crate::errors::formatting::product_import!(write_failed, error = error))
                },
            )?;
            Ok((None, Some(key)))
        },
    }
}

/// 序列化后决定私有输入或对象字节，不能截断清单以满足容量界限。
enum ManifestPayload {
    Input(BackgroundJobInput),
    Object(Vec<u8>),
}

// 小清单仍经过拥有领域的私有容量校验，大清单保留相同完整 JSON 字节。
fn manifest_payload(manifest: &RowManifest) -> Result<ManifestPayload> {
    validate_request_id(&manifest.request_id)?;
    let bytes = serde_json::to_vec(manifest)
        .map_err(|_| Error::Internal(crate::errors::messages::product_import::SERIALIZATION_FAILED.into()))?;
    if bytes.len() < BACKGROUND_JOB_INPUT_LIMIT {
        Ok(ManifestPayload::Input(BackgroundJobInput::new(ROW_MANIFEST_INPUT_FORMAT, bytes)?))
    } else {
        Ok(ManifestPayload::Object(bytes))
    }
}

// 读取行级清单；缺失或版本不一致时由调用方回退到源文件链路。
//
// `request_id`：幂等请求身份。
//
// 返回行级清单。
//
// 清单缺失、损坏或版本不一致时返回错误（调用方回退，不直接失败任务）。
pub(super) async fn read_row_manifest(storage: &S3Storage, request_id: &str) -> Result<RowManifest> {
    let key = manifest_object_key(request_id)?;
    let bytes = storage.read(&key).await.map_err(|error| {
        Error::Internal(crate::errors::formatting::product_import!(read_failed, error = error))
    })?;
    decode_row_manifest(&bytes, request_id)
}

// 私有输入和旧对象清单采用相同解析及绑定校验，错误由执行器回退到下一来源。
//
// `bytes`：已读取的清单字节；`request_id`：任务当前的请求身份。
//
// 返回绑定同一请求的输入，按原列数保留公司售价与供应商成本的独立语义。
//
// JSON 损坏、请求身份不符或版本不一致时拒绝该来源。
pub(super) fn decode_row_manifest(bytes: &[u8], request_id: &str) -> Result<RowManifest> {
    let mut manifest: RowManifest = serde_json::from_slice(bytes).map_err(|_| {
        Error::Internal(crate::errors::messages::product_import::DECODE_ROW_MANIFEST_FAILED.to_string())
    })?;
    if ![1, 2, 3, ROW_MANIFEST_VERSION].contains(&manifest.version) || manifest.request_id != request_id {
        return Err(Error::Internal(crate::errors::messages::product_import::REVISION_MISMATCH.to_string()));
    }

    if manifest.version == 1 {
        for row in &mut manifest.rows {
            row.cells = legacy::compact_cells(&row.cells);
        }
        manifest.version = ROW_MANIFEST_VERSION;
    }
    Ok(manifest)
}

// 尽力删除已上传的清单相关对象（失败补偿，忽略单个删除错误）。
//
// `keys`：待删除对象键。
//
// 单个删除失败被忽略。
pub(super) async fn delete_manifest_objects(storage: &S3Storage, keys: &[String]) {
    for key in keys {
        let _ = storage.delete(key).await;
    }
}

// 按行号索引清单行。
//
// `manifest`：行级清单。
//
// 返回行号到清单行的映射。重复行号时后出现的行覆盖先前映射。
pub(super) fn row_entries_by_number(manifest: &RowManifest) -> HashMap<u32, &RowManifestRow> {
    manifest.rows.iter().map(|row| (row.row_number, row)).collect()
}

// 由清单行构造行媒体（对象已在存储中，不产生上传）。
//
// `entry`：清单行。
//
// 返回可直接用于产品命令的行媒体。
pub(super) fn row_media_from_entry(entry: &RowManifestRow) -> RowMedia {
    let mut media = RowMedia::default();
    let mut pending = Vec::new();
    if let Some(main) = &entry.main_image {
        media.main_image = Some(FileAssetId::new(main.reference.clone()));
        pending.push(PendingFileAssetRequest {
            reference: main.reference.clone(),
            registration: main.registration.clone(),
        });
    }
    for image in &entry.carousel {
        media.carousel.push((FileAssetId::new(image.reference.clone()), image.sort_order));
        pending.push(PendingFileAssetRequest {
            reference: image.reference.clone(),
            registration: image.registration.clone(),
        });
    }
    media.pending = pending;
    media
}

// 校验原始请求身份或派生键可安全推导对象键。
pub(super) fn validate_request_id(request_id: &str) -> Result<()> {
    if request_id.is_empty()
        || request_id.len() > 64
        || !request_id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(Error::ValidationError(
            crate::errors::messages::product_import::REQUEST_ID_LEN_CHARS_INVALID.to_string(),
        ));
    }
    Ok(())
}

// 按操作人身份隔离商品导入请求键，防止不同提交者之间发生直传键、清单键或任务 id 碰撞。
pub(super) fn scoped_request_key(actor_id: &str, request_id: &str) -> Result<String> {
    validate_request_id(request_id)?;
    let fingerprint = CommandFingerprint::from_parts([
        "product_import".to_string(),
        actor_id.to_string(),
        request_id.to_string(),
    ]);
    Ok(fingerprint.digest_hex().to_string())
}

/// 行媒体上传边界；提交编排按单元格与对象槽位串行调用。
#[async_trait]
trait ManifestImageWriter: Sync {
    // 上传一个槽位并返回引用、登记命令和补偿对象键。
    async fn put(
        &self,
        row_number: u32,
        slot: &str,
        image: &PreparedImage,
    ) -> Result<(String, RegisterFileAssetRequest, String)>;
}

/// 当前提交共享的对象存储与请求身份。
struct StoredManifestImages<'a> {
    storage: &'a S3Storage,
    secret: &'a [u8],
    request_id: &'a str,
}

#[async_trait]
impl ManifestImageWriter for StoredManifestImages<'_> {
    // 上传独立对象；主图和轮播首图保留各自对象键和登记命令。
    //
    // `row_number`：工作表行号；`slot`：图片槽位；`image`：已准备的临时图片文件与登记元数据。
    //
    // 返回待登记引用、文件登记命令和对象键。
    //
    // 对象存储保存失败时返回 `Internal`。
    //
    async fn put(
        &self,
        row_number: u32,
        slot: &str,
        image: &PreparedImage,
    ) -> Result<(String, RegisterFileAssetRequest, String)> {
        let ext = image.extension;
        let object_key = format!("{ROW_IMAGE_KEY_PREFIX}/{}/{row_number}/{slot}.{ext}", self.request_id);
        self.storage
            .save_file_with_content_type(&object_key, image.file.path(), Some(image.content_type))
            .await
            .map_err(|error| {
                Error::Internal(crate::errors::formatting::product_import!(save_image_failed, error = error))
            })?;

        let registration = RegisterFileAssetRequest {
            storage_object_key: object_key.clone(),
            file_name: format!("product-import.{ext}"),
            content_type: image.content_type.to_string(),
            byte_size: image.byte_size,
            content_hmac: content_fingerprint(&image.digest, self.secret),
            sensitivity_class: SensitivityClass::General,
            retention_class: RetentionClass::LongTerm,
            expires_at: None,
        };
        let reference = format!("{PENDING_FILE_REFERENCE_PREFIX}{}-{row_number}-{slot}", self.request_id);
        Ok((reference, registration, object_key))
    }
}

// 保留轮播、主图和后续图片的写入顺序；首个上传失败后停止当前行。
async fn upload_manifest_row(
    writer: &impl ManifestImageWriter,
    entry: &mut RowManifestRow,
    mut reader: WorkbookMedia,
    targets: Vec<(RowImageRole, String)>,
    uploaded_keys: &mut Vec<String>,
) -> Result<WorkbookMedia> {
    let mut sort_order = 0;
    for (role, path) in targets {
        let (next_reader, image) = reader.read(path).await?;
        reader = next_reader;
        let Some(image) = image else {
            continue;
        };

        if role != RowImageRole::SharedMain {
            let slot = format!("carousel-{sort_order}");
            let result = writer.put(entry.row_number, &slot, &image).await;
            if !record_manifest_upload(entry, result, Some(sort_order), uploaded_keys) {
                break;
            }
            sort_order += 1;
        }

        if role != RowImageRole::Carousel {
            let result = writer.put(entry.row_number, "main", &image).await;
            if !record_manifest_upload(entry, result, None, uploaded_keys) {
                break;
            }
        }
    }
    Ok(reader)
}

// 记录成功对象以供失败补偿；失败时只保存可公开的说明。
fn record_manifest_upload(
    entry: &mut RowManifestRow,
    result: Result<(String, RegisterFileAssetRequest, String)>,
    sort_order: Option<i32>,
    uploaded_keys: &mut Vec<String>,
) -> bool {
    match result {
        Ok((reference, registration, object_key)) => {
            uploaded_keys.push(object_key);
            if let Some(sort_order) = sort_order {
                entry.carousel.push(ManifestCarouselImage { reference, sort_order, registration });
            } else {
                entry.main_image = Some(ManifestImage { reference, registration });
            }
            true
        },
        Err(error) => {
            tracing::warn!(row_number = entry.row_number, error_kind = ?std::mem::discriminant(&error), "商品导入图片保存失败");
            entry.media_error = Some(feedback::row_media_failure(entry.row_number));
            false
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};
    use std::sync::Mutex;

    use async_trait::async_trait;
    use erp_support::{RegisterFileAssetRequest, RetentionClass, SensitivityClass};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::{
        BACKGROUND_JOB_INPUT_LIMIT, ManifestCarouselImage, ManifestImage, ManifestImageWriter,
        ManifestPayload, PreparedImage, ROW_MANIFEST_VERSION, RowImageRole, RowManifest, RowManifestRow,
        WorkbookMedia, decode_row_manifest, manifest_object_key, manifest_payload, row_media_from_entry,
        upload_manifest_row,
    };
    use crate::product_import::identity::normalize_import_row;
    use crate::{Error, Result};

    /// 构造真实 JSON 序列化达到指定字节数的清单，容量测试不截断合法 JSON。
    fn manifest_with_size(size: usize) -> RowManifest {
        let mut manifest = RowManifest {
            version: ROW_MANIFEST_VERSION,
            request_id: "req-1".into(),
            rows: vec![RowManifestRow { row_number: 2, cells: vec![String::new()], ..Default::default() }],
        };
        let overhead = serde_json::to_vec(&manifest).unwrap().len();
        manifest.rows[0].cells[0] = "a".repeat(size.checked_sub(overhead).unwrap());
        assert_eq!(serde_json::to_vec(&manifest).unwrap().len(), size);
        manifest
    }

    // 验证：小清单在容量界限前一字节使用私有输入，达到界限和超限保留完整对象 JSON。
    #[test]
    fn manifest_payload_routes_exact_capacity_without_truncation() {
        let manifest = manifest_with_size(BACKGROUND_JOB_INPUT_LIMIT - 1);
        assert!(matches!(manifest_payload(&manifest).unwrap(), ManifestPayload::Input(_)));
        for size in [BACKGROUND_JOB_INPUT_LIMIT, BACKGROUND_JOB_INPUT_LIMIT + 1] {
            let manifest = manifest_with_size(size);
            let ManifestPayload::Object(bytes) = manifest_payload(&manifest).unwrap() else {
                panic!("达到容量界限应走对象存储");
            };
            assert_eq!(bytes.len(), size);
            let parsed = decode_row_manifest(&bytes, "req-1").unwrap();
            assert_eq!(parsed.rows[0].cells[0], manifest.rows[0].cells[0]);
        }
    }

    // 验证：私有输入和旧对象使用同一解析器；请求或版本不符及损坏 JSON 必须回退。
    #[test]
    fn manifest_decode_rejects_mismatched_bindings_and_corruption() {
        let original = serde_json::json!({"version":1,"request_id":"req-1","rows":[]});
        let bytes = serde_json::to_vec(&original).unwrap();
        assert!(decode_row_manifest(&bytes, "req-1").is_ok());
        assert!(matches!(decode_row_manifest(&bytes, "req-2"), Err(Error::Internal(message))
            if message == "行清单版本不一致"));
        let newer = serde_json::json!({"version":5,"request_id":"req-1","rows":[]});
        assert!(
            matches!(decode_row_manifest(&serde_json::to_vec(&newer).unwrap(), "req-1"), Err(Error::Internal(message))
            if message == "行清单版本不一致")
        );
        for damaged in [&b"{"[..], &b"{}"[..], &b""[..]] {
            assert!(matches!(decode_row_manifest(damaged, "req-1"), Err(Error::Internal(message))
                if message == "行清单损坏"));
        }
    }

    // 验证：旧版对象清单和已登记媒体不要求新增任务输入字段，额外历史字段继续兼容。
    #[test]
    fn legacy_manifest_remains_readable_without_private_metadata() {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "version":1,"request_id":"req-1","legacy_extra":true,"rows":[{
                "row_number":2,"cells":["product"],"main_image":null,"carousel":[],"media_error":null
            }]
        }))
        .unwrap();
        let parsed = decode_row_manifest(&bytes, "req-1").unwrap();
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(parsed.version, ROW_MANIFEST_VERSION);
        assert_eq!(parsed.rows[0].cells[0], "product");
        assert_eq!(parsed.rows[0].cells.len(), 13);
        assert!(parsed.rows[0].main_image.is_none());
        assert!(parsed.rows[0].carousel.is_empty());
    }

    // 验证：版本 2 的 13 列继续解释为公司售价，不得扩成新供给模板。
    #[test]
    fn compact_manifest_keeps_legacy_price_semantics() {
        let mut cells = vec![String::new(); 13];
        cells[6] = "米".into();
        cells[7] = "大米".into();
        cells[9] = "40.00".into();
        cells[10] = "38.00".into();
        cells[11] = "10".into();
        let bytes = serde_json::to_vec(&RowManifest {
            version: 2,
            request_id: "req-old".into(),
            rows: vec![RowManifestRow { row_number: 2, cells, ..Default::default() }],
        })
        .unwrap();
        let decoded = decode_row_manifest(&bytes, "req-old").unwrap();
        assert_eq!(decoded.rows[0].cells.len(), 13);
        let row = normalize_import_row(2, &decoded.rows[0].cells).unwrap();
        assert_eq!(row.sales_price.unwrap().to_string(), "40.00");
        assert_eq!(row.bulk_price.unwrap().to_string(), "38.00");
        assert_eq!(row.bulk_min_quantity.unwrap().to_string(), "10");
    }

    // 验证：历史联合任务不把供应商成本当售价，新任务恢复三个公司参考价字段。
    #[test]
    fn joint_manifests_preserve_separate_price_columns() {
        for (version, width) in [(3, 16), (ROW_MANIFEST_VERSION, 19)] {
            let mut cells = vec![String::new(); width];
            cells[6] = "小家电".into();
            cells[7] = "绞肉机".into();
            cells[9] = "70.1234".into();
            cells[10] = "60.00".into();
            cells[11] = "12".into();
            if width == 19 {
                cells[16] = "92.00".into();
                cells[17] = "84.00".into();
                cells[18] = "30".into();
            }
            let bytes = serde_json::to_vec(&RowManifest {
                version,
                request_id: "req-joint".into(),
                rows: vec![RowManifestRow { row_number: 2, cells: cells.clone(), ..Default::default() }],
            })
            .unwrap();
            let decoded = decode_row_manifest(&bytes, "req-joint").unwrap();
            assert_eq!(decoded.rows[0].cells, cells);
            let row = normalize_import_row(2, &decoded.rows[0].cells).unwrap();
            assert_eq!(row.sales_price.map(|value| value.to_string()), (width == 19).then(|| "92.00".into()));
            assert_eq!(row.bulk_price.map(|value| value.to_string()), (width == 19).then(|| "84.00".into()));
            assert_eq!(
                row.bulk_min_quantity.map(|value| value.to_string()),
                (width == 19).then(|| "30".into())
            );
        }
    }

    fn sample_registration() -> erp_support::RegisterFileAssetRequest {
        erp_support::RegisterFileAssetRequest {
            storage_object_key: "product-import-images/req-1/2/main.png".to_string(),
            file_name: "product-import.png".to_string(),
            content_type: "image/png".to_string(),
            byte_size: 12,
            content_hmac: "a".repeat(64),
            sensitivity_class: SensitivityClass::General,
            retention_class: RetentionClass::LongTerm,
            expires_at: None,
        }
    }

    #[test]
    fn manifest_key_rejects_unsafe_request_id() {
        assert_eq!(manifest_object_key("req-1_Aa").unwrap(), "product-import-rows/req-1_Aa.json");
        assert!(manifest_object_key("").is_err());
        assert!(manifest_object_key("../escape").is_err());
        assert!(manifest_object_key("a/b").is_err());
        assert!(manifest_object_key(&"a".repeat(65)).is_err());

        let key_a = super::scoped_request_key("actor-a", "req-1").unwrap();
        let key_b = super::scoped_request_key("actor-b", "req-1").unwrap();
        assert_ne!(key_a, key_b);
        assert_ne!(manifest_object_key(&key_a).unwrap(), manifest_object_key(&key_b).unwrap());
    }

    #[test]
    fn manifest_roundtrips_through_json() {
        let manifest = RowManifest {
            version: ROW_MANIFEST_VERSION,
            request_id: "req-1".to_string(),
            rows: vec![RowManifestRow {
                row_number: 2,
                cells: vec!["a".to_string(), "b".to_string()],
                main_image: Some(ManifestImage {
                    reference: "pending-file:req-1-2-main".to_string(),
                    registration: sample_registration(),
                }),
                carousel: vec![ManifestCarouselImage {
                    reference: "pending-file:req-1-2-carousel-0".to_string(),
                    sort_order: 0,
                    registration: sample_registration(),
                }],
                media_error: None,
            }],
        };

        let bytes = serde_json::to_vec(&manifest).unwrap();
        let decoded = decode_row_manifest(&bytes, "req-1").unwrap();
        assert_eq!(decoded.version, ROW_MANIFEST_VERSION);
        assert_eq!(decoded.request_id, "req-1");
        assert_eq!(decoded.rows.len(), 1);
        assert_eq!(decoded.rows[0].row_number, 2);
        assert_eq!(decoded.rows[0].cells, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(
            decoded.rows[0].main_image.as_ref().map(|image| image.reference.as_str()),
            Some("pending-file:req-1-2-main")
        );
        assert_eq!(decoded.rows[0].carousel.len(), 1);
        assert_eq!(decoded.rows[0].carousel[0].sort_order, 0);
        assert_eq!(decoded.rows[0].media_error, None);
    }

    #[test]
    fn entry_converts_to_row_media_without_upload() {
        let entry = RowManifestRow {
            row_number: 2,
            cells: Vec::new(),
            main_image: Some(ManifestImage {
                reference: "pending-file:req-1-2-main".to_string(),
                registration: sample_registration(),
            }),
            carousel: Vec::new(),
            media_error: None,
        };
        let media = row_media_from_entry(&entry);
        assert_eq!(media.main_image.as_ref().map(|id| id.as_ref()), Some("pending-file:req-1-2-main"));
        assert_eq!(media.pending.len(), 1);
        assert_eq!(
            media.pending[0].registration.storage_object_key,
            "product-import-images/req-1/2/main.png"
        );
    }

    // 验证：已提交旧任务在解码时转换列位，已上传图片引用与行错误保持原样。
    #[test]
    fn legacy_manifest_converts_columns_without_changing_media() {
        let manifest = RowManifest {
            version: 1,
            request_id: "req-1".into(),
            rows: vec![RowManifestRow {
                row_number: 7,
                cells: (0..24).map(|index| format!("old-{index}")).collect(),
                main_image: Some(ManifestImage {
                    reference: "pending-file:req-1-7-main".into(),
                    registration: sample_registration(),
                }),
                carousel: vec![ManifestCarouselImage {
                    reference: "pending-file:req-1-7-carousel-0".into(),
                    sort_order: 2,
                    registration: sample_registration(),
                }],
                media_error: Some("原图片错误".into()),
            }],
        };
        let decoded = decode_row_manifest(&serde_json::to_vec(&manifest).unwrap(), "req-1").unwrap();
        assert_eq!(decoded.version, ROW_MANIFEST_VERSION);
        let row = &decoded.rows[0];
        assert_eq!(row.row_number, 7);
        assert_eq!(
            row.cells,
            [
                "old-0", "old-1", "old-2", "old-3", "old-4", "old-5", "old-6", "old-8", "old-9", "old-12",
                "old-13", "old-14", "old-16"
            ]
        );
        assert_eq!(row.main_image.as_ref().unwrap().reference, "pending-file:req-1-7-main");
        assert_eq!(row.carousel[0].reference, "pending-file:req-1-7-carousel-0");
        assert_eq!(row.carousel[0].sort_order, 2);
        assert_eq!(row.media_error.as_deref(), Some("原图片错误"));
    }

    /// 内存上传替身执行真实行编排，不访问 S3。
    struct RecordingImages {
        calls: Mutex<Vec<String>>,
        failure: Option<String>,
    }

    #[async_trait]
    impl ManifestImageWriter for RecordingImages {
        // 记录槽位并按指定对象注入上传失败。
        //
        // `row_number`：工作表行号；`slot`：图片槽位；`_image`：未使用的已准备图片。
        //
        // 未注入失败时返回引用、登记命令和槽位键。
        //
        // 槽位键与预设失败键相同时返回 `Internal`。
        //
        // 触发 panic 的条件：
        // 调用记录锁中毒时 panic。
        async fn put(
            &self,
            row_number: u32,
            slot: &str,
            _image: &PreparedImage,
        ) -> Result<(String, RegisterFileAssetRequest, String)> {
            let key = format!("{row_number}-{slot}");
            self.calls.lock().unwrap().push(key.clone());
            if self.failure.as_deref() == Some(key.as_str()) {
                return Err(Error::Internal("upload failed".into()));
            }
            let mut registration = sample_registration();
            registration.storage_object_key = key.clone();
            Ok((format!("pending-file:{key}"), registration, key))
        }
    }

    /// 构造真实内存 ZIP，测试实际媒体读取与上传交替编排。
    async fn prepared_reader() -> WorkbookMedia {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (_, path) in prepared_targets() {
            archive.start_file(&path, SimpleFileOptions::default()).unwrap();
            archive.write_all(b"GIF89apayload").unwrap();
        }
        let workbook = super::super::workbook::test_workbook(&archive.finish().unwrap().into_inner()).await;
        WorkbookMedia::open(&workbook).await.unwrap()
    }

    /// 按模板三列构造独立媒体路径，以检测是否提前提取后续图片。
    fn prepared_targets() -> Vec<(RowImageRole, String)> {
        vec![
            (RowImageRole::MainAndCarousel, "image-2".into()),
            (RowImageRole::Carousel, "image-3".into()),
            (RowImageRole::Carousel, "image-4".into()),
        ]
    }

    // 验证：主图与轮播首图独立登记，全部上传顺序和轮播排序保持原合同。
    #[tokio::test]
    async fn manifest_upload_preserves_slot_order_and_distinct_registrations() {
        let writer = RecordingImages { calls: Mutex::new(Vec::new()), failure: None };
        let mut entry = RowManifestRow { row_number: 2, ..Default::default() };
        let mut keys = Vec::new();
        let reader = prepared_reader().await;
        let reader =
            upload_manifest_row(&writer, &mut entry, reader, prepared_targets(), &mut keys).await.unwrap();
        assert!(reader.has_cached("image-4"));
        assert_eq!(keys, ["2-carousel-0", "2-main", "2-carousel-1", "2-carousel-2"]);
        assert_eq!(*writer.calls.lock().unwrap(), keys);
        assert_eq!(entry.carousel.iter().map(|image| image.sort_order).collect::<Vec<_>>(), [0, 1, 2]);
        let main = entry.main_image.unwrap();
        assert_ne!(main.reference, entry.carousel[0].reference);
        assert_ne!(main.registration.storage_object_key, entry.carousel[0].registration.storage_object_key);
        assert!(entry.media_error.is_none());
    }

    #[tokio::test]
    async fn shared_main_image_registers_only_a_sku_attachment() {
        let writer = RecordingImages { calls: Mutex::new(Vec::new()), failure: None };
        let mut entry = RowManifestRow { row_number: 2, ..Default::default() };
        let mut keys = Vec::new();
        upload_manifest_row(
            &writer,
            &mut entry,
            prepared_reader().await,
            vec![(RowImageRole::SharedMain, "image-2".into())],
            &mut keys,
        )
        .await
        .unwrap();

        let media = row_media_from_entry(&entry);
        assert_eq!(keys, ["2-main"]);
        assert!(media.main_image.is_some());
        assert!(media.carousel.is_empty());
        assert_eq!(media.pending.len(), 1);
    }

    // 验证：首错停止当前行并保留成功对象用于补偿，随后行仍继续执行。
    #[tokio::test]
    async fn manifest_upload_stops_on_first_error_and_retains_compensation_keys() {
        let writer = RecordingImages { calls: Mutex::new(Vec::new()), failure: Some("2-main".into()) };
        let mut entry = RowManifestRow { row_number: 2, ..Default::default() };
        let mut keys = Vec::new();
        let reader = prepared_reader().await;
        let reader =
            upload_manifest_row(&writer, &mut entry, reader, prepared_targets(), &mut keys).await.unwrap();
        assert_eq!(*writer.calls.lock().unwrap(), ["2-carousel-0", "2-main"]);
        assert!(reader.has_cached("image-2"));
        assert!(!reader.has_cached("image-3"));
        assert!(!reader.has_cached("image-4"));
        assert_eq!(keys, ["2-carousel-0"]);
        assert_eq!(entry.carousel.len(), 1);
        assert!(entry.main_image.is_none());
        assert_eq!(
            entry.media_error.as_deref(),
            Some("第 2 行图片未能保存，请检查图片后重新上传；如仍失败，请联系管理员")
        );
        let mut next = RowManifestRow { row_number: 3, ..Default::default() };
        let _ = upload_manifest_row(&writer, &mut next, reader, prepared_targets(), &mut keys).await.unwrap();
        assert!(next.media_error.is_none());
        assert_eq!(next.carousel.len(), 3);
        assert_eq!(keys.len(), 5);
    }

    // 验证：轮播首图上传失败时既不尝试主图也不登记成功对象。
    #[tokio::test]
    async fn manifest_upload_first_carousel_failure_has_no_followup_uploads() {
        let writer = RecordingImages { calls: Mutex::new(Vec::new()), failure: Some("2-carousel-0".into()) };
        let mut entry = RowManifestRow { row_number: 2, ..Default::default() };
        let mut keys = Vec::new();
        let reader = prepared_reader().await;
        let reader =
            upload_manifest_row(&writer, &mut entry, reader, prepared_targets(), &mut keys).await.unwrap();
        assert_eq!(*writer.calls.lock().unwrap(), ["2-carousel-0"]);
        assert!(reader.has_cached("image-2"));
        assert!(!reader.has_cached("image-3"));
        assert!(!reader.has_cached("image-4"));
        assert!(keys.is_empty());
        assert!(entry.carousel.is_empty());
        assert!(entry.main_image.is_none());
    }
}

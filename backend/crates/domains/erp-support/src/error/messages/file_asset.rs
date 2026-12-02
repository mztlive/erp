use crate::Error;

pub(crate) const ATTACHMENT_FILE_DUPLICATE: &str = "附件中有重复文件，请删除重复项后提交";
pub(crate) const ATTACHMENT_INVALID: &str = "所选附件尚未上传，请上传后再提交";
pub(crate) const DESTROY_FILE_INVALID: &str = "文件资产已销毁";
pub(crate) const DESTROYED_INVALID: &str = "银行回单已销毁";
pub(crate) const ENSURE_ALL_USED_FILE_INVALID: &str = "有已上传文件未关联到本次操作，请核对附件后再提交";
pub(crate) const ENTITY_NORMALIZE_REQUIRED_TEXT: &str = "内容类型过长";
pub(crate) const FILE_ASSET_FILE_MISSING: &str = "缺少已上传文件的信息，请重新上传文件";
pub(crate) const FILE_DISALLOWED: &str = "临时文件引用不能重复";
pub(crate) const FILE_DISALLOWED_DUPLICATE: &str = "同一个已上传文件不能重复添加，请删除重复附件后提交";
pub(crate) const FILE_INVALID: &str = "基础内容检查须经受控文件准备流程登记";
pub(crate) const FILE_MISSING: &str = "缺少上传文件的信息，请重新选择并上传文件";
pub(crate) fn file_not_found() -> Error {
    Error::NotFound("文件资产不存在".into())
}

pub(crate) const FILE_REQUIRED: &str = "文件名不能为空";
pub(crate) const FILE_SAVE_REQUIRED: &str = "银行回单必须按敏感文件保存";
pub(crate) const FILE_TOO_LONG: &str = "文件名过长";
pub(crate) const FILE_UNAVAILABLE: &str = "无法确认文件完整性，请重新上传文件";
pub(crate) const IMAGE_UNSUPPORTED: &str = "银行回单仅支持 JPG、PNG 或 WebP 图片";
pub(crate) const INVOICE_FILE_INVALID: &str = "发票文件须按敏感长期文件保存且通过安全检查";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "内容类型不能为空";
pub(crate) const OBJECT_KEY_TOO_LONG: &str = "对象键过长";
pub(crate) const PARSE_ATTACHMENT_INVALID: &str = "所选附件的上传信息无效，请重新上传文件";
pub(crate) const PDF_INVOICE_INVALID: &str = "发票文件须为 5 MiB 内的有效图片或 PDF";
pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
pub(crate) const RETENTION_INVALID: &str = "银行回单必须长期保留";
pub(crate) const TIME_REQUIRED: &str = "非长期保留策略必须提供到期时间";

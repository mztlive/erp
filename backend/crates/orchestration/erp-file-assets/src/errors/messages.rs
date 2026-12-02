//! 按业务能力管理的错误文案。

pub(crate) mod pending {
    pub(crate) const ATTACHMENT_DUPLICATE: &str = "本次上传的附件登记重复，请移除重复附件后重新提交";
    pub(crate) const ATTACHMENT_UNAVAILABLE: &str = "无法识别本次上传的附件，请移除后重新上传";
    pub(crate) const FILE_INVALID: &str = "有上传的文件未关联到单据，请补齐附件关联或移除多余文件后重新提交";
    pub(crate) const RESOLVE_ID_ATTACHMENT_DUPLICATE: &str =
        "附件未随本次操作上传或被重复使用，请核对附件后重新提交";
}

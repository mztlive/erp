//! 稳定应用错误分类与不含领域实现依赖的应用错误。

use crate::validation::ValidationIssues;
/// 服务层错误分类。协议层仅按该分类决定传输语义，不解析错误文案。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    /// 部署或服务内部不变量损坏。
    Internal,
    /// 当前状态或乐观锁冲突。
    Conflict,
    /// 业务前置条件不满足。
    BusinessRule,
    /// 当前主体没有执行权限。
    Forbidden,
}

/// 应用合同层可映射错误。
///
/// 不含旧 `entities`/`database` 错误或审批业务枚举；领域与持久化错误在上层显式映射。
/// 变体与 [`ErrorClass`] 的映射见 [`Error::class`]，上层经它统一转换。
/// 本层变体与 [`ErrorClass`] 的对应关系：
///
/// 对应关系：`Internal` -> `Internal`；`ValidationError` -> `BusinessRule`。
/// 冲突与权限拒绝由拥有领域映射，本层不新增变体以保持公开签名稳定。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 部署或服务内部不变量损坏。
    #[error("系统内部错误: {0}")]
    Internal(String),

    /// 请求参数或查询合同不合法。
    #[error("参数验证失败: {0}")]
    ValidationError(String),

    /// 字段校验明细，跨边界不得压成字符串。
    #[error(transparent)]
    InvalidInput(#[from] ValidationIssues),
}

impl Error {
    /// 供协议层按变体选择响应语义，不解析文案：内部故障归为 `Internal`，请求和字段校验失败归为 `BusinessRule`。
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Internal(_) => ErrorClass::Internal,
            Self::ValidationError(_) | Self::InvalidInput(_) => ErrorClass::BusinessRule,
        }
    }
}

impl From<validator::ValidationErrors> for Error {
    // 把请求校验失败保留为结构化字段问题，供上层定位字段，不必拆解一条错误文案。
    fn from(errors: validator::ValidationErrors) -> Self {
        Self::InvalidInput(errors.into())
    }
}

/// 应用合同结果别名。
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn directory_keyword_too_long() -> Self {
        Self::ValidationError("搜索关键词最多 200 个字符，请缩短后再查".into())
    }

    pub(crate) fn invalid_directory_pagination() -> Self {
        Self::ValidationError("页码须从 1 开始，每页可显示 1 至 100 条，请调整后再查".into())
    }

    pub(crate) fn directory_restart_required() -> Self {
        Self::ValidationError("请返回第一页刷新列表后继续查询".into())
    }

    pub(crate) fn selected_directory_requires_first_page() -> Self {
        Self::ValidationError("请清除搜索条件并返回第一页，再查看已选项目".into())
    }

    pub(crate) fn directory_query_limit() -> Self {
        Self::ValidationError("目录超过查询上限，请收窄搜索条件".into())
    }

    pub(crate) fn directory_version_field_too_long() -> Self {
        Self::Internal("目录版本字段过长".into())
    }

    pub(crate) fn unsupported_sort_field() -> Self {
        Self::ValidationError("列表不支持按此项排序，请重新选择排序项".into())
    }

    pub(crate) fn invalid_sort_direction() -> Self {
        Self::ValidationError("排序方向无效，请重新选择升序或降序".into())
    }
}

impl Error {
    pub(crate) fn owned_task_join_failed(name: &str, error: tokio::task::JoinError) -> Self {
        Self::Internal(format!("{name}后台任务异常终止: {error}"))
    }
}

pub(crate) const TOO_MANY_QUERY_IDS: &str = "一次最多选择 100 人，请减少选择人数";
pub(crate) const INVALID_QUERY_ID: &str = "人员筛选中有无效选项，请重新选择人员";
pub(crate) const EMPTY_COMMAND_OPERATION: &str = "操作号不能为空";
pub(crate) const EMPTY_COMMAND_SCOPE: &str = "缺少目标单据或资料信息，请刷新后重试";

pub(crate) fn non_blank_validation() -> validator::ValidationError {
    validator::ValidationError::new("不能为空白")
}

pub(crate) fn invalid_actor_name() -> erp_core::Error {
    erp_core::Error::from("操作人姓名包含不支持的特殊字符，请修改后重试")
}

pub(crate) fn invalid_request_id() -> erp_core::Error {
    erp_core::Error::from("操作流水号包含不支持的特殊字符，请刷新后重试")
}

pub(crate) fn invalid_receipt_identity() -> erp_core::Error {
    erp_core::Error::from("结构化命令回执身份无效")
}

pub(crate) fn invalid_command_fingerprint() -> erp_core::Error {
    erp_core::Error::from("命令指纹格式无效")
}

pub(crate) fn empty_command_prefix() -> erp_core::Error {
    erp_core::Error::from("命令身份前缀不能为空")
}

pub(crate) fn command_payload_serialize_failed(error: impl std::fmt::Display) -> erp_core::Error {
    erp_core::Error::from(format!("业务命令请求序列化失败: {error}"))
}

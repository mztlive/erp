/// 权限文本解析错误；不依赖身份设施或业务错误类型。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParsePermissionError {
    #[error("权限必须使用 resource:action 格式")]
    InvalidFormat,
    #[error("权限只能包含一个冒号分隔符")]
    ExtraSeparator,
    #[error("{0}不能为空")]
    Empty(&'static str),
    #[error("{0}长度不能超过128个字符")]
    TooLong(&'static str),
    #[error("{0}不能包含斜杠")]
    Slash(&'static str),
    #[error("{0}包含非法字符")]
    InvalidCharacters(&'static str),
}

pub(crate) const PERMISSION_RESOURCE: &str = "权限资源";
pub(crate) const PERMISSION_ACTION: &str = "权限动作";

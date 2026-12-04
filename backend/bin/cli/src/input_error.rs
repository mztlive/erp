use clap::error::ErrorKind;

/// 输入错误不保留底层错误，防止 JSON 值或路径被打印。
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum InputError {
    #[error("凭据输入读取失败；请检查本地文件或标准输入")]
    Read,
    #[error("凭据输入必须为本地普通文件；使用 --file - 读取标准输入")]
    NotRegularFile,
    #[error("凭据输入超过 65536 字节上限")]
    TooLarge,
    #[error("凭据 JSON 格式或字段无效；输入内容已隐藏")]
    InvalidJson,
}

pub(crate) fn invalid_arguments(kind: ErrorKind) -> clap::Error {
    clap::Error::raw(kind, "命令参数无效；请使用 --help。京东凭据只允许通过 --file 读取，不接受令牌参数。")
}

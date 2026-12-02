use crate::Error;

pub(crate) fn shanghai_today_failed() -> Error {
    Error::Internal("无法形成 Asia/Shanghai 时区".into())
}

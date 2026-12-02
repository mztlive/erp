use crate::Error;

pub(crate) fn configuration_record_not_configured() -> Error {
    Error::ValidationError("此业务操作尚未配置审计记录，请联系管理员".into())
}

use crate::Error;

pub(crate) fn node_missing() -> Error {
    Error::Internal("正式分配缺少节点执行证据".into())
}

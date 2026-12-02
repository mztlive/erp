use crate::Error;

pub(crate) fn time_disallowed() -> Error {
    Error::ValidationError("发生时间区间下界不得晚于上界".into())
}

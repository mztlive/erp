use crate::Error;

pub(crate) fn payable_source_missing() -> Error {
    Error::Internal("应付子账来源引用缺失".into())
}

pub(crate) fn receivable_source_missing() -> Error {
    Error::Internal("应收子账来源引用缺失".into())
}

pub(crate) fn required_ids_write_off_missing() -> Error {
    Error::Internal("核销分配必要引用缺失".into())
}

pub(crate) fn write_off_missing() -> Error {
    Error::Internal("核销分录子账引用缺失".into())
}

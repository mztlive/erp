use crate::Error;

pub(crate) fn catalog_batch_invalid() -> Error {
    Error::ValidationError("目录池核对批次须为1至100条".into())
}

pub(crate) fn catalog_connection_missing() -> Error {
    Error::ValidationError("目录成员的连接或订货规格缺失".into())
}

pub(crate) fn catalog_connection_owner_mismatch() -> Error {
    Error::ConflictError("目录池扫描账号、连接或供应商归属已变化".into())
}

pub(crate) fn catalog_incomplete() -> Error {
    Error::ConflictError("目录池仍有旧成员未完成核对".into())
}

pub(crate) fn catalog_not_found() -> Error {
    Error::NotFound("原目录池扫描证据不存在".into())
}

pub(crate) fn catalog_scope_conflict() -> Error {
    Error::ConflictError("原目录池完整范围资格已失效".into())
}

pub(crate) fn connection_binding_conflict() -> Error {
    Error::ConflictError("该连接已绑定其他供应商账号，请新建连接保留原来源命名空间".into())
}

pub(crate) fn connection_catalog_conflict() -> Error {
    Error::ConflictError("该账号连接已有目录池扫描进行中，请恢复原任务".into())
}

pub(crate) fn finish_reconciliation_product_scope_disallowed() -> Error {
    Error::ConflictError("商品池范围未核实，不能完成负向核对".into())
}

pub(crate) fn product_invalid() -> Error {
    Error::ValidationError("商品池页面或成员证据不完整".into())
}

pub(crate) fn product_mismatch() -> Error {
    Error::ConflictError("商品池页面与原检查点不一致，请恢复原页面".into())
}

pub(crate) fn product_scope_disallowed() -> Error {
    Error::ConflictError("商品池范围尚未完整扫描，不能声明结束".into())
}

pub(crate) fn product_scope_invalid() -> Error {
    Error::ValidationError("成员页面不属于已冻结的商品池范围".into())
}

pub(crate) fn product_scope_out_of_range() -> Error {
    Error::ValidationError("商品池扫描进度超出范围".into())
}

pub(crate) fn product_source_invalid() -> Error {
    Error::ValidationError("商品池成员不属于本轮来源范围".into())
}

pub(crate) fn product_supplier_conflict() -> Error {
    Error::ConflictError("旧商品池成员不属于当前账号或供应商".into())
}

pub(crate) fn product_supplier_owner_mismatch() -> Error {
    Error::ConflictError("商品池成员供应商归属冲突".into())
}

pub(crate) fn product_task_owner_mismatch() -> Error {
    Error::ValidationError("商品池扫描任务或归属无效".into())
}

pub(crate) fn supplier_product_invalid() -> Error {
    Error::ValidationError("供应商授权商品池范围无效".into())
}

pub(crate) fn validate_pool_product_scope_disallowed() -> Error {
    Error::ValidationError("空商品池范围不能携带成员或后续页面".into())
}

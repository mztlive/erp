use erp_supplier_orders::Error;

pub(crate) fn supplier_callback_missing() -> Error {
    Error::NotFound("供应商回调未配置".into())
}

// 付款任务复用当前执行器。只有拥有该事务的命令可能交付提交后回读错误。
pub(crate) fn payment_task_error(error: Error) -> Error {
    match error {
        Error::CommittedResultUnavailable(_) => {
            Error::Internal("PAYMENT_TASK_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
        },
        error => error,
    }
}

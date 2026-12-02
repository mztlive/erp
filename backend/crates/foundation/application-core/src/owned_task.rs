use std::future::Future;

use crate::Error;

/// 把关键操作交给独立 Tokio 任务。任务启动后，即使等待方取消，操作仍能完成提交或收尾。
/// 业务错误原样返回并在任务内记录；任务 panic 或被终止则转换为内部错误。
pub async fn await_owned<T, E, F>(name: &'static str, operation: F) -> std::result::Result<T, E>
where
    T: Send + 'static,
    E: From<Error> + std::fmt::Display + Send + 'static,
    F: Future<Output = std::result::Result<T, E>> + Send + 'static,
{
    tokio::spawn(async move {
        let result = operation.await;
        if let Err(error) = &result {
            tracing::error!(
                task = name,
                error = %error,
                "Owned background operation failed"
            );
        }
        result
    })
    .await
    .map_err(|error| E::from(Error::owned_task_join_failed(name, error)))?
}

#[cfg(test)]
mod tests {
    use crate::Error;

    #[tokio::test]
    async fn join_error_maps_to_internal_error() {
        // 本地 Cranelift codegen 下 catch_unwind 不可靠，panic 会穿过 JoinHandle；
        // 用 abort 产生同等 JoinError，验证映射合同。
        let handle = tokio::spawn(std::future::pending::<()>());
        handle.abort();
        let join_error = handle.await.expect_err("aborted task must yield JoinError");

        let error = Error::owned_task_join_failed("测试", join_error);
        assert!(matches!(
            error,
            Error::Internal(message) if message.contains("测试后台任务异常终止")
        ));
    }
}

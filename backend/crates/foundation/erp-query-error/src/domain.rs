/// 按相同分类将领域错误移交给查询调用方，移动原有载荷。
#[macro_export]
macro_rules! impl_query_error_conversion {
    ($provider:ident $(, $extra:ident)*) => {
        impl From<$provider> for $crate::Error {
            fn from(error: $provider) -> Self {
                match error {
                    $provider::Internal(payload) => Self::Internal(payload),
                    $provider::NotFound(payload) => Self::NotFound(payload),
                    $provider::ValidationError(payload) => Self::ValidationError(payload),
                    $provider::InvalidInput(payload) => Self::InvalidInput(payload),
                    $provider::BusinessLogicError(payload) => Self::BusinessLogicError(payload),
                    $provider::ConflictError(payload) => Self::ConflictError(payload),
                    $provider::ReceiptDuplicate(payload) => Self::ReceiptDuplicate(payload),
                    $provider::TransientTransaction(payload) => Self::TransientTransaction(payload),
                    $provider::Forbidden(payload) => Self::Forbidden(payload),
                    $provider::Unauthenticated(payload) => Self::Unauthenticated(payload),
                    $provider::Logic(payload) => Self::Logic(payload),
                    $provider::OutcomeUnknown(payload) => Self::OutcomeUnknown(payload),
                    $provider::RepositoryError(payload) => Self::RepositoryError(payload),
                    $( $provider::$extra(payload) => Self::$extra(payload), )*
                }
            }
        }
    };
}

pub use erp_query_error::{Error, Result};

pub(crate) mod formatting;
pub(crate) mod freeze;
pub(crate) mod messages;

use erp_workflow::Error as WorkflowError;
pub(crate) fn map_workflow_error(error: Error) -> WorkflowError {
    match error {
        Error::Internal(message) => WorkflowError::Internal(message),
        Error::NotFound(message) => WorkflowError::NotFound(message),
        Error::ValidationError(message) => WorkflowError::ValidationError(message),
        Error::InvalidInput(message) => WorkflowError::InvalidInput(message),
        Error::BusinessLogicError(message) => WorkflowError::BusinessLogicError(message),
        Error::ConflictError(message) => WorkflowError::ConflictError(message),
        Error::ReceiptDuplicate(error) => WorkflowError::ReceiptDuplicate(error),
        Error::TransientTransaction(error) => WorkflowError::TransientTransaction(error),
        Error::Forbidden(message) => WorkflowError::Forbidden(message),
        Error::Unauthenticated(message) => WorkflowError::Unauthenticated(message),
        Error::Logic(error) => WorkflowError::Logic(error),
        Error::Rbac(message) => WorkflowError::Rbac(message),
        Error::OutcomeUnknown(error) => WorkflowError::OutcomeUnknown(error),
        Error::CommittedResultUnavailable(_) => {
            WorkflowError::Internal("WORKFLOW_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
        },
        Error::RepositoryError(error) => WorkflowError::from(error),
        Error::Coded(code) => WorkflowError::Coded(code),
    }
}

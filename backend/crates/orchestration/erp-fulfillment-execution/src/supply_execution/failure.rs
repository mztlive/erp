//! 供应执行消费的集成错误分类转换。
use erp_integration::entity::integration_ops::ErrorClass;
use erp_supply::entity::failure::SupplierFailureClass;

pub(super) fn integration_class(class: SupplierFailureClass) -> ErrorClass {
    match class {
        SupplierFailureClass::CapabilityGap => ErrorClass::CapabilityGap,
        SupplierFailureClass::MappingError => ErrorClass::MappingError,
        SupplierFailureClass::BusinessRejected => ErrorClass::BusinessRejected,
        SupplierFailureClass::TransientFailure => ErrorClass::TransientFailure,
        SupplierFailureClass::ResultUnknown => ErrorClass::ResultUnknown,
        SupplierFailureClass::AuthSignature => ErrorClass::AuthSignature,
        SupplierFailureClass::RateLimited => ErrorClass::RateLimited,
        SupplierFailureClass::OutOfOrder => ErrorClass::OutOfOrder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_failure_classes_keep_identical_wire_codes() {
        for class in [
            SupplierFailureClass::CapabilityGap,
            SupplierFailureClass::MappingError,
            SupplierFailureClass::BusinessRejected,
            SupplierFailureClass::TransientFailure,
            SupplierFailureClass::ResultUnknown,
            SupplierFailureClass::AuthSignature,
            SupplierFailureClass::RateLimited,
            SupplierFailureClass::OutOfOrder,
        ] {
            let mapped = integration_class(class);
            assert_eq!(serde_json::to_value(class).unwrap(), serde_json::to_value(mapped).unwrap());
        }
    }
}

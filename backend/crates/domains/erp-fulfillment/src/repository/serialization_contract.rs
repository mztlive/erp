//! 原履约枚举 JSON 稳定代码与展示标签合同；仅在内存运行。

use crate::entity::fulfillment::*;

#[test]
fn enum_serde_codes_and_labels_stay_stable() {
    assert_eq!(serde_json::to_string(&PurchaseReceiptState::Posted).unwrap(), "\"POSTED\"");
    assert_eq!(serde_json::to_string(&QualityResult::Partial).unwrap(), "\"PARTIAL\"");
    assert_eq!(PurchaseReceiptState::Reversed.label(), "已冲正");

    assert_eq!(serde_json::to_string(&DeliveryType::SupplierDirect).unwrap(), "\"SUPPLIER_DIRECT\"");
    assert_eq!(serde_json::to_string(&DeliveryState::Signed).unwrap(), "\"SIGNED\"");
    assert_eq!(DeliveryState::Shipped.label(), "已发货");

    assert_eq!(serde_json::to_string(&FulfillmentResult::PartialSuccess).unwrap(), "\"PARTIAL_SUCCESS\"");
    assert_eq!(serde_json::to_string(&ElectronicDeliveryState::Confirmed).unwrap(), "\"CONFIRMED\"");
    assert_eq!(ElectronicDeliveryState::Confirmed.label(), "已确认");

    assert_eq!(serde_json::to_string(&ServiceFulfillmentState::Confirmed).unwrap(), "\"CONFIRMED\"");
    assert_eq!(ServiceFulfillmentState::Reversed.label(), "已冲正");

    assert_eq!(serde_json::to_string(&CustomerAcceptanceState::Posted).unwrap(), "\"POSTED\"");
    assert_eq!(CustomerAcceptanceState::Reversed.label(), "已冲正");

    assert_eq!(
        serde_json::to_string(&FulfillmentFactType::ElectronicDelivery).unwrap(),
        "\"ELECTRONIC_DELIVERY\""
    );
    assert_eq!(serde_json::to_string(&AllocationAction::Reverse).unwrap(), "\"REVERSE\"");
    assert_eq!(FulfillmentFactType::ServiceFulfillment.label(), "服务履约");
}

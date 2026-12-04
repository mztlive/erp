//! 履约 MongoDB 拥有仓储与事务内持久化。

mod command_receipt;
pub mod extensions;
pub mod fulfillment;
/// [`persistence_core::Repository`] 的集合范围别名。
///
/// 领域方法以泛型仓储上的扩展 trait 提供。
pub mod owned {
    pub type CustomerAcceptanceRepository<'a> =
        persistence_core::Repository<'a, crate::entity::fulfillment::CustomerAcceptance>;

    pub type DeliveryRepository<'a> = persistence_core::Repository<'a, crate::entity::fulfillment::Delivery>;

    pub type ElectronicDeliveryRepository<'a> =
        persistence_core::Repository<'a, crate::entity::fulfillment::ElectronicDelivery>;

    pub type PurchaseReceiptRepository<'a> =
        persistence_core::Repository<'a, crate::entity::fulfillment::PurchaseReceipt>;

    pub type ServiceFulfillmentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::fulfillment::ServiceFulfillment>;
}
/// 集合仓储扩展 trait。
pub mod prelude {
    pub use super::fulfillment::{
        CustomerAcceptanceRepositoryExt, DeliveryRepositoryExt, ElectronicDeliveryRepositoryExt,
        PurchaseReceiptRepositoryExt, ServiceFulfillmentRepositoryExt,
    };
}
pub mod receipt_confirmation;

pub use command_receipt::{FulfillmentCommandExt, FulfillmentCommandReceiptRepository};
pub use extensions::FulfillmentExt;
pub use fulfillment::{
    CustomerAcceptanceRepositoryExt, DeliveryRepositoryExt, ElectronicDeliveryRepositoryExt,
    PurchaseReceiptRepositoryExt, ServiceFulfillmentRepositoryExt,
};

#[cfg(test)]
mod serialization_contract;

mod address_arrangement;
pub use address_arrangement::AddressArrangementExt;

pub mod fulfillment_queue;

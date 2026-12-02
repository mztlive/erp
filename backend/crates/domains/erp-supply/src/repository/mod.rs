//! 供应链拥有仓储及窄访问器。

pub mod delivery_template;
mod extensions;
pub mod handover_receipt;
pub mod organization;
/// Collection-scoped aliases for [`persistence_core::Repository`].
///
/// Domain-specific methods are extension traits on the generic repository.
pub mod owned {
    pub type BusinessCapabilityConfirmationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_api::BusinessCapabilityConfirmation>;
    pub type SupplierApiCapabilityRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_api::SupplierApiCapability>;
    pub type SupplierApiConnectionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_api::SupplierApiConnection>;
    pub type SupplierConnectionCommandReceiptRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_api::SupplierConnectionCommandReceipt>;
    pub type SupplierHealthCheckRunRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_api::SupplierHealthCheckRun>;
    pub type SupplierFulfillmentItemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierFulfillmentItem>;
    pub type SupplierFulfillmentOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierFulfillmentOrder>;
    pub type SupplierDeliveryTemplateRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_offering::SupplierDeliveryTemplate>;
    pub type SupplierOfferingRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_offering::SupplierOffering>;
    pub type SupplierOfferingAvailabilityRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_offering::SupplierOfferingAvailability>;
    pub type SupplierOfferingCommandRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_offering::SupplierOfferingCommand>;
    pub type SupplierOfferingRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_offering::SupplierOfferingRevision>;
    pub type SupplierOrderActionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierOrderAction>;
    pub type SupplierOrderActionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierOrderActionLine>;
    pub type SupplierOrderStatusHistoryRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierOrderStatusHistory>;
    pub type SupplierRefundAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierRefundAllocation>;
    pub type SupplierRefundFactRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_fulfillment::SupplierRefundFact>;
    pub type SupplierSettlementDifferenceRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_settlement::SupplierSettlementDifference>;
    pub type SupplierSettlementDifferenceEvidenceRepository<'a> = persistence_core::Repository<
        'a,
        crate::entity::supplier_settlement::SupplierSettlementDifferenceEvidence,
    >;
    pub type SupplierSettlementItemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_settlement::SupplierSettlementItem>;
    pub type SupplierSettlementSourceEvidenceRepository<'a> = persistence_core::Repository<
        'a,
        crate::entity::supplier_settlement::SupplierSettlementSourceEvidence,
    >;
    pub type SupplierSettlementStatementRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier_settlement::SupplierSettlementStatement>;
}
/// Extension traits for collection repositories.
pub mod prelude {
    pub use super::delivery_template::{
        OfferingDeliveryTemplateRepositoryExt, SupplierDeliveryTemplateRepositoryExt,
    };
    pub use super::supplier_api::{
        BusinessCapabilityConfirmationRepositoryExt, SupplierApiCapabilityRepositoryExt,
        SupplierApiConnectionRepositoryExt, SupplierConnectionCommandReceiptRepositoryExt,
        SupplierHealthCheckRunRepositoryExt,
    };
    pub use super::supplier_fulfillment::{
        SupplierFulfillmentItemRepositoryExt, SupplierFulfillmentOrderRepositoryExt,
        SupplierOrderActionLineRepositoryExt, SupplierOrderActionRepositoryExt,
        SupplierOrderStatusHistoryRepositoryExt, SupplierRefundAllocationRepositoryExt,
        SupplierRefundFactRepositoryExt,
    };
    pub use super::supplier_offering::{
        SupplierOfferingAvailabilityRepositoryExt, SupplierOfferingCommandRepositoryExt,
        SupplierOfferingRepositoryExt, SupplierOfferingRepositoryQueryExt,
        SupplierOfferingRevisionRepositoryExt, SupplierOfferingRevisionRepositoryQueryExt,
    };
    pub use super::supplier_settlement::{
        SupplierSettlementDifferenceEvidenceRepositoryExt, SupplierSettlementDifferenceRepositoryExt,
        SupplierSettlementItemRepositoryExt, SupplierSettlementSourceEvidenceRepositoryExt,
        SupplierSettlementStatementRepositoryExt,
    };
}
pub mod sku_delivery_coverage;
pub mod supplier_api;
pub mod supplier_catalog;
pub mod supplier_fulfillment;
pub mod supplier_offering;
pub mod supplier_settlement;

pub use extensions::{SupplierApiExt, SupplierFulfillmentExt, SupplierOfferingExt, SupplierSettlementExt};
pub use prelude::{
    BusinessCapabilityConfirmationRepositoryExt, SupplierApiCapabilityRepositoryExt,
    SupplierApiConnectionRepositoryExt, SupplierConnectionCommandReceiptRepositoryExt,
    SupplierFulfillmentItemRepositoryExt, SupplierFulfillmentOrderRepositoryExt,
    SupplierHealthCheckRunRepositoryExt, SupplierOfferingAvailabilityRepositoryExt,
    SupplierOfferingCommandRepositoryExt, SupplierOfferingRepositoryExt, SupplierOfferingRepositoryQueryExt,
    SupplierOfferingRevisionRepositoryExt, SupplierOfferingRevisionRepositoryQueryExt,
    SupplierOrderActionLineRepositoryExt, SupplierOrderActionRepositoryExt,
    SupplierOrderStatusHistoryRepositoryExt, SupplierRefundAllocationRepositoryExt,
    SupplierRefundFactRepositoryExt, SupplierSettlementDifferenceEvidenceRepositoryExt,
    SupplierSettlementDifferenceRepositoryExt, SupplierSettlementItemRepositoryExt,
    SupplierSettlementSourceEvidenceRepositoryExt, SupplierSettlementStatementRepositoryExt,
};
pub use sku_delivery_coverage::SkuDeliveryCoverageStore;
pub use supplier_offering::{SupplierOfferingFilter, SupplierOfferingRow};

//! 库存 MongoDB 仓储与访问器。

mod cancellation;
pub mod extensions;
pub use cancellation::StockAdjustmentCancellationExt;
pub mod inventory;
/// [`persistence_core::Repository`] 的按集合别名。
///
/// 领域方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type StockAdjustmentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::inventory::StockAdjustment>;

    pub type StockAdjustmentLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::inventory::StockAdjustmentLine>;

    pub type StockBalanceRepository<'a> =
        persistence_core::Repository<'a, crate::entity::inventory::StockBalance>;

    pub type StockMovementRepository<'a> =
        persistence_core::Repository<'a, crate::entity::inventory::StockMovement>;

    pub type StockReservationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::inventory::StockReservation>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::fulfillment_facts::StockReservationRepositoryFulfillmentExt;
    pub use super::inventory::{
        StockAdjustmentLineRepositoryExt, StockAdjustmentRepositoryExt, StockBalanceRepositoryExt,
        StockMovementRepositoryExt, StockReservationRepositoryExt,
    };
}

mod fulfillment_facts;

pub use extensions::InventoryExt;
pub use fulfillment_facts::StockReservationRepositoryFulfillmentExt;
pub use inventory::{
    AdjustmentSnapshotReadFilter, InventoryRepository, InventorySearch, StockAdjustmentFilter,
    StockAdjustmentLineRepositoryExt, StockAdjustmentRepositoryExt, StockAdjustmentRow, StockBalanceFilter,
    StockBalanceRepositoryExt, StockBalanceRow, StockMovementFilter, StockMovementRepositoryExt,
    StockMovementRow, StockReservationFilter, StockReservationRepositoryExt, StockReservationRow,
};
pub use owned::{
    StockAdjustmentLineRepository, StockAdjustmentRepository, StockBalanceRepository,
    StockMovementRepository, StockReservationRepository,
};

#[cfg(test)]
mod bson_roundtrip;

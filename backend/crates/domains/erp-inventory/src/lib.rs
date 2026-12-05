//! 库存领域：库存余额、流水、预占与调整。

pub mod authorization;
pub mod dto;
pub mod entity;
mod error;
pub mod indexes;
pub mod ports;
pub mod repository;
pub mod service;

pub use application_core::PageView;
pub use dto::*;
pub use entity::inventory::{
    AdjustmentReasonType, MovementDirection, MovementType, ReservationEntryType, ReservationStatus,
    StockAdjustment, StockAdjustmentApprovalSnapshot, StockAdjustmentData, StockAdjustmentId,
    StockAdjustmentLine, StockAdjustmentLineData, StockAdjustmentLineId, StockAdjustmentLineUpdate,
    StockAdjustmentSnapshotFact, StockAdjustmentState, StockAdjustmentUpdate, StockBalance, StockBalanceData,
    StockBalanceId, StockBalanceUpdate, StockMovement, StockMovementData, StockMovementId, StockReservation,
    StockReservationData, StockReservationEntry, StockReservationEntryData, StockReservationEntryId,
    StockReservationId, StockReservationSourceType, StockReservationUpdate,
};
pub use error::{Error, Result};
pub use ports::{
    AuthorizationPort, InventoryAction, InventoryAuthorization, InventoryQuery, InventoryScopeMeta,
};
pub use repository::{
    InventoryExt, InventoryRepository, StockAdjustmentFilter, StockAdjustmentLineRepository,
    StockAdjustmentLineRepositoryExt, StockAdjustmentRepository, StockAdjustmentRepositoryExt,
    StockAdjustmentRow, StockBalanceFilter, StockBalanceRepository, StockBalanceRepositoryExt,
    StockBalanceRow, StockMovementFilter, StockMovementRepository, StockMovementRepositoryExt,
    StockMovementRow, StockReservationFilter, StockReservationRepository, StockReservationRepositoryExt,
    StockReservationRepositoryFulfillmentExt, StockReservationRow,
};
pub use service::{InventoryService, apply_posted_adjustment, build_adjustment_line_updates};

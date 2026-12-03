//! 供应商品库选品的冻结预览、逐项命令与原子结果。

mod batch;
mod batch_work;
mod work_repository;
pub use batch_work::{BatchWork, BatchWorkPhase, BatchWorkRequest, BatchWorkStatus};
pub use work_repository::{ensure_work_indexes, update_draft_chunk, work_requests};
mod batch_anchor;
mod batch_history;
mod batch_preparation;
mod batch_pricing;
mod batch_repository;
mod selection_repository;
mod selection_view;
pub use batch_preparation::{BatchPreparation, PreparationAction, PreparationStatus};
pub use selection_repository::{
    SELECTION_PAGE_SIZE, SelectionPage, ensure_preparation_indexes, insert_prepared_items,
    insert_selection_pages, selection_by_request, selection_page,
};
pub use selection_view::{SelectionView, selection_view};
mod batch_values;
mod media;
mod model;
mod pricing;
mod pricing_draft;
mod repository;

pub use batch::*;
pub use batch_anchor::{BatchAnchorTarget, BatchMatchAnchor};
pub use batch_history::{BatchHistoryEntry, BatchHistoryStatus, batch_history};
pub use batch_repository::{
    BatchAdoptionExt, batch_counts_by_batches, batch_item_by_source, batch_items, due_batch_items,
    ensure_batch_indexes, find_batch_by_actor, has_inflight_batch_items, list_batches_by_actor,
    recent_batches, runnable_batches, uncertain_batch_items,
};
pub use batch_values::{BatchPriceWarning, BatchSalesEdit, BatchSalesValues, BatchValue, BatchValuePatch};
pub use model::*;
pub use pricing::{BatchPricing, FillPolicy, PriceRule, ValueOrigin};
pub use pricing_draft::{BatchPricingDraft, DraftPriceValue, PriceRuleDraft};
pub use repository::{CatalogAdoptionExt, ensure_indexes, has_product_receipt};

mod batch_conflicts;
pub use batch_conflicts::mark_product_mapping_conflicts;

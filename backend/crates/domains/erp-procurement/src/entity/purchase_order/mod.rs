//! 域 D15 `purchase_order`：purchase_order、purchase_order_submission(+line)、
//! purchase_order_revision(+line)、purchase_line_sales_allocation、purchase_change_order、
//! purchase_change_submission(+line)（页面：W08）。
//!
//! 字段字典与唯一约束见数据模型 §6.6；公共字段归属按 §4.3 判定：
//! - `purchase_order` / `purchase_change_order` 是可编辑单据草稿 → 组合
//!   [`erp_core::common::StableBase`]，主状态机见 §7.4；
//! - `purchase_order_submission` / `purchase_change_submission` 是不可变提交，
//!   字段按 §6.6 字典精确建模（`submission_no`、`submitted_at`/`submitted_by`），
//!   不套用 FactBase（无 `fact_no`/`occurred_at`/`recorded_at` 语义字段）；
//! - `purchase_order_revision`(+line) 是不可变生效版本 → 组合
//!   [`erp_core::common::RevisionBase`]，并按 §4.4 内联结构化快照
//!   （供应商名称、付款条件门禁、商品名称、规格、单位）；
//! - `purchase_line_sales_allocation` 是分配明细，按 §6.6 字典精确建模。
//!
//! 实体层无跨域依赖：只引用 `erp_core::ids` 的 ID newtype 与 `common` 基元；
//! 跨聚合校验（超行量分配、逐行引用采购确认、表头行汇总守恒）留给 P3，条目见各文件注释。

mod allocation;
mod business_date;
mod cancelled_draft;
mod change_order;
mod command_receipt;
mod command_result;
mod coverage;
mod coverage_summary;
mod creation_basis;
mod delivery_allocation;
mod delivery_capacity;
mod delivery_judgement;
mod draft_edit;
mod expense;
mod inquiry_expense;
pub use inquiry_expense::InquiryExpenseSource;
mod line_amounts;
mod line_common;
pub use delivery_allocation::PurchaseDeliveryAllocation;
pub use delivery_capacity::{
    DeliveryEdit, DeliveryFields, RowCheck, delivery_edits, remaining_delivery_capacity,
};
pub use delivery_judgement::{
    BulkOrderQuantity, OfferingDeliveryFact, PurchaseDeliveryJudgement, PurchaseFreightWaiver,
    PurchaseSourcingDelivery, ensure_bulk_direct_minimum, judge_line_delivery,
};
mod inquiry_quote;
mod offering_source;
pub use inquiry_quote::{PurchaseInquiryAddress, PurchaseInquiryQuoteSource};
mod order;
mod payment_subject;
mod purchase_revision;
mod purchase_submission;
mod purchase_submission_line;
mod revision_rollup;
mod snapshot;
mod source_impact;
mod source_update;
mod sourcing_plan;
mod types;

pub use allocation::{
    CurrentSalesAllocationLine, CurrentSalesAllocationPlan, CurrentSalesAllocationPlanError,
    PurchaseLineSalesAllocation, PurchaseLineSalesAllocationData,
};
pub use business_date::business_date_of;
pub use change_order::{
    ChangeQuantityBound, PurchaseChangeOrder, PurchaseChangeOrderData, PurchaseChangeOrderStatus,
    PurchaseChangeOrderUpdate, PurchaseChangeSubmission, PurchaseChangeSubmissionData,
    PurchaseChangeSubmissionLine, PurchaseChangeSubmissionLineData, build_change_quantity_bounds,
    validate_change_quantities,
};
pub use command_receipt::{
    PurchaseCommandFingerprint, PurchaseCommandReceipt, PurchaseCommandReceiptError,
    PurchaseCommandReceiptIdentity, PurchaseReceiptResult, digest_parts, payload_fingerprint,
};
pub use coverage::{
    HistoricalSalesLineFact, ProcurementCoverageFacts, SalesProcurementCoverage,
    SalesProcurementCoverageLine, build_procurement_coverage,
};
pub use coverage_summary::ProcurementCoverageSummary;
pub use creation_basis::{
    BasisGroup, BasisLine, BasisScope, CreationBasisFacts, LineSupply, RequestedLine, basis_id_for,
    basis_scope_key, compose_basis_id, maximum_create_quantity, normalize_requested_lines, purchase_options,
    purchase_type_from_product_kind, stable_line_id, supply_cost,
};
pub use draft_edit::{
    DraftLineEdit, DraftLineEditViolation, validate_draft_line_edits, validate_rebased_draft_line_edits,
};
pub use expense::{
    EXPENSE_DESCRIPTION_MAX_LEN, ExpenseLineState, PurchaseExpenseCategory, PurchaseExpenseDetail,
    PurchaseExpenseOccurrence, PurchaseExpenseOccurrenceData, validate_change_expenses,
};
pub use line_amounts::{LineAmountViolation, PurchaseLineInput, compute_header_totals};
pub(crate) use line_amounts::{zero_amount, zero_rate};
pub use offering_source::{PurchaseOfferingSource, inherit_revision_sources, inherit_submission_sources};
pub use order::{
    ProgressStatus, PurchaseOrder, PurchaseOrderData, PurchaseOrderStatus, PurchaseOrderUpdate,
    PurchaseReviewStatus,
};
pub use payment_subject::PaymentSubjectSnapshot;
pub use purchase_revision::{
    PurchaseOrderRevision, PurchaseOrderRevisionData, PurchaseOrderRevisionLine,
    PurchaseOrderRevisionLineData,
};
pub use purchase_submission::{
    PurchaseOrderReviewDecision, PurchaseOrderSubmission, PurchaseOrderSubmissionData,
    PurchaseOrderSubmissionLine, PurchaseOrderSubmissionLineData, PurchaseOrderSubmissionUpdate,
    SubmissionStatus,
};
pub(crate) use revision_rollup::current_line_for_return;
pub use revision_rollup::{
    purchase_line_stable_key, receipt_progress_after_change, receipt_progress_after_returns,
    rekey_to_current_lines, rollup_by_stable_key,
};
pub use snapshot::{PaymentTermSnapshot, SupplierSnapshot};
pub use source_impact::{
    PurchaseSourceImpact, PurchaseSourceState, SourceImpactKind, SourceImpactKindCode, SourceImpactReason,
    SourceImpactReasonWire, evaluate_source_impacts, predict_source_impacts,
};
pub use source_update::{
    PurchaseSourceResolution, PurchaseSourceUpdate, PurchaseSourceUpdateStatus, SourceUpdateOpening,
    describe_reason, maintained_baselines,
};
pub use sourcing_plan::{
    RequestedStockLine, SourcingAssignment, SourcingAssignmentSet, SourcingDraftPlan, SourcingPlan,
    SourcingPlanError, StockAllocationPlan, StockBasisGroup, StockBasisLine, SupplySourceType,
    stock_basis_id_for,
};
pub use types::{FulfillmentResponsibility, PurchaseLineType, PurchaseType, SupplyPriceBasis};

mod sourcing_quantity;
pub use command_result::{
    CreationReceipt, PurchaseSubmitReceipt, SaveDraftReceipt, SourcingOrderReceipt, SourcingReceipt,
    SourcingTaskStatus, VoidDraftReceipt,
};
pub use sourcing_quantity::ensure_sourcing_quantity;

mod return_settlement;
pub use return_settlement::{ReturnSettlementBasis, ReturnSettlementDecision};

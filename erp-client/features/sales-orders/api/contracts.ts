import type { SourceImpactReasonWire } from "@/features/purchase-orders/lib/source-impact"
import type { SalesDeliveryAllocation } from "../types"
// 本文件是销售单域共享的 API 契约类型表：除 PERMISSION_VERSION 外全部为类型声明，
// 无任何逻辑，按声明式数据表保留单文件，避免拆分出零散的纯类型模块。
import type { DocumentApprovalViewDto } from "@/features/approval-workflow/types"
import type {
    SalesOrderListItem,
    SalesOrderOrigin,
} from "@/features/sales-orders/types"

// ─── 导出视图类型（保持 queries 契约） ───────────────────────────────────────

export type SalesOrderDetailView = SalesOrderListItem & {
    currentWork?: BackendSalesOrderCurrentWork[]
    inquirySource?: import("./inquiry-basis").InquirySalesSourceSnapshot | null
    loadWarnings?: Array<{
        source: string
        failure: import("@/lib/api/errors").ErrorPresentation
    }>
    selectionSource?: import("./selection-basis").SalesSelectionSource | null
    /** 详情内原地登记票款时使用的经营客户与结算主体稳定身份。 */
    customerId?: string
    settlementPartyId?: string
    evidenceFiles?: Array<{ id: string; fileName: string }>
    evidenceFileAssetIds?: string[]
    acceptance?: {
        acceptedQuantity: string
        note: string
        reference: string
        postedAt: string
    } | null
    permissionVersion: string
    sourceAsOf: string
    queriedAt: string
    changeOrderEmptyReason?: string | null
    changeOrderScopeVersion?: string
}

export type SalesOrdersListQuery = {
    scopeVersion?: string
    ownerUserIds?: string
    orgUnitIds?: string
    includeDescendants?: boolean
    page: number
    pageSize: number
    search?: string
    customerId?: string
    contractId?: string
    hasContract?: boolean
    createdBy?: string
    nature?: "all" | "physical_service" | "card_voucher"
    /** 四个固定工作视图；"mine"/"createdByMe" 需要 `currentUserId`。 */
    summary?: "all" | "mine" | "createdByMe" | "exception"
    /** 当前登录人账号 id；"待我处理"/"我创建的" 视图按此过滤创建人。 */
    currentUserId?: string
    origin?: "all" | SalesOrderOrigin
    commercialStatus?: string
    reviewStatus?: string
    fulfillment?: string
    collection?: string
    invoice?: string
    closeStatus?: string
    createdFrom?: number
    createdTo?: number
    sortBy?:
        | "documentNumber"
        | "contractNumber"
        | "amountGross"
        | "ownerName"
        | "submittedAt"
    sortDir?: "asc" | "desc"
}

export type SalesOrderListView = {
    emptyReason?: string | null
    scopeVersion?: string
    policyVersion?: number
    organizationVersion?: number
    scopeSummary?: string
    asOf?: string
    ownershipBasis?: string
    items: SalesOrderListItem[]
    total: number
    page: number
    pageSize: number
    queriedAt: string
}

export const PERMISSION_VERSION = "pv-w05-1"

// ─── 后端原始形状 ────────────────────────────────────────────────────────────

export type PageView<T> = {
    items: T[]
    total: number
    page: number
    page_size: number
}

/**
 * 服务端权威计算的当前阶段（替代前端字符串拼接）；列表与详情共用同一形状
 * ——责任人/时限走整页批量查询，不是逐行查询，列表接口也带得起。
 */
export type BackendStageSummary = {
    code: string
    label: string
    tone: string
    owner_role?: string | null
    owner_user_id?: string | null
    owner_user_name?: string | null
    due_at?: number | null
}

/** 销售单当前版本的采购数量覆盖。 */
export type BackendPurchaseCoverageLine = {
    sales_order_line_id: string
    line_no: number
    item_name: string
    specification?: string | null
    unit?: string | null
    total_quantity: string
    covered_quantity: string
    remaining_quantity: string
    excess_quantity?: string
}

/** 受销售变更影响、尚未处理完成的采购单。 */
export type BackendProcurementSourceUpdate = {
    purchase_order_id: string
    purchase_no: string
    status: string
    status_label: string
    supplier_name?: string | null
    owner_name?: string | null
    blocks_payment: boolean
    awaiting_submission?: boolean
    reasons: SourceImpactReasonWire[]
}

export type BackendPurchaseCoverage = {
    lines?: BackendPurchaseCoverageLine[]
    total_quantity: string
    covered_quantity: string
    remaining_quantity: string
    excess_quantity?: string
    progress: string
    source_changed: boolean
    affected_purchase_count?: number
    awaiting_submission_count?: number
    source_updates?: BackendProcurementSourceUpdate[]
}

/** 服务端权威计算的结案资格。 */
export type BackendCloseEligibility = {
    fulfillment_complete: boolean
    receivable_settled: boolean
    invoice_complete: boolean
    eligible_to_close: boolean
    blockers: string[]
    note: string
}

export type BackendSalesOrderView = {
    id: string
    order_no: string
    business_type: "VOUCHER" | "GOODS_SERVICE" | string
    origin_system: "MALL" | "ERP" | string
    customer_id: string
    customer_name?: string | null
    contract_id?: string | null
    commercial_status: string
    review_status: string
    fulfillment_progress: string
    collection_progress: string
    invoice_progress: string
    close_status: string
    effective_at?: number | null
    closed_at?: number | null
    version: number
    created_at: number
    updated_at: number
    owner_user_id?: string
    owner_user_name?: string | null
    /** 含税成交金额。首次生效前依次使用有明细的有效草稿、最新提交。没有可用来源时为零。 */
    gross_amount?: string
    /** 不含税成交金额，与含税金额取自同一来源。 */
    net_amount?: string
    /** 税额，与含税金额取自同一来源。 */
    tax_amount?: string
    stage: BackendStageSummary
    purchase_coverage?: BackendPurchaseCoverage | null
}

export type BackendWorkingCopyLine = {
    id: string
    sales_order_line_id: string
    line_no: number
    line_type: string
    gross_amount: string
    net_amount: string
    tax_amount: string
    sales_tax_rate: string
    item_name_snapshot: string
    spec_snapshot?: string | null
    unit_snapshot?: string | null
    unit_name?: string | null
    sku_id?: string | null
    sku_revision_id?: string | null
    procurement_supply_price_gross?: string | null
    procurement_price_basis?: "BULK" | "DROPSHIP" | null
    quantity?: string | null
    base_unit_code?: string | null
    unit_price_gross?: string | null
    delivery_allocations?: SalesDeliveryAllocation[]
    pricing_mode?: "AUTO" | "MANUAL" | null
    reference_prices?: {
        sales_visible_price_gross?: string | null
        bulk_price_gross?: string | null
        bulk_min_quantity?: string | null
        market_price?: string | null
    } | null
    face_value?: string | null
    card_count?: number | null
    transaction_amount?: string | null
    card_form?: string | null
    fulfillment_due_at?: number | null
}

export type BackendWorkingCopy = {
    id: string
    /** 乐观锁版本；`PUT .../working-copy` 的 `version` 按此比对，不是 `draft_version`。 */
    version: number
    working_purpose: string
    status: string
    draft_version: number
    content_hash: string
    editor_user_id: string
    business_type: string
    customer_name?: string
    contract_no?: string | null
    contract_revision_id?: string | null
    settlement_party_name?: string | null
    settlement_party_id?: string
    payment_term_code?: string
    payment_term_name?: string
    invoice_type?: string
    tax_point?: string
    project_name?: string | null
    business_remark?: string | null
    voucher_category_sku_id?: string | null
    voucher_expiry_at?: number | null
    receivable_due_date?: string | null
    gross_amount: string
    net_amount: string
    tax_amount: string
    lines: BackendWorkingCopyLine[]
}

export type BackendSubmission = {
    id: string
    submission_no: number
    status: string
    business_type: string
    customer_name?: string
    contract_no?: string | null
    contract_revision_id?: string | null
    settlement_party_name?: string | null
    settlement_party_id?: string
    payment_term_code?: string
    payment_term_name?: string
    invoice_type?: string
    tax_point?: string
    project_name?: string | null
    business_remark?: string | null
    voucher_category_sku_id?: string | null
    voucher_expiry_at?: number | null
    receivable_due_date?: string | null
    gross_amount: string
    net_amount: string
    tax_amount: string
    submitted_by: string
    submitted_at: number
    created_at: number
    lines?: BackendWorkingCopyLine[]
}

export type BackendRevisionLine = {
    line_no: number
    item_name: string
    spec?: string | null
    unit?: string | null
    gross_amount: string
}

export type BackendRevision = {
    id: string
    revision_no: number
    revision_source: string
    content_hash: string
    gross_amount: string
    net_amount: string
    tax_amount: string
    effective_at: number
    created_at: number
    customer_name?: string
    contract_no?: string | null
    contract_revision_id?: string | null
    settlement_party_name?: string | null
    payment_term_code?: string
    payment_term_name?: string
    invoice_type?: string
    tax_point?: string
    project_name?: string | null
    business_remark?: string | null
    voucher_category_sku_id?: string | null
    voucher_expiry_at?: number | null
    previous_revision_id?: string | null
    previous_revision_no?: number | null
    line_summary?: string
    lines?: BackendRevisionLine[]
    commercial_lines?: BackendWorkingCopyLine[]
}

/** 详情商业内容按同一冻结版本读取，历史摘要行不作为成交明细。 */
export type BackendRevisionCommercial = Omit<BackendRevision, "lines"> & {
    lines: BackendWorkingCopyLine[]
    /** 卡券原销售冻结提交的附属日期；正式修订当前未持久化该字段。 */
    receivable_due_date?: string | null
}

/** 销售详情授权内的办理摘要，不授予关联单据访问或任务操作权限。 */
export type BackendSalesOrderCurrentWork = {
    id: string
    kind: string
    count: number
    current_node?: string | null
    section: "approval" | "fulfillment" | "acceptance" | "invoice"
    label: string
    role_label: string
    owner_user_id?: string | null
    owner_name?: string | null
    owner_org_name?: string | null
    instruction: string
}

export type BackendSalesOrderDetail = {
    current_work?: BackendSalesOrderCurrentWork[]
    inquiry_source?: import("./inquiry-basis").InquirySalesSourceSnapshot | null
    selection_source?: import("./selection-basis").SalesSelectionSource | null
    id: string
    order_no: string
    business_type: string
    origin_system: string
    customer_id: string
    contract_id?: string | null
    settlement_party_id: string
    evidence_files?: Array<{
        file_asset_id: string
        file_name: string
        content_type: string
        byte_size: number
    }>
    evidence_file_asset_ids?: string[]
    commercial_status: string
    review_status: string
    fulfillment_progress: string
    collection_progress: string
    invoice_progress: string
    close_status: string
    current_revision_id?: string | null
    effective_at?: number | null
    version: number
    created_at: number
    owner_user_id: string
    owner_user_name?: string | null
    purchase_order_count: number
    purchase_coverage: BackendPurchaseCoverage
    purchase_creation_access: {
        allowed: boolean
        task_count: number
        blocker?: string | null
    }
    /** 运费另计尚未追加物流费用或标记供应商不收运费的采购商品；仅对可追加采购的账号返回。 */
    freight_follow_ups?: Array<{
        purchase_order_id: string
        purchase_no: string
        supplier_id: string
        supplier_name?: string | null
        sales_order_line_id: string
        product_name?: string | null
    }>
    settled_total: string
    invoiced_total: string
    lines: Array<{ id: string; line_no: number; line_status: string }>
    line_return_quantities?: Array<{
        line_id: string
        returned_quantity: string
        net_effective_quantity: string
    }>
    working_copy?: BackendWorkingCopy | null
    submissions: BackendSubmission[]
    revisions: BackendRevision[]
    stage: BackendStageSummary
    close_eligibility: BackendCloseEligibility
    can_start_sales_change_order: boolean
    change_order_blocker?: string | null
    /** 统一只读审批结构；实物为 SalesOrder，卡券为 VoucherSalesOrder。 */
    approval?: DocumentApprovalViewDto | null
}

export type BackendContractDetail = {
    id: string
    contract_no: string
    customer_id: string
    settlement_party_id: string
    status: string
    current_revision_id?: string | null
    created_at: number
    version: number
    revisions: Array<{
        id: string
        revision_no: number
        contract_pdf_file_id?: string | null
        customer_name: string
        settlement_party_name: string
        payment_term_code: string
        payment_term_name: string
        invoice_type: string
        tax_point: string
        valid_from: string
        valid_to?: string | null
        signed_at: string
        created_at: number
    }>
}

export type BackendCustomerDetail = {
    id: string
    party_id: string
    customer_no: string
    legal_name?: string | null
}

export type BackendPartyContact = {
    id: string
    contact_name: string
    is_default: boolean
    status: string
}

export type BackendSalesChangeOrder = {
    id: string
    sales_order_id: string
    base_revision_id: string
    change_type: string
    status: string
    current_submission_id?: string | null
    version: number
    created_at: number
    reason?: string
    approval?: DocumentApprovalViewDto | null
    procurement?: BackendSalesChangeProcurement | null
}

/** 销售变更触发的采购依据更新进度。 */
export type BackendSalesChangeProcurement = {
    total: number
    open: number
    completed: boolean
    predicted?: boolean
    items: Array<{
        purchase_order_id: string
        purchase_no?: string | null
        supplier_name?: string | null
        owner_name?: string | null
        open: boolean
        awaiting_submission?: boolean
        resolution?: string | null
        resolution_label?: string | null
        maintain_note?: string | null
        reasons: SourceImpactReasonWire[]
    }>
}

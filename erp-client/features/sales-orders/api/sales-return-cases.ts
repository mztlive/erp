import type { StatusTone } from "@/components/ui/status-badge"
import {
    mapDocumentApprovalViewDto,
    type DocumentApprovalView,
    type DocumentApprovalViewDto,
} from "@/features/approval-workflow/types"
import { apiGet, apiPost, apiPut } from "@/lib/api"
import type { Page } from "@/lib/api/paging"
import { clampZeroFixed, subtractFixed } from "@/lib/fixed-decimal"

/** 销售退货/异常处理类型；与后端 `CaseType` snake_case 对齐。 */
export type SalesReturnCaseType =
    | "return"
    | "reject"
    | "shortage"
    | "service_failed"

/** 异常处置方式；与后端 `ResolutionMode` snake_case 对齐。 */
export type SalesReturnResolutionMode = "reship" | "return_refund"

/** 退货路线；与后端 `ReturnRoute` snake_case 对齐。 */
export type SalesReturnRoute =
    | "company_warehouse"
    | "direct_to_supplier"
    | "no_physical_return"

/** 仓储质检结论；与后端 `QualityResult` snake_case 对齐。 */
export type SalesReturnQualityResult = "qualified" | "unqualified"

/** 处理单状态；与后端 `SalesReturnCaseStatus` snake_case 对齐。 */
export type SalesReturnCaseStatus =
    | "draft"
    | "in_approval"
    | "rejected"
    | "pending_warehouse_acceptance"
    | "pending_procurement"
    | "pending_finance"
    | "processing"
    | "completed"
    | "voided"

export type BackendSalesReturnLine = {
    id: string
    sales_order_line_id: string
    source_fulfillment_fact_type?: string | null
    source_fulfillment_line_id?: string | null
    source_delivery_id?: string | null
    requested_quantity: string
    received_quantity?: string | null
    quality_result?: SalesReturnQualityResult | null
    restockable_quantity?: string | null
    unqualified_quantity?: string | null
    remaining_receive_quantity?: string | null
    warehouse_id?: string | null
    reshipped_quantity?: string
    remaining_reship_quantity?: string
    product_name?: string | null
    specification?: string | null
    unit?: string | null
    unit_price_gross?: string | null
    return_gross_amount?: string | null
    reference_unit_price_gross?: string | null
    line_credit_amount?: string | null
}

export type BackendSalesReturnSiblingCaseSummary = {
    id: string
    return_no: string
    status: string
    source_purchase_order_id?: string | null
}

export type SalesReturnSiblingCaseSummary = Readonly<{
    id: string
    returnNo: string
    status: SalesReturnCaseStatus
    statusLabel: string
    statusTone: StatusTone
    sourcePurchaseOrderId?: string
}>

export type BackendSalesReturnCase = {
    id: string
    return_no: string
    sales_order_id: string
    sales_order_no?: string | null
    customer_id?: string | null
    customer_name?: string | null
    can_view_sales_order?: boolean
    source_purchase_order_id?: string | null
    source_purchase_order_no?: string | null
    source_supplier_name?: string | null
    source_procurement_owner_user_id?: string | null
    source_procurement_owner_name?: string | null
    application_batch_id?: string | null
    sibling_cases?: BackendSalesReturnSiblingCaseSummary[]
    supplier_recovery_waived_at?: number | null
    supplier_recovery_waived_by?: string | null
    supplier_recovery_waived_note?: string | null
    procurement_return_reason?: string | null
    can_waive_supplier_recovery?: boolean
    acceptance_id?: string | null
    case_type: SalesReturnCaseType
    resolution_mode?: SalesReturnResolutionMode
    reason: string
    discovered_at: number
    return_route: SalesReturnRoute
    evidence_attachment_ids?: string[]
    void_reason?: string | null
    inspection_note?: string | null
    completion_note?: string | null
    status: string
    version: number
    created_at: number
    expected_return_gross?: string | null
    approval_subject_version?: number
    credit_amount?: string | null
    amount_adjustment_reason?: string | null
    credit_posted_amount?: string | null
    credit_posted_at?: number | null
    credit_posted_adjustment_reason?: string | null
    keep_in_warehouse_confirmed_at?: number | null
    keep_in_warehouse_note?: string | null
    can_confirm_credit?: boolean
    can_keep_in_warehouse?: boolean
    default_credit_amount?: string | null
    approval?: DocumentApprovalViewDto | null
    lines: BackendSalesReturnLine[]
}

export type SalesReturnLineRow = Readonly<{
    id: string
    salesOrderLineId: string
    sourceFulfillmentFactType?: string
    sourceFulfillmentLineId?: string
    sourceDeliveryId?: string
    requestedQuantity: string
    receivedQuantity?: string
    qualityResult?: SalesReturnQualityResult
    restockableQuantity?: string
    unqualifiedQuantity?: string
    remainingReceiveQuantity: string
    warehouseId?: string
    reshippedQuantity: string
    remainingReshipQuantity: string
    productName?: string
    specification?: string
    unit?: string
    unitPriceGross?: string
    returnGrossAmount?: string
    referenceUnitPriceGross?: string
    lineCreditAmount?: string
}>

export type SalesReturnCaseRow = Readonly<{
    id: string
    returnNo: string
    salesOrderId: string
    salesOrderNo?: string
    customerId?: string
    customerName?: string
    canViewSalesOrder: boolean
    sourcePurchaseOrderId?: string
    sourcePurchaseOrderNo?: string
    sourceSupplierName?: string
    sourceProcurementOwnerUserId?: string
    sourceProcurementOwnerName?: string
    applicationBatchId?: string
    siblingCases: readonly SalesReturnSiblingCaseSummary[]
    supplierRecoveryWaivedAt?: number
    supplierRecoveryWaivedBy?: string
    supplierRecoveryWaivedNote?: string
    procurementReturnReason?: string
    canWaiveSupplierRecovery?: boolean
    acceptanceId?: string
    caseType: SalesReturnCaseType
    caseTypeLabel: string
    resolutionMode: SalesReturnResolutionMode
    resolutionModeLabel: string
    reason: string
    discoveredAt: number
    returnRoute: SalesReturnRoute
    returnRouteLabel: string
    evidenceAttachmentIds: readonly string[]
    voidReason?: string
    inspectionNote?: string
    completionNote?: string
    status: SalesReturnCaseStatus
    statusLabel: string
    statusTone: StatusTone
    version: number
    createdAt: number
    expectedReturnGross?: string
    approvalSubjectVersion: number
    creditAmount?: string
    amountAdjustmentReason?: string
    creditPostedAmount?: string
    creditPostedAt?: number
    creditPostedAdjustmentReason?: string
    keepInWarehouseConfirmedAt?: number
    keepInWarehouseNote?: string
    canConfirmCredit?: boolean
    canKeepInWarehouse?: boolean
    defaultCreditAmount?: string
    approval?: DocumentApprovalView
    allowedActions: readonly string[]
    lines: readonly SalesReturnLineRow[]
}>

export const SALES_RETURN_CASE_TYPE_LABEL: Record<SalesReturnCaseType, string> =
    {
        shortage: "短少",
        reject: "拒收",
        return: "退货",
        service_failed: "服务不通过",
    }

export const SALES_RETURN_RESOLUTION_MODE_LABEL: Record<
    SalesReturnResolutionMode,
    string
> = {
    reship: "补发 / 重做",
    return_refund: "退货 / 减量",
}

export const SALES_RETURN_ROUTE_LABEL: Record<SalesReturnRoute, string> = {
    no_physical_return: "无实物退回",
    company_warehouse: "退回公司仓",
    direct_to_supplier: "客户直退供应商",
}

export const SALES_RETURN_STATUS_LABEL: Record<SalesReturnCaseStatus, string> =
    {
        draft: "草稿",
        in_approval: "审批中",
        rejected: "已驳回",
        pending_warehouse_acceptance: "待仓储验收",
        pending_procurement: "待采购处理",
        pending_finance: "待财务处理",
        processing: "处理中",
        completed: "已完成",
        voided: "已作废",
    }

export function salesReturnStatusTone(status: string): StatusTone {
    switch (status) {
        case "completed":
            return "success"
        case "voided":
            return "void"
        case "rejected":
            return "destructive"
        case "pending_warehouse_acceptance":
        case "pending_procurement":
        case "pending_finance":
            return "warning"
        case "in_approval":
        case "processing":
            return "info"
        default:
            return "neutral"
    }
}

function normalizeOptionalText(value?: string | null): string | undefined {
    const trimmed = value?.trim()
    return trimmed ? trimmed : undefined
}

function normalizeSpecText(value?: string | null): string | undefined {
    const trimmed = value?.trim()
    if (!trimmed || trimmed === "无规格") return undefined
    return trimmed
}

function computeRemainingReceiveQuantity(line: BackendSalesReturnLine): string {
    if (line.remaining_receive_quantity != null) {
        return line.remaining_receive_quantity
    }
    if (line.received_quantity == null) {
        return line.requested_quantity
    }
    try {
        return clampZeroFixed(
            subtractFixed(line.requested_quantity, line.received_quantity, {
                maxScale: 6,
                outputScale: 6,
            }),
            { maxScale: 6, outputScale: 6 },
        )
    } catch {
        return "0"
    }
}

export function projectSalesReturnCase(
    dto: BackendSalesReturnCase,
): SalesReturnCaseRow {
    const status = (dto.status || "draft") as SalesReturnCaseStatus
    const resolutionMode: SalesReturnResolutionMode =
        dto.resolution_mode === "reship" ? "reship" : "return_refund"
    return {
        id: dto.id,
        returnNo: dto.return_no,
        salesOrderId: dto.sales_order_id,
        salesOrderNo: normalizeOptionalText(dto.sales_order_no),
        customerId: normalizeOptionalText(dto.customer_id),
        customerName: normalizeOptionalText(dto.customer_name),
        canViewSalesOrder: Boolean(dto.can_view_sales_order),
        sourcePurchaseOrderId: normalizeOptionalText(
            dto.source_purchase_order_id,
        ),
        sourcePurchaseOrderNo: normalizeOptionalText(
            dto.source_purchase_order_no,
        ),
        sourceSupplierName: normalizeOptionalText(dto.source_supplier_name),
        sourceProcurementOwnerUserId: normalizeOptionalText(
            dto.source_procurement_owner_user_id,
        ),
        sourceProcurementOwnerName: normalizeOptionalText(
            dto.source_procurement_owner_name,
        ),
        applicationBatchId: normalizeOptionalText(dto.application_batch_id),
        siblingCases: (dto.sibling_cases ?? []).map((sibling) => {
            const siblingStatus = (sibling.status ||
                "draft") as SalesReturnCaseStatus
            return {
                id: sibling.id,
                returnNo: sibling.return_no,
                status: siblingStatus,
                statusLabel:
                    SALES_RETURN_STATUS_LABEL[siblingStatus] ?? sibling.status,
                statusTone: salesReturnStatusTone(siblingStatus),
                sourcePurchaseOrderId: normalizeOptionalText(
                    sibling.source_purchase_order_id,
                ),
            }
        }),
        supplierRecoveryWaivedAt: dto.supplier_recovery_waived_at ?? undefined,
        supplierRecoveryWaivedBy: normalizeOptionalText(
            dto.supplier_recovery_waived_by,
        ),
        supplierRecoveryWaivedNote: normalizeOptionalText(
            dto.supplier_recovery_waived_note,
        ),
        procurementReturnReason: normalizeOptionalText(
            dto.procurement_return_reason,
        ),
        canWaiveSupplierRecovery: dto.can_waive_supplier_recovery,
        acceptanceId: dto.acceptance_id ?? undefined,
        caseType: dto.case_type,
        caseTypeLabel:
            SALES_RETURN_CASE_TYPE_LABEL[dto.case_type] ?? dto.case_type,
        resolutionMode,
        resolutionModeLabel: SALES_RETURN_RESOLUTION_MODE_LABEL[resolutionMode],
        reason: dto.reason,
        discoveredAt: dto.discovered_at,
        returnRoute: dto.return_route,
        returnRouteLabel:
            SALES_RETURN_ROUTE_LABEL[dto.return_route] ?? dto.return_route,
        evidenceAttachmentIds: dto.evidence_attachment_ids ?? [],
        voidReason: normalizeOptionalText(dto.void_reason),
        inspectionNote: normalizeOptionalText(dto.inspection_note),
        completionNote: normalizeOptionalText(dto.completion_note),
        status,
        statusLabel: SALES_RETURN_STATUS_LABEL[status] ?? dto.status,
        statusTone: salesReturnStatusTone(status),
        version: dto.version,
        createdAt: dto.created_at,
        expectedReturnGross: dto.expected_return_gross ?? undefined,
        approvalSubjectVersion: dto.approval_subject_version ?? 0,
        creditAmount: dto.credit_amount ?? undefined,
        amountAdjustmentReason: normalizeOptionalText(
            dto.amount_adjustment_reason,
        ),
        creditPostedAmount: dto.credit_posted_amount ?? undefined,
        creditPostedAt: dto.credit_posted_at ?? undefined,
        creditPostedAdjustmentReason: normalizeOptionalText(
            dto.credit_posted_adjustment_reason,
        ),
        keepInWarehouseConfirmedAt:
            dto.keep_in_warehouse_confirmed_at ?? undefined,
        keepInWarehouseNote: normalizeOptionalText(dto.keep_in_warehouse_note),
        canConfirmCredit: dto.can_confirm_credit,
        canKeepInWarehouse: dto.can_keep_in_warehouse,
        defaultCreditAmount: dto.default_credit_amount ?? undefined,
        approval: dto.approval
            ? mapDocumentApprovalViewDto(dto.approval)
            : undefined,
        allowedActions: dto.approval?.allowed_actions ?? ["VIEW_DETAIL"],
        lines: (dto.lines ?? []).map((line) => ({
            id: line.id,
            salesOrderLineId: line.sales_order_line_id,
            sourceFulfillmentFactType:
                line.source_fulfillment_fact_type ?? undefined,
            sourceFulfillmentLineId:
                line.source_fulfillment_line_id ?? undefined,
            sourceDeliveryId: line.source_delivery_id ?? undefined,
            requestedQuantity: line.requested_quantity,
            receivedQuantity: line.received_quantity ?? undefined,
            qualityResult: line.quality_result ?? undefined,
            restockableQuantity: line.restockable_quantity ?? undefined,
            unqualifiedQuantity: line.unqualified_quantity ?? undefined,
            remainingReceiveQuantity: computeRemainingReceiveQuantity(line),
            warehouseId: line.warehouse_id ?? undefined,
            reshippedQuantity: line.reshipped_quantity ?? "0",
            remainingReshipQuantity:
                line.remaining_reship_quantity ?? line.requested_quantity,
            productName: normalizeOptionalText(line.product_name),
            specification: normalizeSpecText(line.specification),
            unit: normalizeOptionalText(line.unit),
            unitPriceGross: line.unit_price_gross ?? undefined,
            returnGrossAmount: line.return_gross_amount ?? undefined,
            referenceUnitPriceGross:
                line.reference_unit_price_gross ?? undefined,
            lineCreditAmount: line.line_credit_amount ?? undefined,
        })),
    }
}

export type SalesReturnCaseListParams = {
    salesOrderId?: string
    customerId?: string
    status?: SalesReturnCaseStatus | ""
    returnNo?: string
    caseType?: SalesReturnCaseType | ""
    resolutionMode?: SalesReturnResolutionMode | ""
    returnRoute?: SalesReturnRoute | ""
    page?: number
    pageSize?: number
}

export type SalesReturnCaseListResult = {
    items: SalesReturnCaseRow[]
    total: number
    page: number
    pageSize: number
}

export async function fetchSalesReturnCase(
    id: string,
): Promise<SalesReturnCaseRow> {
    const row = await apiGet<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(id)}`,
    )
    return projectSalesReturnCase(row)
}

export async function fetchSalesReturnCases(
    params: SalesReturnCaseListParams = {},
): Promise<SalesReturnCaseListResult> {
    const page = await apiGet<Page<BackendSalesReturnCase>>(
        "/admin/sales-return-cases",
        {
            sales_order_id: params.salesOrderId || undefined,
            customer_id: params.customerId || undefined,
            status: params.status || undefined,
            return_no: params.returnNo?.trim() || undefined,
            case_type: params.caseType || undefined,
            resolution_mode: params.resolutionMode || undefined,
            return_route: params.returnRoute || undefined,
            page: params.page ?? 1,
            page_size: params.pageSize ?? 50,
            sort_by: "created_at",
            sort_dir: "desc",
        },
    )
    return {
        items: (page.items ?? []).map(projectSalesReturnCase),
        total: page.total ?? 0,
        page: page.page ?? params.page ?? 1,
        pageSize: page.page_size ?? params.pageSize ?? 50,
    }
}

export type SalesReturnCaseLineInput = {
    salesOrderLineId: string
    sourceFulfillmentFactType?: string
    sourceFulfillmentLineId?: string
    sourceDeliveryId?: string
    requestedQuantity: string
    lineCreditAmount?: string
}

function mapCreateSalesReturnLine(line: SalesReturnCaseLineInput) {
    return {
        sales_order_line_id: line.salesOrderLineId,
        source_fulfillment_fact_type: line.sourceFulfillmentFactType ?? null,
        source_fulfillment_line_id: line.sourceFulfillmentLineId ?? null,
        source_delivery_id: line.sourceDeliveryId ?? null,
        requested_quantity: line.requestedQuantity,
        line_credit_amount: line.lineCreditAmount?.trim() || undefined,
    }
}

export type CreateSalesReturnCaseInput = {
    salesOrderId: string
    acceptanceId?: string
    caseType: SalesReturnCaseType
    resolutionMode: SalesReturnResolutionMode
    returnRoute: SalesReturnRoute
    reason: string
    discoveredAtSecs: number
    evidenceAttachmentIds?: string[]
    submitForApproval?: boolean
    creditAmount?: string
    amountAdjustmentReason?: string
    idempotencyKey?: string
    lines: SalesReturnCaseLineInput[]
}

export async function createSalesReturnCase(
    input: CreateSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const created = await apiPost<BackendSalesReturnCase>(
        "/admin/sales-return-cases",
        {
            sales_order_id: input.salesOrderId,
            acceptance_id: input.acceptanceId || null,
            case_type: input.caseType,
            resolution_mode: input.resolutionMode,
            return_route: input.returnRoute,
            reason: input.reason.trim(),
            discovered_at: input.discoveredAtSecs,
            evidence_attachment_ids: input.evidenceAttachmentIds ?? [],
            submit_for_approval: input.submitForApproval ?? false,
            credit_amount: input.creditAmount?.trim() || undefined,
            amount_adjustment_reason:
                input.amountAdjustmentReason?.trim() || undefined,
            idempotency_key: input.idempotencyKey || undefined,
            lines: input.lines.map(mapCreateSalesReturnLine),
        },
    )
    return projectSalesReturnCase(created)
}

export type BatchCreateSalesReturnGroupInput = {
    sourcePurchaseOrderId?: string | null
    returnNo?: string
    creditAmount?: string
    amountAdjustmentReason?: string
    lines: SalesReturnCaseLineInput[]
}

export type BatchCreateSalesReturnCasesInput = {
    salesOrderId: string
    acceptanceId?: string
    caseType: SalesReturnCaseType
    resolutionMode: SalesReturnResolutionMode
    returnRoute: SalesReturnRoute
    reason: string
    discoveredAtSecs: number
    evidenceAttachmentIds?: string[]
    submitForApproval?: boolean
    idempotencyKey: string
    groups: BatchCreateSalesReturnGroupInput[]
}

export type BatchCreateSalesReturnCasesResult = {
    applicationBatchId?: string
    cases: SalesReturnCaseRow[]
}

type BackendBatchCreateSalesReturnCasesView = {
    application_batch_id?: string | null
    cases: BackendSalesReturnCase[]
}

export async function createSalesReturnCasesBatch(
    input: BatchCreateSalesReturnCasesInput,
): Promise<BatchCreateSalesReturnCasesResult> {
    const created = await apiPost<BackendBatchCreateSalesReturnCasesView>(
        "/admin/sales-return-cases/batch",
        {
            sales_order_id: input.salesOrderId,
            acceptance_id: input.acceptanceId || null,
            case_type: input.caseType,
            resolution_mode: input.resolutionMode,
            reason: input.reason.trim(),
            discovered_at: input.discoveredAtSecs,
            return_route: input.returnRoute,
            evidence_attachment_ids: input.evidenceAttachmentIds ?? [],
            submit_for_approval: input.submitForApproval ?? false,
            idempotency_key: input.idempotencyKey,
            groups: input.groups.map((group) => ({
                source_purchase_order_id:
                    group.sourcePurchaseOrderId?.trim() || null,
                return_no:
                    input.groups.length === 1
                        ? group.returnNo?.trim() || null
                        : null,
                lines: group.lines.map(mapCreateSalesReturnLine),
                credit_amount: group.creditAmount?.trim() || null,
                amount_adjustment_reason:
                    group.amountAdjustmentReason?.trim() || null,
            })),
        },
    )
    return {
        applicationBatchId: normalizeOptionalText(created.application_batch_id),
        cases: (created.cases ?? []).map(projectSalesReturnCase),
    }
}

export type UpdateSalesReturnCaseDraftInput = {
    caseId: string
    expectedVersion: number
    caseType?: SalesReturnCaseType
    resolutionMode?: SalesReturnResolutionMode
    returnRoute?: SalesReturnRoute
    reason?: string
    discoveredAtSecs?: number
    evidenceAttachmentIds?: string[]
    creditAmount?: string
    amountAdjustmentReason?: string
    idempotencyKey?: string
    lines?: Array<{
        salesOrderLineId: string
        sourceFulfillmentFactType?: string
        sourceFulfillmentLineId?: string
        sourceDeliveryId?: string
        requestedQuantity: string
        lineCreditAmount?: string
    }>
}

export async function updateSalesReturnCaseDraft(
    input: UpdateSalesReturnCaseDraftInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPut<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}`,
        {
            expected_version: input.expectedVersion,
            case_type: input.caseType,
            resolution_mode: input.resolutionMode,
            return_route: input.returnRoute,
            reason:
                input.reason !== undefined ? input.reason.trim() : undefined,
            discovered_at: input.discoveredAtSecs,
            evidence_attachment_ids: input.evidenceAttachmentIds,
            credit_amount: input.creditAmount?.trim() || undefined,
            amount_adjustment_reason:
                input.amountAdjustmentReason !== undefined
                    ? input.amountAdjustmentReason.trim()
                    : undefined,
            idempotency_key: input.idempotencyKey || undefined,
            lines: input.lines?.map((line) => ({
                sales_order_line_id: line.salesOrderLineId,
                source_fulfillment_fact_type:
                    line.sourceFulfillmentFactType ?? null,
                source_fulfillment_line_id:
                    line.sourceFulfillmentLineId ?? null,
                source_delivery_id: line.sourceDeliveryId ?? null,
                requested_quantity: line.requestedQuantity,
                line_credit_amount: line.lineCreditAmount?.trim() || undefined,
            })),
        },
    )
    return projectSalesReturnCase(updated)
}

export type SubmitSalesReturnCaseInput = {
    caseId: string
    expectedVersion: number
    idempotencyKey: string
    resubmissionReason?: string
}

export async function submitSalesReturnCase(
    input: SubmitSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const submitted = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/submit`,
        {
            expected_version: input.expectedVersion,
            idempotency_key: input.idempotencyKey,
            resubmission_reason: input.resubmissionReason?.trim() || undefined,
        },
    )
    return projectSalesReturnCase(submitted)
}

export type CancelSalesReturnCaseApprovalInput = {
    caseId: string
    expectedVersion: number
    reason: string
    idempotencyKey: string
}

export async function cancelSalesReturnCaseApproval(
    input: CancelSalesReturnCaseApprovalInput,
): Promise<SalesReturnCaseRow> {
    const cancelled = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/cancel-approval`,
        {
            expected_version: input.expectedVersion,
            reason: input.reason.trim(),
            idempotency_key: input.idempotencyKey,
        },
    )
    return projectSalesReturnCase(cancelled)
}

export type ReshipSalesReturnCaseInput = {
    caseId: string
    expectedVersion: number
    warehouseId?: string
    carrier?: string
    trackingNo?: string
    note?: string
    evidenceAttachmentId?: string
    lines: Array<{
        salesReturnLineId: string
        quantity: string
    }>
    idempotencyKey: string
}

export async function reshipSalesReturnCase(
    input: ReshipSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/reship`,
        {
            expected_version: input.expectedVersion,
            warehouse_id: input.warehouseId || null,
            carrier: input.carrier?.trim() || null,
            tracking_no: input.trackingNo?.trim() || null,
            note: input.note?.trim() || null,
            evidence_attachment_id: input.evidenceAttachmentId || null,
            lines: input.lines.map((line) => ({
                sales_return_line_id: line.salesReturnLineId,
                quantity: line.quantity,
            })),
            idempotency_key: input.idempotencyKey,
        },
    )
    return projectSalesReturnCase(updated)
}

export type WarehouseInspectSalesReturnInput = {
    caseId: string
    expectedVersion: number
    warehouseId: string
    note?: string
    expectMoreParcels?: boolean
    idempotencyKey?: string
    lines: Array<{
        salesReturnLineId: string
        receivedQuantity: string
        qualityResult: SalesReturnQualityResult
        restockableQuantity: string
    }>
}

export async function warehouseInspectSalesReturnCase(
    input: WarehouseInspectSalesReturnInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/warehouse-inspect`,
        {
            expected_version: input.expectedVersion,
            warehouse_id: input.warehouseId,
            note: input.note?.trim() || null,
            expect_more_parcels: Boolean(input.expectMoreParcels),
            idempotency_key: input.idempotencyKey || undefined,
            lines: input.lines.map((line) => ({
                sales_return_line_id: line.salesReturnLineId,
                received_quantity: line.receivedQuantity,
                quality_result: line.qualityResult,
                restockable_quantity: line.restockableQuantity,
            })),
        },
    )
    return projectSalesReturnCase(updated)
}

export type CompleteSalesReturnCaseInput = {
    caseId: string
    expectedVersion: number
    note?: string
    idempotencyKey?: string
}

export type ConfirmSalesReturnCreditInput = {
    caseId: string
    idempotencyKey: string
    creditAmount?: string
    adjustmentReason?: string
}

export async function confirmSalesReturnCredit(
    input: ConfirmSalesReturnCreditInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/confirm-credit`,
        {
            idempotency_key: input.idempotencyKey,
            credit_amount: input.creditAmount?.trim() || undefined,
            adjustment_reason: input.adjustmentReason?.trim() || undefined,
        },
    )
    return projectSalesReturnCase(updated)
}

export async function keepSalesReturnInWarehouse(input: {
    caseId: string
    note?: string
}): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/keep-in-warehouse`,
        { note: input.note?.trim() || undefined },
    )
    return projectSalesReturnCase(updated)
}

export async function completeSalesReturnCase(
    input: CompleteSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/complete`,
        {
            expected_version: input.expectedVersion,
            note: input.note?.trim() || null,
            idempotency_key: input.idempotencyKey || undefined,
        },
    )
    return projectSalesReturnCase(updated)
}

export type VoidSalesReturnCaseInput = {
    caseId: string
    expectedVersion: number
    reason: string
    idempotencyKey?: string
}

export async function voidSalesReturnCase(
    input: VoidSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/void`,
        {
            expected_version: input.expectedVersion,
            reason: input.reason.trim(),
            idempotency_key: input.idempotencyKey || undefined,
        },
    )
    return projectSalesReturnCase(updated)
}

export type WaiveSupplierRecoveryInput = {
    caseId: string
    expectedVersion: number
    note?: string
    idempotencyKey: string
}

export async function waiveSupplierRecovery(
    input: WaiveSupplierRecoveryInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/waive-supplier-recovery`,
        {
            expected_version: input.expectedVersion,
            note: input.note?.trim() || undefined,
            idempotency_key: input.idempotencyKey,
        },
    )
    return projectSalesReturnCase(updated)
}

export type ProcurementReturnSalesReturnCaseInput = {
    caseId: string
    expectedVersion: number
    reason: string
    idempotencyKey: string
}

export async function procurementReturnSalesReturnCase(
    input: ProcurementReturnSalesReturnCaseInput,
): Promise<SalesReturnCaseRow> {
    const updated = await apiPost<BackendSalesReturnCase>(
        `/admin/sales-return-cases/${encodeURIComponent(input.caseId)}/procurement-return`,
        {
            expected_version: input.expectedVersion,
            reason: input.reason.trim(),
            idempotency_key: input.idempotencyKey,
        },
    )
    return projectSalesReturnCase(updated)
}

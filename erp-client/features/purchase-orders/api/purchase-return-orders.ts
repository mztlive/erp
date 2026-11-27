import { mapDocumentApprovalViewDto } from "@/features/approval-workflow/types"
import { apiGet, apiPost, apiPut } from "@/lib/api"
import type {
    BackendPurchaseReturnOrder,
    BackendPurchaseReturnOrderPage,
} from "@/features/purchase-orders/api/purchase-return-order-wire-types"
import {
    purchaseReturnModeLabel,
    purchaseReturnOrderStatusLabel,
    purchaseReturnOrderStatusTone,
} from "@/features/purchase-orders/lib/purchase-return-order-helpers"
import { secsToIso } from "@/features/purchase-orders/api/purchase-order-status"
import type { PurchaseReturnOrderRow } from "@/features/purchase-orders/types"

const PURCHASE_RETURN_ORDER_MAX_PAGE_SIZE = 100

function normalizeOptionalText(value?: string | null): string | undefined {
    const trimmed = value?.trim()
    return trimmed ? trimmed : undefined
}

/**
 * 把采购退货详情投影为列表/详情行，PENDING_EXECUTION 只映射为待执行。
 *
 * @param row 采购退货 HTTP 载荷。
 */
export function projectPurchaseReturnOrder(
    row: BackendPurchaseReturnOrder,
): PurchaseReturnOrderRow {
    return {
        purchaseReturnOrderId: row.id,
        purchaseReturnNo: row.purchase_return_no,
        purchaseOrderId: row.purchase_order_id,
        purchaseOrderNo: row.purchase_order_no ?? undefined,
        supplierName: row.supplier_name ?? undefined,
        salesReturnCaseId: row.sales_return_case_id ?? undefined,
        salesReturnNo: row.sales_return_no ?? undefined,
        returnMode: row.return_mode,
        returnModeLabel: purchaseReturnModeLabel(row.return_mode),
        status: row.status,
        statusLabel: purchaseReturnOrderStatusLabel(row.status),
        statusTone: purchaseReturnOrderStatusTone(row.status),
        version: row.version,
        createdAt: secsToIso(row.created_at),
        voidReason: normalizeOptionalText(row.void_reason),
        outboundNote: normalizeOptionalText(row.outbound_note),
        completionNote: normalizeOptionalText(row.completion_note),
        approvalSubjectVersion: row.approval_subject_version ?? 0,
        debitAmount: row.debit_amount ?? undefined,
        amountAdjustmentReason: normalizeOptionalText(
            row.amount_adjustment_reason,
        ),
        supplierConfirmation: normalizeOptionalText(row.supplier_confirmation),
        debitPostedAmount: row.debit_posted_amount ?? undefined,
        debitPostedAt: row.debit_posted_at ?? undefined,
        approval: row.approval
            ? mapDocumentApprovalViewDto(row.approval)
            : undefined,
        allowedActions: row.approval?.allowed_actions ?? ["VIEW_DETAIL"],
        lines: (row.lines ?? []).map((line) => ({
            id: line.id,
            purchaseOrderRevisionLineId: line.purchase_order_revision_line_id,
            returnQuantity: line.return_quantity,
            warehouseId: line.warehouse_id ?? undefined,
            referenceUnitCostGross: line.reference_unit_cost_gross ?? undefined,
            lineDebitAmount: line.line_debit_amount ?? undefined,
        })),
    }
}

export type PurchaseReturnOrderListQuery = {
    purchaseOrderId?: string
    status?: string
    purchaseReturnNo?: string
    scopeVersion?: string
    page?: number
    pageSize?: number
}

export type PurchaseReturnOrderListResult = {
    rows: PurchaseReturnOrderRow[]
    total: number
    page: number
    pageSize: number
    emptyReason?: string | null
    scopeVersion?: string
    policyVersion?: number
    organizationVersion?: number
    scopeSummary?: string
}

/**
 * 查询采购退货单列表（可按原采购单、状态或单号筛选）。
 */
export async function fetchPurchaseReturnOrder(
    id: string,
): Promise<PurchaseReturnOrderRow> {
    const row = await apiGet<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(id)}`,
    )
    return projectPurchaseReturnOrder(row)
}

export async function fetchPurchaseReturnOrders(
    params: PurchaseReturnOrderListQuery,
): Promise<PurchaseReturnOrderListResult> {
    const pageNo = params.page ?? 1
    const pageSize = params.pageSize ?? PURCHASE_RETURN_ORDER_MAX_PAGE_SIZE
    const query: Record<string, string | number | undefined> = {
        purchase_order_id: params.purchaseOrderId || undefined,
        status: params.status || undefined,
        purchase_return_no: params.purchaseReturnNo || undefined,
        scope_version: params.scopeVersion,
        page: pageNo,
        page_size: pageSize,
        sort_by: "created_at",
        sort_dir: "desc",
    }
    const page = await apiGet<BackendPurchaseReturnOrderPage>(
        "/admin/purchase-return-orders",
        query,
    )
    return {
        rows: (page.items ?? []).map(projectPurchaseReturnOrder),
        total: page.total ?? (page.items ?? []).length,
        page: page.page ?? pageNo,
        pageSize: page.page_size ?? pageSize,
        emptyReason: page.empty_reason,
        scopeVersion: page.scope_version,
        policyVersion: page.policy_version,
        organizationVersion: page.organization_version,
        scopeSummary: page.scope_summary,
    }
}

export type CreatePurchaseReturnOrderInput = {
    purchaseOrderId: string
    salesReturnCaseId?: string
    salesReturnNo?: string
    returnMode:
        | "company_warehouse_to_supplier"
        | "direct_to_supplier"
        | "no_physical_return"
    submitForApproval?: boolean
    debitAmount?: string
    amountAdjustmentReason?: string
    supplierConfirmation?: string
    idempotencyKey?: string
    lines: Array<{
        purchaseOrderRevisionLineId: string
        returnQuantity: string
        warehouseId?: string
        lineDebitAmount?: string
    }>
}

/** 创建采购退货单（支持保存草稿或立即提交审批）。 */
export async function createPurchaseReturnOrder(
    input: CreatePurchaseReturnOrderInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        "/admin/purchase-return-orders",
        {
            purchase_order_id: input.purchaseOrderId,
            sales_return_case_id: input.salesReturnCaseId || undefined,
            sales_return_no: input.salesReturnNo || undefined,
            return_mode: input.returnMode,
            submit_for_approval: input.submitForApproval ?? false,
            debit_amount: input.debitAmount?.trim() || undefined,
            amount_adjustment_reason:
                input.amountAdjustmentReason?.trim() || undefined,
            supplier_confirmation:
                input.supplierConfirmation?.trim() || undefined,
            idempotency_key: input.idempotencyKey || undefined,
            lines: input.lines.map((line) => ({
                purchase_order_revision_line_id:
                    line.purchaseOrderRevisionLineId,
                return_quantity: line.returnQuantity,
                warehouse_id: line.warehouseId || undefined,
                line_debit_amount: line.lineDebitAmount?.trim() || undefined,
            })),
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type UpdatePurchaseReturnOrderDraftInput = {
    id: string
    expectedVersion: number
    returnMode?:
        | "company_warehouse_to_supplier"
        | "direct_to_supplier"
        | "no_physical_return"
    debitAmount?: string
    amountAdjustmentReason?: string
    supplierConfirmation?: string
    idempotencyKey?: string
    lines?: Array<{
        purchaseOrderRevisionLineId: string
        returnQuantity: string
        warehouseId?: string
        lineDebitAmount?: string
    }>
}

/** 更新草稿或已驳回状态的采购退货单。 */
export async function updatePurchaseReturnOrderDraft(
    input: UpdatePurchaseReturnOrderDraftInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPut<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}`,
        {
            expected_version: input.expectedVersion,
            return_mode: input.returnMode,
            debit_amount: input.debitAmount?.trim() || undefined,
            amount_adjustment_reason:
                input.amountAdjustmentReason !== undefined
                    ? input.amountAdjustmentReason.trim()
                    : undefined,
            supplier_confirmation:
                input.supplierConfirmation !== undefined
                    ? input.supplierConfirmation.trim()
                    : undefined,
            idempotency_key: input.idempotencyKey || undefined,
            lines: input.lines?.map((line) => ({
                purchase_order_revision_line_id:
                    line.purchaseOrderRevisionLineId,
                return_quantity: line.returnQuantity,
                warehouse_id: line.warehouseId || undefined,
                line_debit_amount: line.lineDebitAmount?.trim() || undefined,
            })),
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type SubmitPurchaseReturnOrderInput = {
    id: string
    expectedVersion: number
    idempotencyKey: string
    resubmissionReason?: string
}

/** 提交或重新提交采购退货单审批。 */
export async function submitPurchaseReturnOrder(
    input: SubmitPurchaseReturnOrderInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}/submit`,
        {
            expected_version: input.expectedVersion,
            idempotency_key: input.idempotencyKey,
            resubmission_reason: input.resubmissionReason?.trim() || undefined,
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type CancelPurchaseReturnOrderApprovalInput = {
    id: string
    expectedVersion: number
    reason: string
    idempotencyKey: string
}

/** 撤回审批中的采购退货单至草稿。 */
export async function cancelPurchaseReturnOrderApproval(
    input: CancelPurchaseReturnOrderApprovalInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}/cancel-approval`,
        {
            expected_version: input.expectedVersion,
            reason: input.reason.trim(),
            idempotency_key: input.idempotencyKey,
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type OutboundPurchaseReturnOrderInput = {
    id: string
    expectedVersion: number
    note?: string
    supplierConfirmation?: string
}

/** 仓储执行公司仓采购退货出库，扣减仓库可用库存并写入采购退货出库流水。 */
export async function outboundPurchaseReturnOrder(
    input: OutboundPurchaseReturnOrderInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}/outbound`,
        {
            expected_version: input.expectedVersion,
            note: input.note || undefined,
            supplier_confirmation:
                input.supplierConfirmation?.trim() || undefined,
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type CompletePurchaseReturnOrderInput = {
    id: string
    expectedVersion: number
    note?: string
}

/** 完成已退货的采购退货单，收口公司仓退供应商闭环。 */
export async function completePurchaseReturnOrder(
    input: CompletePurchaseReturnOrderInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}/complete`,
        {
            expected_version: input.expectedVersion,
            note: input.note || undefined,
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type VoidPurchaseReturnOrderInput = {
    id: string
    expectedVersion: number
    reason: string
}

/** 作废尚未出库完成的采购退货单。 */
export async function voidPurchaseReturnOrder(
    input: VoidPurchaseReturnOrderInput,
): Promise<PurchaseReturnOrderRow> {
    const dto = await apiPost<BackendPurchaseReturnOrder>(
        `/admin/purchase-return-orders/${encodeURIComponent(input.id)}/void`,
        {
            expected_version: input.expectedVersion,
            reason: input.reason,
        },
    )
    return projectPurchaseReturnOrder(dto)
}

export type ConfirmSalesDirectReturnInput = {
    taskId: string
    expectedTaskVersion: string
    receiptReference: string
    idempotencyKey: string
    debitAmount?: string
    amountAdjustmentReason?: string
}

export function confirmSalesDirectReturn(input: ConfirmSalesDirectReturnInput) {
    return apiPost<string>(
        `/admin/purchase-direct-return-tasks/${encodeURIComponent(input.taskId)}/confirm`,
        {
            expected_task_version: input.expectedTaskVersion,
            receipt_reference: input.receiptReference,
            idempotency_key: input.idempotencyKey,
            debit_amount: input.debitAmount?.trim() || undefined,
            amount_adjustment_reason:
                input.amountAdjustmentReason?.trim() || undefined,
        },
    )
}

import { apiGet } from "@/lib/api"
import { isApiError } from "@/lib/api/errors"
import { displayBusinessText, displayName } from "@/lib/display-name"
import { hasPermission } from "@/lib/permissions"
import { fetchFulfillmentOperation } from "@/features/fulfillment-operations/api"
import { lineItemTitle } from "@/features/fulfillment-operations/lib/readable-label"
import {
    OPERATION_TYPE_LABEL,
    type FulfillmentOperationType,
} from "@/features/fulfillment-operations/types"
import { listRequests } from "@/features/invoice-requests/api"
import { fetchPaymentArrangement } from "@/features/purchase-orders/api/payment-arrangement"
import { fetchPurchaseOrderDetail } from "@/features/purchase-orders/api/purchase-order-queries-api"
import { fetchPurchaseReturnOrders } from "@/features/purchase-orders/api/purchase-return-orders"
import { fetchRequest } from "@/features/purchase-payment-requests/api"
import { fetchInquiry } from "@/features/sales-inquiries/api"
import { fetchSalesReturnCase } from "@/features/sales-orders/api/sales-return-cases"
import { salesLineSpecification } from "@/features/sales-orders/lib/sales-line-specification"
import { compareDecimal, formatCurrencyFixed } from "@/lib/fixed-decimal"
import type {
    BackendSalesOrderDetail,
    BackendRevisionCommercial,
    BackendSubmission,
    BackendWorkingCopy,
    BackendWorkingCopyLine,
} from "@/features/sales-orders/api/contracts"
import type {
    BackendPaymentReversal,
    BackendSupplierPayment,
} from "@/features/supplier-payables/api/mappers"
import type { WorkspaceWorkItem } from "../types"
import { normalizeObjectType } from "./object-type"
import { SOURCE_SALES_ORDER_LABEL } from "./source-sales-order"
import {
    workspaceFulfillmentDescriptor,
    type WorkspaceFulfillmentDescriptor,
} from "./workspace-fulfillment"
import {
    remainingApprovedInvoiceAmount,
    workspaceInvoiceDescriptor,
} from "./workspace-invoice"

export type WorkspaceFactSection = Readonly<{
    label: string
    value: string
    numeric?: boolean
    objectId?: string
}>

export type WorkspaceFactLine = Readonly<{
    title: string
    quantity?: string
    productQuantity?: {
        value: string
        unit: string
        unitName?: string
        skuId?: string
        amount?: string
    }
    dueLabel?: string
}>

export type WorkspaceDocumentFacts = Readonly<{
    documentNumber?: string
    counterparty?: string
    impact: string
    listSummary?: string
    sections: readonly WorkspaceFactSection[]
    lines: readonly WorkspaceFactLine[]
    moreCount: number
}>

export function withWorkspaceUnitNames(
    facts: WorkspaceDocumentFacts,
    names: ReadonlyMap<string, string>,
): WorkspaceDocumentFacts {
    return {
        ...facts,
        lines: facts.lines.map((line) => {
            const product = line.productQuantity
            if (!product) return line
            const unit = product.unitName ?? names.get(product.unit.trim())
            const quantity = unit ? `${product.value} ${unit}` : product.value
            return {
                ...line,
                quantity: product.amount
                    ? `${quantity} · ${product.amount}`
                    : quantity,
            }
        }),
    }
}

const LINE_LIMIT = 3

const SALES_ORDER_TYPES = new Set([
    "sales_order",
    "voucher_sales_order",
    "salesorder",
])

const RECEIPT_TYPES = new Set(["customer_receipt", "customerreceipt"])

const PAYMENT_REVERSAL_TYPES = new Set(["payment_reversal", "paymentreversal"])

export { normalizeObjectType } from "./object-type"

/**
 * 工作台任务是否应补拉单据事实。
 */
export function shouldLoadDocumentFacts(input: {
    businessObjectType: string
    hasSummary: boolean
}): boolean {
    if (input.hasSummary) return false
    const kind = normalizeObjectType(input.businessObjectType)
    return (
        SALES_ORDER_TYPES.has(kind) ||
        RECEIPT_TYPES.has(kind) ||
        PAYMENT_REVERSAL_TYPES.has(kind)
    )
}

/**
 * 按单据类型读取工作台只读事实。未知类型返回 null。
 */
export async function fetchWorkspaceDocumentFacts(input: {
    workItemType: string
    businessObjectType: string
    businessObjectId: string
    subjectVersion: string
}): Promise<WorkspaceDocumentFacts | null> {
    const id = input.businessObjectId.trim()
    if (!id) return null
    const kind = normalizeObjectType(input.businessObjectType)
    if (SALES_ORDER_TYPES.has(kind))
        return loadSalesOrderFacts(id, input.subjectVersion, input.workItemType)
    if (RECEIPT_TYPES.has(kind))
        return loadCustomerReceiptFacts(id, input.subjectVersion)
    if (PAYMENT_REVERSAL_TYPES.has(kind)) {
        return loadPaymentReversalFacts(id, input.subjectVersion)
    }
    return null
}

export class WorkspaceMaterialReferenceMismatch extends Error {}

export type WorkspaceTaskListMaterials =
    | WorkspaceDocumentFacts
    | "unavailable"
    | "reference_mismatch"

type WorkspaceTaskListSource = {
    canRead: (permissions: readonly string[]) => boolean
    load: (
        item: WorkspaceWorkItem,
        permissions: readonly string[],
    ) => Promise<WorkspaceTaskListMaterials>
}

const FULFILLMENT_DETAIL_PERMISSIONS: Record<FulfillmentOperationType, string> =
    {
        RECEIPT: "purchase_receipt:detail",
        WAREHOUSE_SHIP: "delivery:detail",
        SUPPLIER_DIRECT: "delivery:detail",
        ELECTRONIC: "electronic_delivery:list",
        SERVICE: "service_fulfillment:list",
    }

/** 按任务类型选择资料接口及其读取资格。 */
export function workspaceTaskListSource(
    item: WorkspaceWorkItem,
): WorkspaceTaskListSource | undefined {
    const kind = normalizeObjectType(item.businessObjectType)
    if (item.workItemType === "FULFILLMENT_OPERATION") {
        const descriptor = workspaceFulfillmentDescriptor(item)
        return {
            canRead: (permissions) =>
                !descriptor ||
                hasPermission(
                    permissions,
                    FULFILLMENT_DETAIL_PERMISSIONS[
                        descriptor.operationTypes[0]
                    ],
                ),
            load: (item, permissions) =>
                loadFulfillmentFacts(item, descriptor, permissions),
        }
    }
    if (
        item.workItemType === "SALES_INQUIRY_PROCESSING" &&
        kind === "sales_inquiry"
    ) {
        return {
            canRead: (permissions) =>
                hasPermission(permissions, "procurement_inquiry:detail"),
            load: loadInquiryFacts,
        }
    }
    if (
        item.workItemType === "PURCHASE_PAYMENT_ARRANGEMENT" &&
        kind === "purchase_order"
    ) {
        return {
            canRead: (permissions) =>
                hasPermission(permissions, "purchase_order:detail"),
            load: loadPaymentArrangementFacts,
        }
    }
    if (
        item.workItemType === "SUPPLIER_PAYMENT_EXECUTION" &&
        kind === "purchase_payment_request"
    ) {
        return {
            canRead: (permissions) =>
                item.status === "OPEN"
                    ? item.allowedActions.includes("PROCESS")
                    : hasPermission(
                          permissions,
                          "purchase_payment_request:detail",
                      ),
            load: loadPaymentExecutionFacts,
        }
    }
    if (item.workItemType === "SALES_INVOICE_EXECUTION") {
        return {
            canRead: (permissions) =>
                hasPermission(permissions, "sales_invoice_request:list"),
            load: loadInvoiceExecutionFacts,
        }
    }
    if (
        item.workItemType === "SALES_RETURN_WAREHOUSE_INSPECTION" ||
        item.workItemType === "SALES_RETURN_RESHIP_EXECUTION" ||
        item.workItemType === "SALES_RETURN_CUSTOMER_REFUND" ||
        item.workItemType === "SALES_RETURN_RED_INVOICE" ||
        item.workItemType === "PURCHASE_DIRECT_RETURN" ||
        item.workItemType === "PURCHASE_RETURN_ARRANGE"
    ) {
        return {
            canRead: (permissions) =>
                hasPermission(permissions, "sales_return_case:detail") ||
                hasPermission(permissions, "sales_return_case:list") ||
                hasPermission(permissions, "sales_return_case:inspect") ||
                hasPermission(permissions, "sales_return_case:reship") ||
                item.allowedActions.includes("PROCESS"),
            load: loadSalesReturnTaskFacts,
        }
    }
    if (item.workItemType === "PURCHASE_RETURN_OUTBOUND") {
        return {
            canRead: (permissions) =>
                hasPermission(permissions, "purchase_return_order:list") ||
                hasPermission(permissions, "purchase_return_order:outbound") ||
                item.allowedActions.includes("PROCESS"),
            load: loadPurchaseReturnOutboundFacts,
        }
    }
    return undefined
}

async function loadFulfillmentFacts(
    item: WorkspaceWorkItem,
    descriptor: WorkspaceFulfillmentDescriptor | null,
    permissions: readonly string[],
): Promise<WorkspaceTaskListMaterials> {
    if (!descriptor || !item.businessObjectId || !item.subjectVersion)
        return "reference_mismatch"

    const [operationType] = descriptor.operationTypes
    let operation
    try {
        operation = await fetchFulfillmentOperation(
            item.businessObjectId,
            operationType,
            {
                sourceVersion: item.subjectVersion,
                open: item.status === "OPEN",
                permissions,
            },
        )
    } catch (error) {
        if (isApiError(error)) {
            if (error.status === 404) return "unavailable"
            // 采购或仓储用户无原销售单范围时降级为采购单或任务已有元数据，避免整页崩溃。
            if (error.status === 403) {
                return buildFulfillmentFallbackFacts(
                    item,
                    operationType,
                    permissions,
                )
            }
        }
        throw error
    }
    if (!operation) return "reference_mismatch"

    const source = operation.source
    const prefersPurchase =
        operationType === "RECEIPT" || descriptor.role === "procurement"
    const supplier = displayName(source.supplierLabel)
    const customer = displayName(source.customerLabel)
    const sections: WorkspaceFactSection[] = [
        { label: "履约方式", value: OPERATION_TYPE_LABEL[operationType] },
    ]
    if (source.purchaseNo) {
        sections.push({
            label: "来源采购单",
            value: source.purchaseNo,
            objectId: source.purchaseOrderId,
        })
    }
    if (source.salesOrderNo) {
        sections.push({
            label: "来源销售单",
            value: source.salesOrderNo,
            objectId: source.salesOrderId,
        })
    }
    const lines = operation.lines.slice(0, LINE_LIMIT).map((line, index) => ({
        title: lineItemTitle(line.itemName, index),
        quantity: line.remainingQuantity,
        productQuantity: {
            value: line.remainingQuantity,
            unit: line.unitCode,
            unitName: line.unitName,
            skuId: line.skuId,
        },
    }))
    return {
        documentNumber: displayBusinessText(
            operation.summary,
            operation.operationId,
        ),
        counterparty: prefersPurchase
            ? supplier || customer
            : customer || supplier,
        impact: item.impactSummary,
        sections,
        lines,
        moreCount: operation.lines.length - lines.length,
    }
}

async function buildFulfillmentFallbackFacts(
    item: WorkspaceWorkItem,
    operationType: FulfillmentOperationType,
    permissions: readonly string[],
): Promise<WorkspaceTaskListMaterials> {
    const sections: WorkspaceFactSection[] = [
        { label: "履约方式", value: OPERATION_TYPE_LABEL[operationType] },
        ...(item.summarySections ?? []),
    ]
    let documentNumber = displayBusinessText(
        item.stableNumber,
        item.businessObjectId,
    )
    let counterparty = emptyToUndefined(item.counterpartyName)

    if (
        normalizeObjectType(item.businessObjectType) === "purchase_order" &&
        hasPermission(permissions, "purchase_order:detail")
    ) {
        try {
            const po = await fetchPurchaseOrderDetail(item.businessObjectId)
            documentNumber =
                displayBusinessText(po.purchase_no, po.id) ?? documentNumber
            counterparty =
                displayName(po.supplier_name, po.supplier_id) ?? counterparty
            pushSection(sections, "来源采购单", po.purchase_no)
        } catch {
            // 回退采购单详情失败时继续使用任务元数据，避免二次报错。
        }
    }

    if (!documentNumber && !counterparty && !(item.briefLines?.length ?? 0)) {
        return "unavailable"
    }
    return {
        documentNumber,
        counterparty,
        impact: item.impactSummary,
        listSummary: item.listSummary,
        sections,
        lines: item.briefLines ?? [],
        moreCount: item.briefMoreCount ?? 0,
    }
}

async function loadSalesReturnTaskFacts(
    item: WorkspaceWorkItem,
    permissions: readonly string[],
): Promise<WorkspaceTaskListMaterials> {
    const caseId = item.routeContext?.salesReturnCaseId?.trim()
    if (!caseId) return "unavailable"
    try {
        const row = await fetchSalesReturnCase(caseId)
        const sections: WorkspaceFactSection[] = [
            { label: "售后单号", value: row.returnNo },
            { label: "退货路径", value: row.returnRouteLabel },
            { label: "处置方式", value: row.resolutionModeLabel },
            { label: "原因", value: row.reason },
        ]
        pushSection(sections, "原销售单", row.salesOrderNo)
        pushSection(sections, "来源销售单", row.salesOrderNo)
        const pendingInspectCount = row.lines.filter(
            (line) => line.receivedQuantity == null,
        ).length
        const pendingReshipCount = row.lines.filter(
            (line) => compareDecimal(line.remainingReshipQuantity, "0", 6) > 0,
        ).length
        sections.push({
            label: "退货行数",
            value: `${row.lines.length} 行`,
            numeric: true,
        })
        if (item.workItemType === "SALES_RETURN_WAREHOUSE_INSPECTION") {
            sections.push({
                label: "待验行数",
                value: `${pendingInspectCount} 行`,
                numeric: true,
            })
        } else if (item.workItemType === "SALES_RETURN_RESHIP_EXECUTION") {
            sections.push({
                label: "待补行数",
                value: `${pendingReshipCount} 行`,
                numeric: true,
            })
        }
        const lines: WorkspaceFactLine[] = row.lines
            .slice(0, LINE_LIMIT)
            .map((line, index) => {
                const title = [line.productName, line.specification]
                    .filter(Boolean)
                    .join(" · ")
                const qty =
                    item.workItemType === "SALES_RETURN_RESHIP_EXECUTION"
                        ? line.remainingReshipQuantity
                        : line.requestedQuantity
                return {
                    title: title || `商品明细 ${index + 1}`,
                    quantity: line.unit ? `${qty} ${line.unit}` : qty,
                }
            })
        return {
            documentNumber: row.returnNo,
            counterparty:
                row.customerName || emptyToUndefined(item.counterpartyName),
            impact: item.impactSummary,
            listSummary: joinSummary([
                row.caseTypeLabel,
                row.returnRouteLabel,
                row.salesOrderNo,
            ]),
            sections,
            lines,
            moreCount: Math.max(0, row.lines.length - lines.length),
        }
    } catch (error) {
        if (
            isApiError(error) &&
            (error.status === 403 || error.status === 404)
        ) {
            if (
                (item.workItemType === "PURCHASE_DIRECT_RETURN" ||
                    item.workItemType === "PURCHASE_RETURN_ARRANGE") &&
                hasPermission(permissions, "purchase_order:detail")
            ) {
                try {
                    const po = await fetchPurchaseOrderDetail(
                        item.businessObjectId,
                    )
                    return {
                        documentNumber: displayBusinessText(
                            po.purchase_no,
                            po.id,
                        ),
                        counterparty: displayName(
                            po.supplier_name,
                            po.supplier_id,
                        ),
                        impact: item.impactSummary,
                        sections: [],
                        lines: [],
                        moreCount: 0,
                    }
                } catch {
                    return "unavailable"
                }
            }
            return "unavailable"
        }
        throw error
    }
}

async function loadPurchaseReturnOutboundFacts(
    item: WorkspaceWorkItem,
): Promise<WorkspaceTaskListMaterials> {
    const targetId = item.routeContext?.purchaseReturnOrderId?.trim()
    try {
        const result = await fetchPurchaseReturnOrders({
            purchaseOrderId: item.businessObjectId,
        })
        const row = targetId
            ? result.rows.find(
                  (entry) => entry.purchaseReturnOrderId === targetId,
              )
            : result.rows[0]
        if (!row) return "unavailable"
        const sections: WorkspaceFactSection[] = [
            { label: "退货单号", value: row.purchaseReturnNo },
            { label: "退货模式", value: row.returnModeLabel },
            {
                label: "退货行数",
                value: `${row.lines.length} 行`,
                numeric: true,
            },
        ]
        return {
            documentNumber: row.purchaseReturnNo,
            counterparty: emptyToUndefined(item.counterpartyName),
            impact: item.impactSummary,
            listSummary: joinSummary([
                row.returnModeLabel,
                `${row.lines.length} 行明细`,
            ]),
            sections,
            lines: [],
            moreCount: 0,
        }
    } catch (error) {
        if (isApiError(error) && (error.status === 403 || error.status === 404))
            return "unavailable"
        throw error
    }
}

async function loadPaymentExecutionFacts(
    item: WorkspaceWorkItem,
): Promise<WorkspaceTaskListMaterials> {
    if (!item.subjectVersion) return "reference_mismatch"

    const open = item.status === "OPEN"
    let request
    try {
        request = await fetchRequest(
            item.businessObjectId,
            open ? item.workItemId : undefined,
        )
    } catch (error) {
        // 队列刷新前，刚完成或转交的任务可能仍在当前页。
        if (isApiError(error)) {
            if (error.status === 403 || error.status === 404)
                return "unavailable"
            if (error.status === 409) return "reference_mismatch"
        }
        throw error
    }
    if (
        request.id !== item.businessObjectId ||
        String(request.submission_version) !== item.subjectVersion
    ) {
        return "reference_mismatch"
    }

    const sections: WorkspaceFactSection[] = [
        {
            label: open ? "待付金额" : "已付金额",
            value: formatYuan(
                open ? request.unpaid_amount : request.paid_amount,
            ),
            numeric: true,
        },
    ]
    pushSection(sections, "申请说明", request.description)
    pushSection(
        sections,
        "我方付款主体",
        displayName(request.our_company_name, request.our_company_id),
    )
    pushSection(sections, "希望付款日", request.desired_payment_date)

    return {
        documentNumber: displayBusinessText(request.request_no, request.id),
        counterparty: displayName(request.supplier_name, request.supplier_id),
        impact: item.impactSummary,
        sections,
        lines: [],
        moreCount: 0,
    }
}

async function loadInvoiceExecutionFacts(
    item: WorkspaceWorkItem,
): Promise<WorkspaceTaskListMaterials> {
    const descriptor = workspaceInvoiceDescriptor(item)
    if (!descriptor || !item.workItemId || !item.subjectVersion)
        return "reference_mismatch"

    const page = await listRequests({
        work_item_id: item.workItemId,
        receivable_account_id: descriptor.receivableAccountId,
        page_size: 2,
    })
    const [request] = page.items
    if (!request) return "unavailable"

    const open = item.status === "OPEN"
    if (
        page.items.length !== 1 ||
        !request.id ||
        request.work_item_id !== item.workItemId ||
        request.receivable_account_id !== descriptor.receivableAccountId ||
        (request.status !== "approved" &&
            (open || request.status !== "completed"))
    ) {
        return "reference_mismatch"
    }

    const salesOrderNo = displayBusinessText(
        request.sales_order_no,
        request.sales_order_id,
    )
    const sections: WorkspaceFactSection[] = []
    pushSection(
        sections,
        "开票内容",
        request.data.invoice_content || request.data.lines?.[0]?.content,
    )
    pushSection(sections, SOURCE_SALES_ORDER_LABEL, salesOrderNo)
    pushSection(sections, "备注", request.data.reason)
    const remaining = remainingApprovedInvoiceAmount(
        request.data.amount,
        request.invoiced_amount,
    )
    if (remaining !== null && compareDecimal(remaining, "0", 2) >= 0) {
        sections.push({
            label: open ? "待开票金额" : "已开票金额",
            value: formatYuan(open ? remaining : request.invoiced_amount),
            numeric: true,
        })
    }

    return {
        documentNumber:
            displayBusinessText(request.request_no, request.id) ?? salesOrderNo,
        counterparty: displayName(
            request.data.invoice_title,
            request.customer_id,
            request.counterparty_party_id,
        ),
        impact: item.impactSummary,
        sections,
        lines: [],
        moreCount: 0,
    }
}

async function loadInquiryFacts(
    item: WorkspaceWorkItem,
): Promise<WorkspaceDocumentFacts> {
    const inquiry = await fetchInquiry(
        item.businessObjectId,
        true,
        item.workItemId,
    )
    const task =
        "work_items" in inquiry
            ? inquiry.work_items.find((work) => work.id === item.workItemId)
            : undefined
    const requirement = inquiry.requirements.find(
        (entry) => entry.version === inquiry.requirement_version,
    )
    if (
        inquiry.id !== item.businessObjectId ||
        !task ||
        task.status !== item.status ||
        String(task.version) !== item.taskVersion ||
        task.subject_version !== item.subjectVersion ||
        !requirement ||
        `requirement-${requirement.version}` !== item.subjectVersion
    ) {
        throw new WorkspaceMaterialReferenceMismatch(
            "询价资料与任务不一致，请刷新任务",
        )
    }

    const assignedIds = new Set(task.line_ids)
    const assignedLines = requirement.data.lines.filter((line) =>
        assignedIds.has(line.line_id),
    )
    if (
        assignedLines.length !== assignedIds.size ||
        assignedLines.length === 0
    ) {
        throw new WorkspaceMaterialReferenceMismatch(
            "询价责任行已变化，请刷新任务",
        )
    }
    const lines = assignedLines.slice(0, LINE_LIMIT).map((line) => ({
        title: [line.product_name, line.specification]
            .filter(Boolean)
            .join(" · "),
        quantity: line.quantity,
        productQuantity: {
            value: line.quantity,
            unit: line.unit_code,
            skuId: line.sku_id,
        },
    }))
    return {
        documentNumber: displayBusinessText(inquiry.inquiry_no, inquiry.id),
        counterparty: displayName(inquiry.customer_name, inquiry.customer_id),
        impact: item.impactSummary,
        sections: [{ label: "询价明细", value: `${assignedLines.length} 项` }],
        lines,
        moreCount: assignedLines.length - lines.length,
    }
}

async function loadPaymentArrangementFacts(
    item: WorkspaceWorkItem,
): Promise<WorkspaceDocumentFacts> {
    const id = item.businessObjectId
    const [order, arrangement] = await Promise.all([
        fetchPurchaseOrderDetail(id),
        item.status === "OPEN" ? fetchPaymentArrangement(id) : undefined,
    ])
    if (
        order.id !== id ||
        !order.current_revision_id ||
        order.current_revision_id !== item.subjectVersion ||
        (arrangement &&
            (arrangement.task_id !== item.workItemId ||
                String(arrangement.task_version) !== item.taskVersion))
    ) {
        throw new WorkspaceMaterialReferenceMismatch(
            "采购付款资料与任务不一致，请刷新任务",
        )
    }

    const sections: WorkspaceFactSection[] = []
    if (arrangement) {
        pushSection(sections, "付款条件", arrangement.payment_term_label)
        sections.push({
            label: "可申请余额",
            value: formatYuan(arrangement.available_amount),
            numeric: true,
        })
        if (arrangement.payment_blocked) {
            sections.push({ label: "付款状态", value: "付款受阻" })
        }
    }
    return {
        documentNumber: displayBusinessText(order.purchase_no, order.id),
        counterparty: displayName(order.supplier_name, order.supplier_id),
        impact: item.impactSummary,
        sections,
        lines: [],
        moreCount: 0,
    }
}

type CustomerReceiptDto = Readonly<{
    id: string
    version: number | string
    receipt_no: string
    amount: string
    received_at: number
    bank_reference?: string | null
    unallocated_amount?: string | null
    allocated_total?: string | null
    allocations?: readonly Readonly<{
        allocated_amount: string
        receivable_entry_id: string
    }>[]
}>

async function loadSalesOrderFacts(
    salesOrderId: string,
    subjectVersion: string,
    workItemType: string,
): Promise<WorkspaceDocumentFacts | null> {
    let detail: BackendSalesOrderDetail
    try {
        detail = await apiGet<BackendSalesOrderDetail>(
            `/admin/sales-orders/${encodeURIComponent(salesOrderId)}`,
        )
    } catch (error) {
        // 无原销售单读取范围（如采购/仓储角色）时优雅返回 null，不让任务工作台报错崩溃。
        if (isApiError(error) && (error.status === 403 || error.status === 404))
            return null
        throw error
    }
    if (detail.id !== salesOrderId)
        throw new Error("关联销售单不一致，请刷新任务后重试")
    if (workItemType === "CUSTOMER_ACCEPTANCE_REGISTRATION") {
        if (detail.business_type !== "GOODS_SERVICE")
            throw new WorkspaceMaterialReferenceMismatch(
                "关联销售单与验收任务不一致，请刷新任务后重试",
            )
        // 验收任务跟随销售单。验收和财务进度会更新单据的锁版本。
        const revision = detail.revisions.find(
            (entry) => entry.id === detail.current_revision_id,
        )
        if (!revision)
            throw new WorkspaceMaterialReferenceMismatch(
                "未找到验收任务对应销售单的生效版本，请刷新任务后重试",
            )
        return {
            ...salesContentToFacts(detail.business_type, {
                ...revision,
                lines: revision.commercial_lines ?? [],
            }),
            documentNumber: detail.order_no,
        }
    }
    // 供给分配绑定提交记录 ID；提交序号与修订 ID 继续按各自引用精确匹配。
    const submission = detail.submissions.find(
        (entry) =>
            entry.id === subjectVersion ||
            String(entry.submission_no) === subjectVersion,
    )
    if (submission)
        return {
            ...salesContentToFacts(detail.business_type, submission),
            documentNumber: detail.order_no,
        }
    const revision = detail.revisions.find(
        (entry) => entry.id === subjectVersion,
    )
    if (revision)
        return {
            ...salesContentToFacts(detail.business_type, {
                ...revision,
                lines: revision.commercial_lines ?? [],
            }),
            documentNumber: detail.order_no,
        }
    throw new Error("未找到任务对应的销售单版本，请刷新任务后重试")
}

/**
 * 把销售单详情转成工作台只读事实。
 */
export function salesOrderDocumentFacts(
    detail: BackendSalesOrderDetail,
): WorkspaceDocumentFacts | null {
    const content = pickSalesContent(detail)
    if (!content) return null
    return {
        ...salesContentToFacts(detail.business_type, content),
        documentNumber: detail.order_no,
    }
}

async function loadCustomerReceiptFacts(
    receiptId: string,
    subjectVersion: string,
): Promise<WorkspaceDocumentFacts | null> {
    const receipt = await apiGet<CustomerReceiptDto>(
        `/admin/customer-receipts/${encodeURIComponent(receiptId)}`,
    )
    if (receipt.id !== receiptId || String(receipt.version) !== subjectVersion)
        throw new Error("关联回款资料版本已变化，请刷新任务后重试")
    const amount = formatYuan(receipt.amount)
    const sections: WorkspaceFactSection[] = [
        { label: "含税金额", value: amount, numeric: true },
        { label: "到账日", value: formatDate(receipt.received_at) },
    ]
    pushSection(sections, "银行流水", receipt.bank_reference)
    if (receipt.unallocated_amount) {
        sections.push({
            label: "未分配",
            value: formatYuan(receipt.unallocated_amount),
            numeric: true,
        })
    }
    const lines = (receipt.allocations ?? [])
        .slice(0, LINE_LIMIT)
        .map((row): WorkspaceFactLine => ({
            title: "核销应收",
            quantity: formatYuan(row.allocated_amount),
        }))
    return {
        documentNumber: receipt.receipt_no,
        impact: "不审批则回款不能过账、不能核销应收",
        listSummary: joinSummary([amount, receipt.bank_reference ?? undefined]),
        sections,
        lines,
        moreCount: Math.max(0, (receipt.allocations?.length ?? 0) - LINE_LIMIT),
    }
}

async function loadPaymentReversalFacts(
    reversalId: string,
    subjectVersion: string,
): Promise<WorkspaceDocumentFacts> {
    const reversal = await apiGet<BackendPaymentReversal>(
        `/admin/payment-reversals/${encodeURIComponent(reversalId)}`,
    )
    if (
        reversal.id !== reversalId ||
        String(reversal.version) !== subjectVersion
    )
        throw new Error("关联冲正资料版本已变化，请刷新任务后重试")
    const payment = await apiGet<BackendSupplierPayment>(
        `/admin/supplier-payments/${encodeURIComponent(
            reversal.original_supplier_payment_id,
        )}`,
    )
    return paymentReversalDocumentFacts(reversal, payment)
}

/**
 * 把付款冲正与原付款裁剪成工作台只读事实。
 *
 * 待审批冲正只说明潜在影响，不修改付款金额与状态。
 */
export function paymentReversalDocumentFacts(
    reversal: BackendPaymentReversal,
    payment: BackendSupplierPayment,
): WorkspaceDocumentFacts {
    const reversalAmount = formatYuan(reversal.amount)
    const sections: WorkspaceFactSection[] = [
        { label: "冲正金额", value: reversalAmount, numeric: true },
        {
            label: "原付款单",
            value: payment.payment_no,
            objectId: payment.id,
        },
        {
            label: "原付款金额",
            value: formatYuan(payment.amount),
            numeric: true,
        },
        { label: "冲正原因", value: reversal.reason_text },
        { label: "冲正日期", value: formatDate(reversal.occurred_at) },
        { label: "付款日期", value: formatDate(payment.paid_at) },
    ]
    pushSection(sections, "供应商", payment.supplier_name)
    pushSection(sections, "银行流水", payment.bank_reference)
    const lines = payment.allocations
        .slice(0, LINE_LIMIT)
        .map((allocation): WorkspaceFactLine => ({
            title: allocation.source_document_no?.trim() || "原付款核销明细",
            quantity: formatYuan(allocation.allocated_amount),
        }))
    return {
        documentNumber: reversal.reversal_no,
        counterparty: emptyToUndefined(payment.supplier_name),
        impact: "审批通过前原付款保持不变；通过后系统追加冲正记录并回冲原付款。",
        listSummary: joinSummary([
            payment.supplier_name ?? undefined,
            reversalAmount,
            payment.payment_no,
        ]),
        sections,
        lines,
        moreCount: Math.max(0, payment.allocations.length - LINE_LIMIT),
    }
}

function pickSalesContent(
    detail: BackendSalesOrderDetail,
): BackendSubmission | BackendWorkingCopy | null {
    const inReview = [...detail.submissions]
        .filter((item) => item.status === "IN_REVIEW")
        .sort((a, b) => b.submission_no - a.submission_no)[0]
    if (inReview) return inReview
    const latest = [...detail.submissions].sort(
        (a, b) => b.submission_no - a.submission_no,
    )[0]
    return latest ?? detail.working_copy ?? null
}

function salesContentToFacts(
    businessType: string,
    content: BackendSubmission | BackendWorkingCopy | BackendRevisionCommercial,
): WorkspaceDocumentFacts {
    const voucher = businessType === "VOUCHER"
    const linesSource = content.lines ?? []
    const moreCount = Math.max(0, linesSource.length - LINE_LIMIT)
    const lines = linesSource
        .slice(0, LINE_LIMIT)
        .map((line) => mapLine(line, content.voucher_category_sku_id))
    const sections: WorkspaceFactSection[] = []
    pushSection(sections, "客户", content.customer_name)
    pushSection(sections, "业务性质", voucher ? "卡券" : "实物及服务")
    pushSection(sections, "结算主体", content.settlement_party_name)
    pushSection(sections, "合同", content.contract_no)
    sections.push({
        label: "含税金额",
        value: formatYuan(content.gross_amount),
        numeric: true,
    })
    sections.push({
        label: "不含税金额",
        value: formatYuan(content.net_amount),
        numeric: true,
    })
    if (compareDecimal(content.tax_amount, "0", 2) > 0) {
        sections.push({
            label: "税额",
            value: formatYuan(content.tax_amount),
            numeric: true,
        })
    }
    pushSection(sections, "付款条件", content.payment_term_name)
    pushSection(sections, "项目", content.project_name)
    const first = lines[0]
    return {
        counterparty: emptyToUndefined(content.customer_name),
        impact: voucher
            ? "不审批则卡券销售不能生效"
            : "不审批则销售单不能生效、不能履约",
        listSummary: joinSummary([
            content.customer_name,
            formatYuan(content.gross_amount),
            content.payment_term_name ?? undefined,
            first
                ? `${first.title}${first.quantity ? ` ${first.quantity}` : ""}`
                : undefined,
        ]),
        sections,
        lines,
        moreCount,
    }
}

function mapLine(
    line: BackendWorkingCopyLine,
    voucherCategorySkuId?: string | null,
): WorkspaceFactLine {
    const specification = salesLineSpecification(
        line.spec_snapshot,
        line.sku_id ?? voucherCategorySkuId,
        line.sku_revision_id,
    )
    const title = [line.item_name_snapshot, specification]
        .map((part) => part?.trim())
        .filter(Boolean)
        .join(" ")
    const amount = formatYuan(line.gross_amount)
    let quantity = amount
    if (line.card_count && line.card_count > 0) {
        quantity = `${line.card_count} 张 · ${amount}`
    } else if (line.quantity) quantity = `${line.quantity} · ${amount}`
    return {
        title: title || "未命名明细",
        quantity,
        productQuantity:
            !line.card_count && line.quantity
                ? {
                      value: line.quantity,
                      unit: line.unit_snapshot || line.base_unit_code || "",
                      unitName: displayName(line.unit_name),
                      skuId: line.sku_id ?? undefined,
                      amount,
                  }
                : undefined,
        dueLabel: line.fulfillment_due_at
            ? `${formatMonthDay(line.fulfillment_due_at)} 交`
            : undefined,
    }
}

function pushSection(
    sections: WorkspaceFactSection[],
    label: string,
    value?: string | null,
) {
    const text = value?.trim()
    if (!text) return
    sections.push({ label, value: text })
}

function joinSummary(parts: Array<string | undefined>): string {
    return parts
        .map((part) => part?.trim())
        .filter((part): part is string => Boolean(part))
        .join(" · ")
}

function emptyToUndefined(value?: string | null): string | undefined {
    const text = value?.trim()
    return text ? text : undefined
}

function formatYuan(raw: string): string {
    try {
        return formatCurrencyFixed(raw, {
            maxScale: 6,
            maximumFractionDigits: 2,
        })
    } catch {
        return raw
    }
}

function formatDate(unixSecs: number): string {
    const date = new Date(unixSecs * 1000)
    if (Number.isNaN(date.getTime())) return "—"
    const year = date.getFullYear()
    const month = String(date.getMonth() + 1).padStart(2, "0")
    const day = String(date.getDate()).padStart(2, "0")
    return `${year}-${month}-${day}`
}

function formatMonthDay(unixSecs: number): string {
    const date = new Date(unixSecs * 1000)
    if (Number.isNaN(date.getTime())) return ""
    return `${date.getMonth() + 1}/${date.getDate()}`
}

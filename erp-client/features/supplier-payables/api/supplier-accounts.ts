import { nullIfNotFound } from "@/lib/api/errors"
import { compareDecimal, sumFixed } from "@/lib/fixed-decimal"
import { payableDue } from "@/features/supplier-payables/lib/payable-due"
/**
 * W12 供应商往来 · 应付台账相关请求（列表、详情、核销会话）。
 * 会话共享状态见 api/shared；DTO 映射见 api/mappers。
 */

import { apiGet, apiPost } from "@/lib/api"
import type { Page } from "@/lib/api"
import {
    filterSummary,
    instantToIso,
    mapBackendPayableStatus,
    mapBackendSourceType,
    mapPayableStatus,
    mapSourceType,
    mapPaymentGuidance,
    payableEntryTypeLabel,
    projectInvoice,
    projectPayable,
    projectPayment,
    projectPaymentAllocation,
} from "@/features/supplier-payables/api/mappers"
import type {
    BackendInvoice,
    BackendPayableAccount,
    BackendPurchaseInvoiceAllocation,
} from "@/features/supplier-payables/api/mappers"
import type {
    FundsScopedPaymentResultWire,
    ScopedSupplierPaymentWire,
} from "@/features/supplier-payables/api/scoped"
import {
    LIST_PAGE_SIZE,
    nextSessionId,
} from "@/features/supplier-payables/api/shared"
import type {
    AllocationSessionView,
    AllocationTrack,
    PayableDetailView,
    PayableRow,
    PaymentRow,
    PurchaseInvoiceRow,
    SupplierAccountsListView,
    SupplierAccountsQuery,
    UnallocatedRow,
} from "@/features/supplier-payables/types"
import {
    PAYABLE_STATUS_LABEL,
    SOURCE_TYPE_LABEL,
} from "@/features/supplier-payables/types"
import { fetchPartyOption } from "@/features/party-selector/api"
import {
    fetchSupplierOption,
    fetchSupplierPartyId,
} from "@/features/entity-selectors/api/suppliers"
import {
    businessLabelOrPlaceholder,
    MISSING_SUPPLIER_NAME,
} from "@/features/supplier-payables/lib/display-labels"
import {
    missingSourceDocumentNo,
    payablePreviewHref,
} from "@/features/supplier-payables/lib/related-documents"

async function fetchBoundedPages<T>(
    path: string,
    query: Record<string, unknown>,
    keyOf: (item: T) => string,
    maxPages = 20,
): Promise<{ items: T[]; total: number }> {
    const items = new Map<string, T>()
    let total = 0
    for (let page = 1; page <= maxPages; page += 1) {
        const result = await apiGet<Page<T>>(path, {
            ...query,
            page,
            page_size: LIST_PAGE_SIZE,
        })
        total = result.total
        for (const item of result.items) {
            const key = keyOf(item)
            if (key) items.set(key, item)
        }
        if (
            result.items.length < LIST_PAGE_SIZE ||
            page * LIST_PAGE_SIZE >= result.total
        ) {
            break
        }
    }
    return { items: [...items.values()], total }
}

export async function fetchSupplierAccounts(
    query: SupplierAccountsQuery,
): Promise<SupplierAccountsListView> {
    const invoicePartyId = query.supplierId
        ? await fetchSupplierPartyId(query.supplierId)
        : undefined
    const [payPage, paymentPage, invPage] = await Promise.all([
        fetchBoundedPages<BackendPayableAccount>(
            "/admin/payable-accounts",
            {
                q: query.q?.trim() || undefined,
                supplier_id: query.supplierId,
                source_type: query.purchaseOrderId
                    ? "purchase_order"
                    : mapBackendSourceType(query.sourceType),
                source_document_id: query.purchaseOrderId,
                status: mapBackendPayableStatus(query.status),
                sort_by: "created_at",
                sort_dir: "desc",
            },
            (item) => item.id,
        ),
        fetchBoundedPages<ScopedSupplierPaymentWire>(
            "/admin/supplier-payments",
            {
                supplier_id: query.supplierId,
                q: query.q?.trim() || undefined,
                sort_by: "paid_at",
                sort_dir: "desc",
            },
            (item) => item.id,
        ),
        fetchBoundedPages<BackendInvoice>(
            "/admin/invoices",
            {
                invoice_direction: "purchase",
                party_id: invoicePartyId,
                q: query.q?.trim() || undefined,
                sort_by: "invoice_date",
                sort_dir: "desc",
            },
            (item) => item.id,
        ),
    ])

    const payables = await hydratePayableSupplierNames(
        (payPage.items ?? []).map(projectPayable),
    )
    let payments = (paymentPage.items ?? []).map(projectPayment)
    let invoices = (invPage.items ?? [])
        .filter(
            (i) => i.invoice_direction === "purchase" || !i.invoice_direction,
        )
        .map(projectInvoice)
    payments = await hydratePaymentSupplierNames(payments)
    invoices = await hydrateInvoicePartyNames(invoices)
    invoices = attachPayableSourceToInvoices(invoices, payables)

    const unallocated: UnallocatedRow[] = [
        ...payments
            .filter(
                (
                    p,
                ): p is PaymentRow & {
                    amount: string
                    unallocatedAmount: string
                } =>
                    p.status === "POSTED" &&
                    p.amount !== null &&
                    p.unallocatedAmount !== null &&
                    p.unallocatedAmount !== "0" &&
                    p.unallocatedAmount !== "0.00",
            )
            .map((p) => ({
                id: p.paymentId,
                track: "payment" as const,
                trackLabel: "付款",
                documentNo: p.paymentNo,
                supplierId: p.supplierId,
                supplierName: p.supplierName,
                amount: p.amount,
                unallocatedAmount: p.unallocatedAmount,
                occurredAt: p.paidAt,
                statusLabel: p.statusLabel,
                statusTone: p.statusTone,
            })),
        ...invoices
            .filter(
                (i) =>
                    i.invoiceKind === "BLUE" &&
                    i.unallocatedAmount &&
                    i.unallocatedAmount !== "0" &&
                    i.unallocatedAmount !== "0.00",
            )
            .map((i) => ({
                id: i.invoiceId,
                track: "purchase_invoice" as const,
                trackLabel: "进项发票",
                documentNo: i.invoiceNo,
                supplierId: i.supplierId,
                supplierName: i.supplierName,
                amount: i.grossAmount,
                unallocatedAmount: i.unallocatedAmount,
                occurredAt: i.invoiceDate,
                statusLabel: i.statusLabel,
                statusTone: i.statusTone,
            })),
    ]

    let total = 0
    if (query.view === "payable") total = payPage.total ?? payables.length
    else if (query.view === "payment")
        total = paymentPage.total ?? payments.length
    else if (query.view === "purchase_invoice")
        total = invPage.total ?? invoices.length
    else total = unallocated.length

    const supplierMap = new Map<
        string,
        {
            supplierId: string
            supplierName: string
            openPayableTotal: string
            unallocatedPaymentTotal: string
            unallocatedInvoiceTotal: string
        }
    >()
    for (const p of payables) {
        if (!supplierMap.has(p.supplierId)) {
            supplierMap.set(p.supplierId, {
                supplierId: p.supplierId,
                supplierName: p.supplierName,
                openPayableTotal: "0.00",
                unallocatedPaymentTotal: "0.00",
                unallocatedInvoiceTotal: "0.00",
            })
        }
    }
    for (const payment of payments) {
        if (payment.supplierId && !supplierMap.has(payment.supplierId)) {
            supplierMap.set(payment.supplierId, {
                supplierId: payment.supplierId,
                supplierName: payment.supplierName,
                openPayableTotal: "0.00",
                unallocatedPaymentTotal: "0.00",
                unallocatedInvoiceTotal: "0.00",
            })
        }
    }
    for (const invoice of invoices) {
        if (invoice.supplierId && !supplierMap.has(invoice.supplierId)) {
            supplierMap.set(invoice.supplierId, {
                supplierId: invoice.supplierId,
                supplierName: invoice.supplierName,
                openPayableTotal: "0.00",
                unallocatedPaymentTotal: "0.00",
                unallocatedInvoiceTotal: "0.00",
            })
        }
    }

    const openPayableAmounts: string[] = []
    const overduePayableAmounts: string[] = []
    let prepayGateBlockedCount = 0
    let payableAmountsRestricted = false
    for (const payable of payables) {
        if (payable.openTotal == null) {
            payableAmountsRestricted = true
        } else {
            openPayableAmounts.push(payable.openTotal)
            if (payable.dueState === "overdue") {
                overduePayableAmounts.push(payable.openTotal)
            }
        }
        const gateBlocked =
            payable.paymentGateSummary?.state === "BLOCKED" ||
            (Boolean(payable.paymentGuidance?.prepayGate) &&
                payable.paymentGuidance?.prepaymentGap != null &&
                compareDecimal(payable.paymentGuidance.prepaymentGap, "0", 2) >
                    0)
        if (gateBlocked) prepayGateBlockedCount += 1
    }

    const unallocatedPaymentAmounts: string[] = []
    for (const payment of payments) {
        if (payment.status === "POSTED" && payment.unallocatedAmount != null) {
            unallocatedPaymentAmounts.push(payment.unallocatedAmount)
        }
    }

    const unallocatedInvoiceAmounts: string[] = []
    for (const invoice of invoices) {
        if (invoice.invoiceKind === "BLUE" && invoice.unallocatedAmount) {
            unallocatedInvoiceAmounts.push(invoice.unallocatedAmount)
        }
    }

    const sumMoney = (values: readonly string[]) =>
        values.length > 0
            ? sumFixed(values, {
                  maxScale: 2,
                  outputScale: 2,
                  allowNegative: true,
              })
            : "0.00"
    const openPayableTotal = payableAmountsRestricted
        ? null
        : sumMoney(openPayableAmounts)
    const overduePayableTotal = payableAmountsRestricted
        ? null
        : sumMoney(overduePayableAmounts)
    const unallocatedPaymentTotal = sumMoney(unallocatedPaymentAmounts)
    const unallocatedInvoiceTotal = sumMoney(unallocatedInvoiceAmounts)

    const hasFilters = Boolean(
        query.q?.trim() ||
        query.supplierId ||
        query.sourceType ||
        query.status ||
        query.due ||
        query.purchaseOrderId,
    )

    return {
        view: query.view,
        metrics: {
            openPayableTotal,
            overduePayableTotal,
            unallocatedPaymentTotal,
            unallocatedInvoiceTotal,
            prepayGateBlockedCount,
        },
        payables,
        payments,
        invoices,
        unallocated,
        suppliers: [...supplierMap.values()],
        total,
        filterSummary: filterSummary(query),
        permissionVersion: "pv-w12-http-1",
        dataWatermark: `wm-w12-${payPage.total ?? 0}-${paymentPage.total ?? 0}`,
        queriedAt: new Date().toISOString(),
        moduleAllowed: true,
        hasDataScope: true,
        canRegisterPayment: true,
        canRegisterInvoice: true,
        canExport: true,
        emptyReason:
            total === 0
                ? hasFilters
                    ? "FILTER_NO_RESULT"
                    : "NO_DATA"
                : undefined,
        // 应付优先级策略后端缺口
        payablePriorityPolicy: {
            state: "MISSING",
            mixedAutoAllocationAllowed: false,
            blockerMessage: "请手动填写核销金额",
        },
        allowFullBankReveal: false,
    }
}

/** 按主键读取进项原票，避免红票跳转受当前分页或筛选限制。 */
export async function fetchSupplierInvoice(
    invoiceId: string,
): Promise<PurchaseInvoiceRow> {
    const seed = await apiGet<BackendInvoice>(
        `/admin/invoices/${encodeURIComponent(invoiceId)}`,
    )
    if (seed.invoice_direction !== "purchase")
        throw new Error("该单据不是进项发票")
    const [invoice] = await hydrateInvoicePartyNames([projectInvoice(seed)])
    return invoice!
}

export async function fetchPayableDetail(
    payableAccountId: string,
): Promise<PayableDetailView | null> {
    const a = await nullIfNotFound(() =>
        apiGet<BackendPayableAccount>(
            `/admin/payable-accounts/${encodeURIComponent(payableAccountId)}`,
        ),
    )
    if (!a) return null
    const payable = projectPayable(a)
    const allocPage = await apiGet<Page<BackendPurchaseInvoiceAllocation>>(
        "/admin/purchase-invoice-allocations",
        {
            payable_account_id: payableAccountId,
            page: 1,
            page_size: LIST_PAGE_SIZE,
        },
    )
    const invoiceAllocs: PayableDetailView["invoiceAllocations"] = (
        allocPage.items ?? []
    ).map((row) => ({
        allocationId: row.id,
        action: row.allocation_action === "reverse" ? "REVERSE" : "APPLY",
        payableAccountId: row.payable_account_id,
        sourceType: payable.sourceType,
        sourceDocumentNo: payable.sourceDocumentNo,
        amountGross: row.allocated_gross_amount,
        occurredAt: "",
        reverseOfAllocationId: row.reverses_allocation_id ?? undefined,
    }))

    return {
        payable,
        entries: (a.entries ?? []).map((e) => ({
            entryId: e.id,
            entryTypeLabel: payableEntryTypeLabel(e.entry_type),
            direction: e.direction,
            amount: e.amount,
            sourceLabel: businessLabelOrPlaceholder(
                e.source_document_no,
                e.source_document_id,
                missingSourceDocumentNo(payable.sourceType),
            ),
            dueDate: e.due_date,
            occurredAt: instantToIso(e.posted_at),
        })),
        paymentAllocations: (a.payment_allocations ?? []).map(
            projectPaymentAllocation,
        ),
        invoiceAllocations: invoiceAllocs,
        dataWatermark: `wm-pa-${a.version}`,
        queriedAt: new Date().toISOString(),
    }
}

/** 付款任务内揭示收款账号所需的冻结身份。 */
export type RevealPaymentRecipientInput = Readonly<{
    payableAccountId: string
    workItemId: string
    expectedTaskVersion: string
    expectedBankAccountId: string
    expectedBankAccountVersion: number
}>

/**
 * 在当前付款任务责任校验后读取完整收款账号。
 *
 * 后端同时校验任务版本、当前负责人和页面所见账户身份，并记录敏感数据审计。
 */
export async function revealPaymentRecipient(
    input: RevealPaymentRecipientInput,
): Promise<string> {
    const result = await apiPost<{
        bank_account_id: string
        account_number: string
    }>(
        `/admin/payable-accounts/${encodeURIComponent(input.payableAccountId)}/payment-recipient/reveal`,
        {
            work_item_id: input.workItemId,
            expected_task_version: input.expectedTaskVersion,
            expected_bank_account_id: input.expectedBankAccountId,
            expected_bank_account_version: input.expectedBankAccountVersion,
        },
        { cache: "no-store" },
    )
    if (result.bank_account_id !== input.expectedBankAccountId) {
        throw new Error("收款账户已变化，请刷新付款任务后重新核对")
    }
    return result.account_number
}

/**
 * 读取供应商付款详情。缺失时返回 null。
 *
 * @param paymentId 付款主键。
 */
export async function fetchSupplierPayment(
    paymentId: string,
): Promise<PaymentRow | null> {
    return nullIfNotFound(async () => {
        const payment = await apiGet<FundsScopedPaymentResultWire>(
            `/admin/supplier-payments/${encodeURIComponent(paymentId)}`,
        )
        return projectPayment(payment)
    })
}

export async function fetchAllocationSession(input: {
    track: AllocationTrack
    supplierId: string
    draftSessionId?: string
    purchaseOrderId?: string
    returnTo?: string
    fromWorkspace?: string
    existingInvoiceId?: string
    preselectPayableAccountId?: string
}): Promise<AllocationSessionView> {
    const payPage = await apiGet<Page<BackendPayableAccount>>(
        "/admin/payable-accounts",
        {
            supplier_id: input.supplierId,
            page: 1,
            page_size: LIST_PAGE_SIZE,
            sort_by: "created_at",
            sort_dir: "desc",
        },
    )
    const pool: AllocationSessionView["pool"][number][] = []
    for (const account of payPage.items ?? []) {
        if (
            account.open_total == null ||
            account.open_invoiceable_total == null
        )
            continue
        pool.push(
            await allocationPoolTarget(
                account,
                account.open_total,
                account.open_invoiceable_total,
            ),
        )
    }

    let existingAmount: string | undefined
    let existingUnallocated: string | undefined
    let existingDocumentNo: string | undefined
    if (input.existingInvoiceId) {
        const inv = await apiGet<BackendInvoice>(
            `/admin/invoices/${encodeURIComponent(input.existingInvoiceId)}`,
        )
        existingAmount = inv.gross_amount
        existingUnallocated = inv.unallocated_amount
        existingDocumentNo = inv.invoice_no
    }

    const draftSessionId = input.draftSessionId ?? nextSessionId()
    // 会话内供应商名以主数据实时解析；缺失时用业务占位，不上屏供应商 ID。
    let supplierLoadError: unknown
    const supplierOption = await fetchSupplierOption(input.supplierId).catch(
        (error: unknown) => {
            supplierLoadError = error
            return null
        },
    )
    const view: AllocationSessionView = {
        draftSessionId,
        supplierLoadError,
        track: input.track,
        supplierId: input.supplierId,
        supplierName: businessLabelOrPlaceholder(
            supplierOption?.supplierName,
            input.supplierId,
            MISSING_SUPPLIER_NAME,
        ),
        pool,
        payablePriorityPolicy: {
            state: "MISSING",
            mixedAutoAllocationAllowed: false,
            blockerMessage: "请手动填写核销金额",
        },
        preselectedPayableAccountIds: input.preselectPayableAccountId
            ? [input.preselectPayableAccountId]
            : [],
        purchaseOrderId: input.purchaseOrderId,
        returnTo: input.returnTo,
        fromWorkspace: input.fromWorkspace,
        dataWatermark: `wm-sess-${pool.length}`,
        queriedAt: new Date().toISOString(),
        existingInvoiceId: input.existingInvoiceId,
        existingAmount,
        existingUnallocated,
        existingDocumentNo,
    }
    return view
}

/**
 * 范围列表不带分录时，付款只能核销详情里的增加分录，不能把子账 id 当成 entry id。
 */
async function allocationPoolTarget(
    account: BackendPayableAccount,
    openTotal: string,
    openInvoiceableTotal: string,
) {
    let guidance = mapPaymentGuidance(account.payment_guidance)
    const listed = (account.entries ?? []).find(
        (entry) => entry.direction === "increase",
    )
    let entryId = listed?.id ?? account.entries?.[0]?.id
    let dueDate = listed?.due_date ?? account.entries?.[0]?.due_date ?? ""
    if (!entryId) {
        const detail = await fetchPayableDetail(account.id)
        const resolved = detail?.payable.primaryEntryId
        if (!detail || !resolved || resolved === account.id) {
            throw new Error("该笔应付单据暂无可核销的明细记录，无法登记付款")
        }
        entryId = resolved
        dueDate = detail.payable.dueDate || dueDate
        guidance = detail.payable.paymentGuidance ?? guidance
    }
    const sourceType = mapSourceType(account.source_type)
    return {
        payableAccountId: account.id,
        primaryEntryId: entryId,
        entryLockVersion: account.version,
        accountLockVersion: account.version,
        sourceType,
        sourceTypeLabel: SOURCE_TYPE_LABEL[sourceType],
        sourceDocumentNo: businessLabelOrPlaceholder(
            account.source_document_no,
            account.source_document_id,
            missingSourceDocumentNo(sourceType),
        ),
        sourceDocumentId: account.source_document_id,
        openTotal,
        paymentGuidance: guidance,
        openInvoiceableTotal,
        dueDate,
        dueStateLabel: payableDue(dueDate, mapPayableStatus(account.status))
            .dueStateLabel,
        statusLabel: PAYABLE_STATUS_LABEL[mapPayableStatus(account.status)],
    }
}

/**
 * 名称仍是占位时按主数据补全。没有缺口或全部补全失败时返回原数组。
 */
async function fillMissingSupplierNames<
    T extends { supplierId: string; supplierName: string },
>(
    rows: T[],
    loadName: (id: string) => Promise<string | null | undefined>,
): Promise<T[]> {
    const missingIds = [
        ...new Set(
            rows
                .filter((row) => row.supplierName === MISSING_SUPPLIER_NAME)
                .map((row) => row.supplierId)
                .filter(Boolean),
        ),
    ]
    if (missingIds.length === 0) return rows
    const resolved = new Map<string, string>()
    await Promise.all(
        missingIds.map(async (id) => {
            const name = businessLabelOrPlaceholder(
                await loadName(id),
                id,
                MISSING_SUPPLIER_NAME,
            )
            if (name !== MISSING_SUPPLIER_NAME) resolved.set(id, name)
        }),
    )
    if (resolved.size === 0) return rows
    return rows.map((row) => {
        const supplierName = resolved.get(row.supplierId)
        return supplierName ? { ...row, supplierName } : row
    })
}

/** 应付列表若仍缺供应商名称，则按供应商主数据补全；失败时保留业务占位。 */
async function hydratePayableSupplierNames(
    payables: PayableRow[],
): Promise<PayableRow[]> {
    return fillMissingSupplierNames(payables, async (supplierId) => {
        const option = await fetchSupplierOption(supplierId)
        return option?.supplierName
    })
}

/** 付款列表若仍缺供应商名称，则按供应商主数据补全；失败时保留业务占位。 */
async function hydratePaymentSupplierNames(
    payments: PaymentRow[],
): Promise<PaymentRow[]> {
    return fillMissingSupplierNames(payments, async (supplierId) => {
        const option = await fetchSupplierOption(supplierId)
        return option?.supplierName
    })
}

/** 进项发票往来主体按主体主数据补全名称；失败时保留业务占位。 */
async function hydrateInvoicePartyNames(
    invoices: PurchaseInvoiceRow[],
): Promise<PurchaseInvoiceRow[]> {
    return fillMissingSupplierNames(invoices, async (partyId) => {
        const option = await fetchPartyOption(partyId)
        return option?.displayName
    })
}

/**
 * 用本页已加载的应付台账补全进项票核销来源单号与跳转。
 *
 * @param invoices 进项发票行。
 * @param payables 应付台账行。
 */
function attachPayableSourceToInvoices(
    invoices: PurchaseInvoiceRow[],
    payables: readonly PayableRow[],
): PurchaseInvoiceRow[] {
    if (invoices.length === 0 || payables.length === 0) return invoices
    const byId = new Map(
        payables.map((payable) => [payable.payableAccountId, payable]),
    )
    return invoices.map((invoice) => ({
        ...invoice,
        allocations: invoice.allocations.map((allocation) => {
            const payable = byId.get(allocation.payableAccountId)
            if (!payable) return allocation
            return {
                ...allocation,
                sourceType: payable.sourceType,
                sourceDocumentNo: payable.sourceDocumentNo,
                sourceHref: payable.sourceHref,
                payableHref: payablePreviewHref(payable.payableAccountId),
            }
        }),
    }))
}

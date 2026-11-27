/** W11 客户往来 · 客户端契约类型 */

import type { DocumentApprovalView } from "@/features/approval-workflow/types"

export type CustomerAccountsView =
    | "receivable"
    | "receipt"
    | "sales_invoice"
    | "unallocated"

export type DueFilter = "not_due" | "due_today" | "overdue" | "all"

/** 应收台账状态筛选；"all" 只存在于草稿，写 URL 时转为参数缺省。 */
export type ReceivableStatusFilter =
    | "all"
    | "open"
    | "partial"
    | "settled"
    | "over_settled"

/** 可被单独移除的已生效条件（含深链来源锁定）。 */
export type CustomerReceivablesFilterKey =
    | "q"
    | "counterpartyId"
    | "customerId"
    | "due"
    | "status"
    | "salesOrderId"
    | "receivableAccountId"

export type AllocationMode = "receipt" | "invoice"

export type CustomerAccountsQuery = {
    view: CustomerAccountsView
    /** 服务端分页页码（1 起）。 */
    page: number
    /** 服务端分页大小。 */
    pageSize: number
    counterpartyPartyId?: string
    customerId?: string
    q?: string
    status?: string
    due?: DueFilter
    /** 列表预览焦点 */
    focusId?: string
    /** 来源销售单（W05 链入） */
    salesOrderId?: string
    receivableAccountId?: string
    /** 返回上下文 */
    returnTo?: string
    from?: string
}

export type AllowedAction =
    | "REGISTER_RECEIPT"
    | "REGISTER_INVOICE"
    | "CONTINUE_ALLOCATE"
    | "REVERSE_RECEIPT"
    | "REFUND"
    | "ISSUE_RED_INVOICE"
    | "EXPORT"
    | "VIEW_DETAIL"

type ActionBlocker = Readonly<{
    action: AllowedAction | string
    code: string
    message: string
}>

type StatusTone = "success" | "destructive" | "warning" | "info" | "neutral"

type CounterpartyOption = Readonly<{
    counterpartyPartyId: string
    counterpartyPartyName: string
    customerId: string
    customerName: string
}>

export type ReceivableEntry = Readonly<{
    entryId: string
    entryType: string
    direction: "increase" | "decrease"
    amountGross: string
    dueDate: string
    sourceLabel: string
    postedAt: string
    offsetOfEntryId?: string
}>

export type AllocationLine = Readonly<{
    allocationId: string
    action: "APPLY" | "REVERSE"
    amountGross: string
    targetLabel: string
    targetId: string
    occurredAt: string
    reverseOfAllocationId?: string
    isPosted: true
}>

export type ReceivableAccountRow = Readonly<{
    accountId: string
    accountSeq: number
    counterpartyPartyId: string
    counterpartyPartyName: string
    customerId: string
    customerName: string
    salesOrderId: string
    salesOrderNo: string
    businessType: "card" | "physical_service" | "unknown"
    businessTypeLabel: string
    grossTotal: string | null
    settledTotal: string | null
    openTotal: string | null
    overSettledTotal: string | null
    invoicedTotal: string | null
    openInvoiceableTotal: string | null
    overInvoicedTotal: string | null
    permissionLimited: boolean
    dueDate: string
    dueState: "not_due" | "due_today" | "overdue" | "unknown"
    dueStateLabel: string
    status: Exclude<ReceivableStatusFilter, "all">
    statusLabel: string
    statusTone: StatusTone
    baselineVersion: number
    entries: readonly ReceivableEntry[]
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
}>

export type ReceiptRow = Readonly<{
    receiptId: string
    receiptNo: string
    counterpartyPartyId: string
    counterpartyPartyName: string
    customerId: string
    customerName: string
    receivedAt: string
    amount: string
    bankReferenceMasked: string
    bankReferenceRestricted?: boolean
    allocatedTotal: string
    unallocatedAmount: string
    status: "draft" | "rejected" | "in_approval" | "posted" | "reversed"
    statusLabel: string
    statusTone: StatusTone
    baselineVersion: number
    pendingAllocations?: readonly Pick<
        AllocationLine,
        "targetId" | "amountGross"
    >[]
    allocations: readonly AllocationLine[]
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
    isPosted: boolean
    canEdit: false
    canDelete: false
    approval?: DocumentApprovalView
}>

/** CustomerRefund 为 PROCESS_REQUIRED：行投影携带只读审批区。 */
export type CustomerRefundRow = Readonly<{
    refundId: string
    refundNo: string
    customerId: string
    salesReturnCaseId?: string
    salesReturnNo?: string
    salesOrderId?: string
    originalReceiptId?: string
    originalReceivableEntryId?: string
    reasonText: string
    amount: string
    occurredAt: string
    status: "draft" | "rejected" | "in_approval" | "posted" | "reversed"
    statusLabel: string
    statusTone: StatusTone
    baselineVersion: number
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
    approval?: DocumentApprovalView
}>

/** ReceiptReversal 为 PROCESS_REQUIRED：行投影携带只读审批区。 */
export type ReceiptReversalRow = Readonly<{
    reversalId: string
    reversalNo: string
    originalReceiptId: string
    reasonText: string
    amount: string
    occurredAt: string
    status: "draft" | "rejected" | "in_approval" | "posted" | "reversed"
    statusLabel: string
    statusTone: StatusTone
    baselineVersion: number
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
    approval?: DocumentApprovalView
}>

/** Invoice 为 NO_APPROVAL：行投影不得携带审批区。 */
export type SalesInvoiceRow = Readonly<{
    invoiceId: string
    invoiceCode?: string
    invoiceNo: string
    invoiceKind: "blue" | "red"
    invoiceKindLabel: string
    counterpartyPartyId: string
    counterpartyPartyName: string
    customerId: string
    customerName: string
    invoiceDate: string
    grossAmount: string
    netAmount: string | null
    taxAmount: string | null
    roundingAdjustmentAmount?: string
    roundingAdjustmentReason?: string
    allocatedTotal: string
    unallocatedAmount: string
    status: "draft" | "registered" | "reversed"
    statusLabel: string
    statusTone: StatusTone
    originalInvoiceId?: string
    baselineVersion: number
    allocations: readonly AllocationLine[]
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
    isPosted: boolean
    canEdit: false
    canDelete: false
}>

type CustomerAccountsMetrics = Readonly<{
    openReceivableTotal: string | null
    overdueReceivableTotal: string | null
    unallocatedReceiptTotal: string | null
    unallocatedInvoiceTotal: string | null
}>

type UnallocatedSections = Readonly<{
    receipts: readonly ReceiptRow[]
    invoices: readonly SalesInvoiceRow[]
    /** 两类余额不可相加 — 服务端仅分别返回 */
    note: string
}>

export type CustomerAccountsListView = Readonly<{
    view: CustomerAccountsView
    metrics: CustomerAccountsMetrics
    receivables: readonly ReceivableAccountRow[]
    receipts: readonly ReceiptRow[]
    invoices: readonly SalesInvoiceRow[]
    unallocated: UnallocatedSections
    counterparties: readonly CounterpartyOption[]
    total: number
    filterSummary: string
    permissionVersion: string
    dataWatermark: string
    queriedAt: string
    hasDataScope: boolean
    moduleAllowed: boolean
    canRegister: boolean
    canExport: boolean
    emptyReason?:
        | "NO_DATA"
        | "FILTER_NO_RESULT"
        | "NO_DATA_SCOPE"
        | "PERMISSION_REVOKED"
    /** 服务端提交策略：是否允许保留未分配余额 */
    submitPolicy: {
        allowUnallocatedRemainder: boolean
        label: string
    }
}>

export type CustomerAccountsDetailKind =
    | "receivable"
    | "receipt"
    | "invoice"
    | "refund"
    | "reversal"

export type CustomerAccountsDetailView = Readonly<{
    kind: CustomerAccountsDetailKind
    receivable?: ReceivableAccountRow
    receipt?: ReceiptRow
    invoice?: SalesInvoiceRow
    refund?: CustomerRefundRow
    reversal?: ReceiptReversalRow
    queriedAt: string
}>

export type AllocationTarget = Readonly<{
    targetId: string
    targetKind: "receivable_entry" | "receivable_account"
    label: string
    salesOrderId: string
    salesOrderNo: string
    openAmount: string
    /** 应收对应的销售修订及经营客户，供选择时核对来源。 */
    salesOrderRevisionId?: string
    customerName?: string
    dueDate?: string
    counterpartyPartyId: string
    baselineVersion: number
}>

export type AllocationDraftLine = {
    lineKey: string
    targetId: string
    targetKind: "receivable_entry" | "receivable_account"
    label: string
    salesOrderNo: string
    openAmount: string
    /** 用户输入，拟分配 */
    amount: string
    baselineVersion: number
}

export type AllocationSessionView = Readonly<{
    ownerId?: string
    serverStatus?: string
    recoveryPending?: "save" | "post"
    draftSessionId: string
    mode: AllocationMode
    counterpartyPartyId: string
    counterpartyPartyName: string
    customerId: string
    customerName: string
    status: "draft" | "posted"
    /** 已有回款/发票（继续核销） */
    existingFactId?: string
    existingFactNo?: string
    /** 已创建回款草稿的乐观锁版本。 */
    existingFactVersion?: number
    /** 原回款的可选客户身份，保留 null，禁止用展示归属补写原单。 */
    receiptCustomerId?: string | null
    /** 回款创建后的只读审批绑定；发票不展示。 */
    approval?: DocumentApprovalView
    /** 记录表单草稿 */
    fact: {
        receivedAt?: string
        amount?: string
        bankReference?: string
        /** 本次新增凭证；文件名用于未保存文件提示，文件内容不写入会话 JSON。 */
        receiptFiles?: readonly File[]
        receiptFileNames?: readonly string[]
        invoiceCode?: string
        invoiceNo?: string
        invoiceDate?: string
        grossAmount?: string
        netAmount?: string
        taxAmount?: string
        /** 本次登记同时上传的图片或 PDF；仅保存在当前草稿与提交快照中。 */
        invoiceFiles?: readonly File[]
        invoiceKind?: "blue" | "red"
        originalInvoiceId?: string
    }
    pool: readonly AllocationTarget[]
    allocations: readonly AllocationDraftLine[]
    /** 服务端返回的未分配（基于已保存草稿拟值，非正式） */
    proposedAllocatedTotal: string
    proposedUnallocated: string
    factAmount: string
    submitPolicy: {
        allowUnallocatedRemainder: boolean
        label: string
    }
    returnContext?: {
        returnTo?: string
        from?: string
        salesOrderId?: string
        receivableAccountId?: string
    }
    leaseValid: boolean
    editVersion: number
    savedAt?: string
    note: string
}>

export type SaveAllocationDraftInput = {
    draftSessionId: string
    fact: AllocationSessionView["fact"]
    allocations: readonly AllocationDraftLine[]
    editVersion: number
}

export type PostAllocationInput = {
    resubmissionReason?: string
    workItemId?: string
    expectedTaskVersion?: string
    draftSessionId: string
    editVersion: number
    idempotencyKey: string
    fact: AllocationSessionView["fact"]
    allocations: readonly AllocationDraftLine[]
}

export type PostAllocationResult =
    | {
          status: "succeeded"
          mode: AllocationMode
          factId: string
          factNo: string
          allocatedTotal: string
          unallocatedAmount: string
          operationId: string
          watermark: string
          returnTo?: string
          approval?: DocumentApprovalView
          subjectStatus?: string
      }
    | {
          status: "failed"
          code: string
          message: string
          /** 并发时刷新后的开放余额提示 */
          refreshedTargets?: readonly {
              targetId: string
              openAmount: string
          }[]
          existingInvoiceId?: string
          existingInvoiceNo?: string
      }
    | {
          status: "unknown"
          message: string
          idempotencyKey: string
          operationId: string
      }

export type ReverseFactInput = {
    kind: "receipt_reverse" | "refund" | "red_invoice"
    sourceFactId: string
    amount?: string
    reason: string
    invoiceNo?: string
    receivableAccountId?: string
    salesReturnCaseId?: string
    files?: readonly File[]
    idempotencyKey: string
}

export type ReverseFactResult =
    | {
          status: "succeeded"
          reverseFactId: string
          reverseFactNo: string
          operationId: string
          message: string
          approval?: DocumentApprovalView
          subjectStatus?: string
      }
    | {
          status: "failed"
          code: string
          message: string
      }
    | {
          status: "unknown"
          message: string
          idempotencyKey: string
      }

export type CreateSessionInput = {
    mode: AllocationMode
    counterpartyPartyId: string
    counterpartyPartyName?: string
    customerId?: string
    customerName?: string
    existingFactId?: string
    salesOrderId?: string
    receivableAccountId?: string
    returnTo?: string
    from?: string
}

export const VIEW_LABEL: Record<CustomerAccountsView, string> = {
    receivable: "应收台账",
    receipt: "回款",
    sales_invoice: "销项发票",
    unallocated: "待核销",
}

export const DUE_LABEL: Record<DueFilter, string> = {
    all: "全部到期",
    not_due: "未到期",
    due_today: "今日到期",
    overdue: "已逾期",
}

export const RECEIVABLE_STATUS_LABEL: Record<
    Exclude<ReceivableStatusFilter, "all">,
    string
> = {
    open: "未结",
    partial: "部分结清",
    settled: "已结清",
    over_settled: "超收待退",
}

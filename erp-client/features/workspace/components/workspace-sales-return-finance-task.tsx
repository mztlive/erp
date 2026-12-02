"use client"

import {
    useCallback,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
    type ReactNode,
} from "react"
import Link from "next/link"
import { useQuery, useQueryClient } from "@tanstack/react-query"
import {
    ArrowUpRightIcon,
    CheckCircle2Icon,
    FileTextIcon,
    PanelRightCloseIcon,
    TriangleAlertIcon,
    XIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    DecisionKpiBar,
    DetailWorkspaceMeta,
    MoneyValue,
    PaperDocumentViewport,
    QuantityValue,
    TableEmptyCell,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceProcessingPane,
    WorkspaceTaskFooter,
    useWorkspaceInspectorMode,
} from "@/components/business"
import { Button, buttonVariants } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { useAccountProfileQuery } from "@/features/auth/queries"
import {
    loadCustomerRefundsBySalesOrder,
    loadReceipts,
    loadReceivables,
    loadSalesInvoices,
} from "@/features/customer-receivables/api/loaders"
import {
    projectCustomerRefund,
    projectInvoice,
    projectReceipt,
} from "@/features/customer-receivables/api/mappers"
import { customerReceivableKeys } from "@/features/customer-receivables/hooks/queries"
import type {
    CustomerRefundRow,
    ReceiptRow,
    SalesInvoiceRow,
} from "@/features/customer-receivables/types"
import { collectOrderPages } from "@/features/sales-orders/api/sales-order-finance"
import type { SalesReturnLineRow } from "@/features/sales-orders/api/sales-return-cases"
import { SalesOrderPaperDocument } from "@/features/sales-orders/components/sales-order-paper-dialog"
import { SalesOrderPaperPreviewDialog } from "@/features/sales-orders/components/sales-order-paper-preview-dialog"
import { useSalesOrderDetailQuery } from "@/features/sales-orders/hooks/queries"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    useWorkItemDetailQuery,
    workItemKeys,
} from "@/features/work-items/queries"
import { getErrorMessage } from "@/lib/api"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    clampZeroFixed,
    compareDecimal,
    divideFixed,
    minFixed,
    multiplyFixed,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { cn } from "@/lib/utils"
import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"
import { subscribeWorkspaceHotkeyAction } from "@/lib/workspace-hotkeys"
import type { WorkspaceWorkItem } from "../types"
import {
    ReturnFinanceAmounts,
    ReturnFinanceTable,
    type ReturnFinanceTableHandle,
    type ReturnFinanceTableRow,
} from "./return-finance-summary"
import {
    SalesReturnRedInvoiceDialog,
    type SalesReturnSubmitFeedback,
} from "./sales-return-red-invoice-dialog"
import { SalesReturnRefundDialog } from "./sales-return-refund-dialog"
import { WorkspaceReturnEvidence } from "./workspace-return-evidence"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

type SalesReturnFinanceMode = "customer_refund" | "red_invoice"

const moneyScale = { maxScale: 2, outputScale: 2 }

function positive(amount: string | null) {
    return amount !== null && compareDecimal(amount, "0", 2) > 0
}

function FinanceMoney({
    value,
    inheritColor,
}: {
    value: string | null
    inheritColor?: boolean
}) {
    return (
        <MoneyValue
            value={value}
            display="exact"
            inheritColor={inheritColor}
            className="max-w-full [&_[data-slot=money-value-number]]:wrap-anywhere [&_[data-slot=money-value-number]]:whitespace-normal"
        />
    )
}

function TaskSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取销售售后款票资料…</span>
            <div className="grid grid-cols-1 gap-3 @sm/document:grid-cols-4">
                <Skeleton className="h-20 w-full rounded-lg" />
                <Skeleton className="h-20 w-full rounded-lg" />
                <Skeleton className="h-20 w-full rounded-lg" />
                <Skeleton className="h-20 w-full rounded-lg" />
            </div>
            <div className="grid grid-cols-1 gap-4 @sm/document:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-32 w-full rounded-md" />
        </div>
    )
}

function SalesReturnFinanceNotice({
    tone,
    title,
    detail,
    action,
}: {
    tone: "warning" | "destructive" | "success"
    title: string
    detail: string
    action?: ReactNode
}) {
    const toneClass =
        tone === "destructive"
            ? "border-l-destructive bg-destructive-soft text-destructive-soft-foreground"
            : tone === "success"
              ? "border-l-success bg-success-soft text-success-soft-foreground"
              : "border-l-warning bg-warning-soft text-warning-soft-foreground"
    const Icon = tone === "success" ? CheckCircle2Icon : TriangleAlertIcon

    return (
        <div
            role={tone === "destructive" ? "alert" : "status"}
            className={cn(
                "flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5 rounded-r-md border-l-2 px-3 py-2 text-xs",
                toneClass,
            )}
        >
            <div className="flex min-w-0 flex-1 items-start gap-2 wrap-anywhere">
                <Icon aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
                <div className="min-w-0 flex-1">
                    <p className="font-semibold">{title}</p>
                    <p>{detail}</p>
                </div>
            </div>
            {action}
        </div>
    )
}

function lineUnqualifiedQty(line: SalesReturnLineRow): string | undefined {
    return (line as SalesReturnLineRow & { unqualifiedQuantity?: string })
        .unqualifiedQuantity
}

function progressMetrics(settled: string, total: string) {
    const safeSettled = clampZeroFixed(settled, moneyScale)
    if (!positive(total)) {
        return { safeSettled, fill: "0", fillPercent: "0" }
    }
    const capped = minFixed(safeSettled, total, moneyScale)
    const fill = multiplyFixed(
        divideFixed(capped, total, {
            numeratorMaxScale: 2,
            denominatorMaxScale: 2,
            outputScale: 5,
        }),
        "100",
        { leftMaxScale: 5, rightMaxScale: 0, outputScale: 3 },
    )
    const fillPercent = multiplyFixed(
        divideFixed(capped, total, {
            numeratorMaxScale: 2,
            denominatorMaxScale: 2,
            outputScale: 4,
        }),
        "100",
        { leftMaxScale: 4, rightMaxScale: 0, outputScale: 0 },
    )
    return { safeSettled, fill, fillPercent }
}

function computeInvoiceSources(
    invoices: ReadonlyArray<{ row: SalesInvoiceRow; createdAt: number }>,
    orderAccountIds: Set<string> | null,
) {
    const reversedByAllocation = new Map<string, string[]>()
    for (const { row } of invoices) {
        for (const line of row.allocations) {
            if (line.action !== "REVERSE" || !line.reverseOfAllocationId)
                continue
            const list = reversedByAllocation.get(line.reverseOfAllocationId)
            if (list) list.push(line.amountGross)
            else
                reversedByAllocation.set(line.reverseOfAllocationId, [
                    line.amountGross,
                ])
        }
    }

    return invoices.flatMap(({ row }) => {
        if (row.invoiceKind !== "blue") return []
        const lines = row.allocations.filter(
            (line) =>
                line.action === "APPLY" &&
                (orderAccountIds === null ||
                    orderAccountIds.has(line.targetId)),
        )
        if (lines.length === 0) return []
        const applied = sumFixed(
            lines.map((line) => line.amountGross),
            moneyScale,
        )
        const reversed = lines.flatMap(
            (line) => reversedByAllocation.get(line.allocationId) ?? [],
        )
        const reversedAmount = sumFixed(reversed, moneyScale)
        const remaining =
            row.status === "reversed"
                ? "0.00"
                : clampZeroFixed(
                      subtractFixed(applied, reversedAmount, moneyScale),
                      moneyScale,
                  )
        const uniqueTargets = [...new Set(lines.map((line) => line.targetId))]
        return [
            {
                row,
                applied,
                remaining,
                receivableAccountId:
                    uniqueTargets.length === 1 ? uniqueTargets[0] : undefined,
            },
        ]
    })
}

function computeRedInvoiceRecords(
    invoices: ReadonlyArray<{ row: SalesInvoiceRow; createdAt: number }>,
    orderAccountIds: Set<string> | null,
) {
    return invoices.flatMap(({ row, createdAt }) => {
        if (row.invoiceKind !== "red") return []
        const reverseLines = row.allocations.filter(
            (line) => line.action === "REVERSE",
        )
        const matchingLines = reverseLines.filter(
            (line) =>
                orderAccountIds === null || orderAccountIds.has(line.targetId),
        )
        if (
            orderAccountIds !== null &&
            reverseLines.length > 0 &&
            matchingLines.length === 0
        ) {
            return []
        }
        const amount =
            matchingLines.length > 0
                ? sumFixed(
                      matchingLines.map((line) => line.amountGross),
                      moneyScale,
                  )
                : clampZeroFixed(row.grossAmount, moneyScale)
        if (!positive(amount)) return []
        return [{ row, createdAt, amount }]
    })
}

function isRefundForSalesOrder(
    refund: CustomerRefundRow,
    salesOrderId: string,
    currentCaseId?: string,
): boolean {
    if (!refund.salesReturnCaseId) return true
    if (refund.salesOrderId) return refund.salesOrderId === salesOrderId
    return Boolean(currentCaseId && refund.salesReturnCaseId === currentCaseId)
}

function computeReceiptSources(
    receipts: readonly ReceiptRow[],
    orderEntryIds: Set<string> | null,
    allRefunds: readonly CustomerRefundRow[],
    salesOrderId: string,
    currentCaseId?: string,
) {
    const inApprovalForOrderByReceipt = new Map<string, string[]>()
    const inApprovalAllByReceipt = new Map<string, string[]>()
    const postedAllByReceipt = new Map<string, string[]>()
    for (const refund of allRefunds) {
        if (!refund.originalReceiptId) continue
        if (refund.status === "in_approval") {
            const allList = inApprovalAllByReceipt.get(refund.originalReceiptId)
            if (allList) allList.push(refund.amount)
            else
                inApprovalAllByReceipt.set(refund.originalReceiptId, [
                    refund.amount,
                ])
            if (isRefundForSalesOrder(refund, salesOrderId, currentCaseId)) {
                const orderList = inApprovalForOrderByReceipt.get(
                    refund.originalReceiptId,
                )
                if (orderList) orderList.push(refund.amount)
                else
                    inApprovalForOrderByReceipt.set(refund.originalReceiptId, [
                        refund.amount,
                    ])
            }
        } else if (refund.status === "posted") {
            const postedList = postedAllByReceipt.get(refund.originalReceiptId)
            if (postedList) postedList.push(refund.amount)
            else
                postedAllByReceipt.set(refund.originalReceiptId, [
                    refund.amount,
                ])
        }
    }

    return receipts.flatMap((row) => {
        if (row.status !== "posted") return []
        const allocatedOnOrder =
            orderEntryIds !== null
                ? clampZeroFixed(
                      sumFixed(
                          row.allocations
                              .filter((line) =>
                                  orderEntryIds.has(line.targetId),
                              )
                              .map((line) =>
                                  line.action === "REVERSE"
                                      ? `-${line.amountGross}`
                                      : line.amountGross,
                              ),
                          { ...moneyScale, allowNegative: true },
                      ),
                      moneyScale,
                  )
                : clampZeroFixed(row.allocatedTotal, moneyScale)
        if (!positive(allocatedOnOrder)) return []
        const inApprovalForOrder = sumFixed(
            inApprovalForOrderByReceipt.get(row.receiptId) ?? [],
            moneyScale,
        )
        const inApprovalAll = sumFixed(
            inApprovalAllByReceipt.get(row.receiptId) ?? [],
            moneyScale,
        )
        const postedAll = sumFixed(
            postedAllByReceipt.get(row.receiptId) ?? [],
            moneyScale,
        )
        const availableOnOrder = clampZeroFixed(
            subtractFixed(allocatedOnOrder, inApprovalForOrder, moneyScale),
            moneyScale,
        )
        const receiptCap = positive(row.amount)
            ? clampZeroFixed(
                  subtractFixed(
                      clampZeroFixed(
                          subtractFixed(row.amount, postedAll, moneyScale),
                          moneyScale,
                      ),
                      inApprovalAll,
                      moneyScale,
                  ),
                  moneyScale,
              )
            : clampZeroFixed(row.allocatedTotal, moneyScale)
        const refundable = minFixed(
            minFixed(availableOnOrder, receiptCap, moneyScale),
            clampZeroFixed(row.allocatedTotal, moneyScale),
            moneyScale,
        )
        return [{ row, allocatedOnOrder, refundable }]
    })
}

/**
 * 销售售后款票任务工作面（原型 B2：单笔核验与执行登记）：
 * - `SALES_RETURN_CUSTOMER_REFUND`（出纳核对原回款并发起客户退款审批）
 * - `SALES_RETURN_RED_INVOICE`（开票员核对已开蓝票并原地登记销项红字发票）
 */
export function WorkspaceSalesReturnFinanceTask({
    item,
    mode,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    mode: SalesReturnFinanceMode
    onTaskCompleted?: (id: string) => void
}) {
    const isRedInvoice = mode === "red_invoice"
    const title = isRedInvoice ? "销售退货红票" : "销售退货退款"
    const idPrefix = `workspace-sales-return-${mode}-${toAutomationIdSegment(item.workItemId)}`

    const queryClient = useQueryClient()
    const profile = useAccountProfileQuery()
    const permissions = profile.data?.permissions
    const canReadSalesOrder =
        profile.isSuccess && hasPermission(permissions, "sales_order:detail")
    const canReadSalesReturnCase =
        profile.isSuccess &&
        (hasPermission(permissions, "sales_return_case:detail") ||
            hasPermission(permissions, "sales_return_case:list") ||
            item.allowedActions.includes("PROCESS"))
    const canListSalesReturns =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:list")
    const canReadReceivables =
        profile.isSuccess &&
        hasPermission(permissions, "receivable_account:list")
    const canListInvoices =
        profile.isSuccess && hasPermission(permissions, "invoice:list")
    const canReverseInvoice =
        profile.isSuccess && hasPermission(permissions, "invoice:reverse")
    const canListReceipts =
        profile.isSuccess && hasPermission(permissions, "customer_receipt:list")
    const canListRefunds =
        profile.isSuccess && hasPermission(permissions, "customer_refund:list")
    const canSubmitRefund =
        profile.isSuccess &&
        hasPermission(permissions, "customer_refund:submit")

    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? caseId : "",
    )
    const orderQuery = useSalesOrderDetailQuery(
        canReadSalesOrder ? item.businessObjectId : "",
    )
    const taskQuery = useWorkItemDetailQuery(item.workItemId)
    const order = canReadSalesOrder ? orderQuery.data : undefined
    const row = salesReturn.data
    const isPostedCredit = row?.creditPostedAt != null

    const salesOrderNo = row?.salesOrderNo || order?.documentNumber || undefined
    const customerName =
        row?.customerName || order?.customerName || item.counterpartyName
    const settlementEntity = order?.settlementEntity

    const receivablesQuery = useQuery({
        staleTime: 0,
        queryKey: [
            ...customerReceivableKeys.all,
            "sales-return-task",
            item.businessObjectId,
            "receivables",
        ],
        queryFn: () =>
            collectOrderPages((page) =>
                loadReceivables({
                    view: "receivable",
                    salesOrderId: item.businessObjectId,
                    page,
                    pageSize: 100,
                }),
            ),
        enabled: canReadReceivables && Boolean(item.businessObjectId),
    })

    const invoicesQuery = useQuery({
        staleTime: 0,
        queryKey: [
            ...customerReceivableKeys.all,
            "sales-return-task",
            item.businessObjectId,
            "invoices",
        ],
        queryFn: () =>
            collectOrderPages((page) =>
                loadSalesInvoices({
                    view: "sales_invoice",
                    salesOrderId: item.businessObjectId,
                    page,
                    pageSize: 100,
                }),
            ),
        enabled:
            isRedInvoice && canListInvoices && Boolean(item.businessObjectId),
    })

    const receiptsQuery = useQuery({
        staleTime: 0,
        queryKey: [
            ...customerReceivableKeys.all,
            "sales-return-task",
            item.businessObjectId,
            "receipts",
        ],
        queryFn: () =>
            collectOrderPages((page) =>
                loadReceipts({
                    view: "receipt",
                    salesOrderId: item.businessObjectId,
                    page,
                    pageSize: 100,
                }),
            ),
        enabled:
            !isRedInvoice && canListReceipts && Boolean(item.businessObjectId),
    })

    const refundsQuery = useQuery({
        staleTime: 0,
        queryKey: [
            ...customerReceivableKeys.all,
            "sales-return-task",
            item.businessObjectId,
            "refunds",
        ],
        queryFn: () =>
            collectOrderPages((page) =>
                loadCustomerRefundsBySalesOrder(
                    item.businessObjectId,
                    page,
                    100,
                ),
            ),
        enabled:
            !isRedInvoice && canListRefunds && Boolean(item.businessObjectId),
    })

    const canvasRef = useRef<HTMLDivElement>(null)
    const sourceTableRef = useRef<ReturnFinanceTableHandle>(null)
    const historyTableRef = useRef<ReturnFinanceTableHandle>(null)
    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [isWide, setIsWide] = useState(false)
    const [inSheet, setInSheet] = useState(false)
    const [submitResult, setSubmitResult] =
        useState<SalesReturnSubmitFeedback | null>(null)
    const [activeRedInvoice, setActiveRedInvoice] = useState<{
        row: SalesInvoiceRow
        maxAmount: string
        receivableAccountId?: string
    } | null>(null)
    const [activeRefundReceipt, setActiveRefundReceipt] = useState<{
        row: ReceiptRow
        maxAmount: string
    } | null>(null)
    const inspector = useWorkspaceInspectorMode()
    const useRail = isWide && !inspector
    const notified = useRef(false)

    const notifyCompleted = useCallback(() => {
        if (notified.current) return
        notified.current = true
        onTaskCompleted?.(item.workItemId)
    }, [item.workItemId, onTaskCompleted])

    const taskStatus = taskQuery.data?.status ?? item.status
    const isTaskDone = taskStatus !== "OPEN"
    const authorized = (
        taskQuery.data?.allowed_actions ?? item.allowedActions
    ).includes("PROCESS")

    useEffect(() => {
        if (taskQuery.data?.status === "COMPLETED" && !taskQuery.isFetching) {
            notifyCompleted()
        }
    }, [taskQuery.data?.status, taskQuery.isFetching, notifyCompleted])

    useLayoutEffect(() => {
        const node = canvasRef.current
        if (!node) return
        const root =
            node.closest<HTMLElement>('[data-slot="unified-task-workbench"]') ??
            node
        const sheet = root.closest(
            '[data-business-component="task-action-sheet"]',
        )
        const main = root.closest<HTMLElement>("#main-content") ?? root
        setInSheet(Boolean(sheet))

        const sync = () =>
            setIsWide(
                !sheet && root.clientWidth >= 960 && main.clientWidth >= 960,
            )
        sync()
        if (typeof ResizeObserver === "undefined") return
        const observer = new ResizeObserver(sync)
        observer.observe(root)
        if (main !== root) observer.observe(main)
        return () => observer.disconnect()
    }, [])

    useEffect(() => {
        if (inspector || !canReadSalesOrder) return
        return subscribeWorkspaceHotkeyAction((action) => {
            if (action !== "toggle-rail") return
            if (useRail) setRailOpen((open) => !open)
            else setNarrowOpen((open) => !open)
        })
    }, [canReadSalesOrder, inspector, useRail])

    const refreshAll = async () => {
        await Promise.all([
            taskQuery.refetch(),
            caseId && canReadSalesReturnCase
                ? salesReturn.refetch()
                : undefined,
            canReadSalesOrder ? orderQuery.refetch() : undefined,
            canReadReceivables ? receivablesQuery.refetch() : undefined,
            isRedInvoice && canListInvoices
                ? invoicesQuery.refetch()
                : undefined,
            !isRedInvoice && canListReceipts
                ? receiptsQuery.refetch()
                : undefined,
            !isRedInvoice && canListRefunds && Boolean(item.businessObjectId)
                ? refundsQuery.refetch()
                : undefined,
        ])
    }

    const handleAfterSubmitSucceeded = async () => {
        const [nextTask] = await Promise.all([
            taskQuery.refetch(),
            caseId && canReadSalesReturnCase
                ? salesReturn.refetch()
                : undefined,
            canReadReceivables ? receivablesQuery.refetch() : undefined,
            isRedInvoice && canListInvoices
                ? invoicesQuery.refetch()
                : undefined,
            !isRedInvoice && canListReceipts
                ? receiptsQuery.refetch()
                : undefined,
            !isRedInvoice && canListRefunds && Boolean(item.businessObjectId)
                ? refundsQuery.refetch()
                : undefined,
            queryClient.invalidateQueries({
                queryKey: workItemKeys.all,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.workspaceHome,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.customerReceivables,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.salesOrders,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.salesReturnCases,
            }),
        ])
        if (nextTask.data?.status === "COMPLETED") {
            notifyCompleted()
        }
    }

    const receivableAccounts =
        canReadReceivables && receivablesQuery.isSuccess
            ? receivablesQuery.data
            : undefined
    const primaryAccount = receivableAccounts?.find(
        (account) => account.account_seq === 1,
    )
    const sourceAccounts = isPostedCredit
        ? primaryAccount
            ? [primaryAccount]
            : []
        : receivableAccounts
    const orderAccountIds = sourceAccounts
        ? new Set(sourceAccounts.map((account) => account.id))
        : null
    const orderEntryIds = sourceAccounts
        ? new Set(
              sourceAccounts.flatMap((account) =>
                  (account.entries ?? []).map((entry) => entry.id),
              ),
          )
        : null

    const projectedInvoices = (invoicesQuery.data ?? []).map((dto) => ({
        row: projectInvoice(dto, {
            counterpartyPartyName: settlementEntity,
            customerName,
        }),
        createdAt: dto.created_at,
    }))
    const invoiceSources = computeInvoiceSources(
        projectedInvoices,
        orderAccountIds,
    )
    const invoiceAvailable = invoiceSources.filter(({ remaining }) =>
        positive(remaining),
    )
    const redInvoiceRecords = computeRedInvoiceRecords(
        projectedInvoices,
        orderAccountIds,
    )
    const blueTotal = sumFixed(
        invoiceSources.map(({ applied }) => applied),
        moneyScale,
    )
    const blueReversedTotal = sumFixed(
        invoiceSources.map(({ applied, remaining }) =>
            subtractFixed(applied, remaining, moneyScale),
        ),
        moneyScale,
    )
    const blueAvailableTotal = sumFixed(
        invoiceAvailable.map(({ remaining }) => remaining),
        moneyScale,
    )
    const redSinceCase = row
        ? sumFixed(
              redInvoiceRecords
                  .filter(({ createdAt }) => createdAt >= row.createdAt)
                  .map(({ amount }) => amount),
              moneyScale,
          )
        : "0.00"

    const projectedReceipts = (receiptsQuery.data ?? []).map((dto) =>
        projectReceipt(dto, {
            counterpartyPartyName: settlementEntity,
            customerName,
        }),
    )
    const salesOrderId = row?.salesOrderId || item.businessObjectId
    const projectedRefunds = (refundsQuery.data ?? []).map(
        projectCustomerRefund,
    )
    const orderRefunds = projectedRefunds.filter((refund) =>
        isRefundForSalesOrder(refund, salesOrderId, caseId),
    )
    const caseRefunds = caseId
        ? orderRefunds.filter((refund) => refund.salesReturnCaseId === caseId)
        : orderRefunds
    const hasReceiptCustomer = (receipt: ReceiptRow) =>
        Boolean(receipt.customerId?.trim())
    const receiptSources = computeReceiptSources(
        isPostedCredit
            ? projectedReceipts.filter(
                  (receipt) =>
                      hasReceiptCustomer(receipt) &&
                      receipt.customerId === primaryAccount?.customer_id,
              )
            : projectedReceipts,
        orderEntryIds,
        projectedRefunds,
        salesOrderId,
        caseId,
    )
    const receiptAvailable = receiptSources.filter(
        ({ row: receipt, refundable }) =>
            hasReceiptCustomer(receipt) && positive(refundable),
    )
    const hasMissingCustomerReceiptOnly =
        !isRedInvoice &&
        receiptAvailable.length === 0 &&
        receiptSources.some(
            ({ row: receipt, refundable }) =>
                !hasReceiptCustomer(receipt) && positive(refundable),
        )
    const orderInApprovalRefundTotal = sumFixed(
        orderRefunds
            .filter((refund) => refund.status === "in_approval")
            .map((refund) => refund.amount),
        moneyScale,
    )
    const postedRefundTotal = sumFixed(
        (isPostedCredit ? orderRefunds : caseRefunds)
            .filter((refund) => refund.status === "posted")
            .map((refund) => refund.amount),
        moneyScale,
    )
    const inApprovalRefundTotal = isPostedCredit
        ? orderInApprovalRefundTotal
        : sumFixed(
              caseRefunds
                  .filter((refund) => refund.status === "in_approval")
                  .map((refund) => refund.amount),
              moneyScale,
          )
    const refundAvailableTotal = sumFixed(
        receiptAvailable.map(({ refundable }) => refundable),
        moneyScale,
    )

    const lineGrossValues = (row?.lines ?? []).flatMap((line) =>
        line.returnGrossAmount ? [line.returnGrossAmount] : [],
    )
    const lineGrossTotal =
        lineGrossValues.length > 0
            ? sumFixed(lineGrossValues, moneyScale)
            : null
    const expectedReturnGross =
        row?.expectedReturnGross ?? lineGrossTotal ?? "0.00"

    const accountOverage =
        (isRedInvoice
            ? primaryAccount?.over_invoiced_total
            : primaryAccount?.over_settled_total) ?? null
    const pendingAmount = isTaskDone
        ? "0.00"
        : isPostedCredit
          ? accountOverage
          : isRedInvoice
            ? positive(expectedReturnGross)
                ? minFixed(
                      clampZeroFixed(
                          subtractFixed(
                              expectedReturnGross,
                              redSinceCase,
                              moneyScale,
                          ),
                          moneyScale,
                      ),
                      blueAvailableTotal,
                      moneyScale,
                  )
                : blueAvailableTotal
            : positive(expectedReturnGross)
              ? clampZeroFixed(
                    subtractFixed(
                        expectedReturnGross,
                        sumFixed(
                            [postedRefundTotal, inApprovalRefundTotal],
                            moneyScale,
                        ),
                        moneyScale,
                    ),
                    moneyScale,
                )
              : refundAvailableTotal
    const amountAvailableToSubmit =
        isPostedCredit && !isRedInvoice && pendingAmount != null
            ? clampZeroFixed(
                  subtractFixed(
                      pendingAmount,
                      inApprovalRefundTotal,
                      moneyScale,
                  ),
                  moneyScale,
              )
            : (pendingAmount ?? "0.00")
    const capByPendingAmount = (sourceAmount: string) =>
        minFixed(amountAvailableToSubmit, sourceAmount, moneyScale)

    const sourceLoading =
        (canReadReceivables && receivablesQuery.isPending) ||
        (isRedInvoice && canListInvoices && invoicesQuery.isPending) ||
        (!isRedInvoice &&
            ((canListReceipts && receiptsQuery.isPending) ||
                (canListRefunds &&
                    Boolean(item.businessObjectId) &&
                    refundsQuery.isPending)))
    const sourceError =
        (canReadReceivables && receivablesQuery.isError
            ? receivablesQuery.error
            : null) ??
        (isRedInvoice && canListInvoices && invoicesQuery.isError
            ? invoicesQuery.error
            : null) ??
        (!isRedInvoice && canListReceipts && receiptsQuery.isError
            ? receiptsQuery.error
            : null) ??
        (!isRedInvoice && canListRefunds && refundsQuery.isError
            ? refundsQuery.error
            : null)
    const refreshing =
        taskQuery.isFetching ||
        salesReturn.isFetching ||
        receivablesQuery.isFetching ||
        invoicesQuery.isFetching ||
        receiptsQuery.isFetching ||
        refundsQuery.isFetching

    const canReadSources = isRedInvoice ? canListInvoices : canListReceipts
    const canExecuteAction = isRedInvoice ? canReverseInvoice : canSubmitRefund
    const canOpenFallbackCustomerAccounts =
        profile.isSuccess &&
        (isRedInvoice
            ? hasPermission(permissions, "invoice:list") ||
              hasPermission(permissions, "invoice:reverse")
            : hasPermission(permissions, "customer_receipt:list") ||
              hasPermission(permissions, "customer_refund:submit"))

    const eligible =
        !isTaskDone &&
        authorized &&
        canReadSources &&
        canExecuteAction &&
        !sourceLoading &&
        !sourceError &&
        positive(amountAvailableToSubmit)
    const canStart =
        eligible && !refreshing && submitResult?.status !== "unknown"
    const showSourceActions =
        eligible &&
        !inSheet &&
        (isRedInvoice
            ? invoiceAvailable.length > 0
            : receiptAvailable.length > 0)
    const showSourceTableActions =
        eligible &&
        !inSheet &&
        (isRedInvoice
            ? invoiceAvailable.length > 0
            : receiptSources.some(({ refundable }) => positive(refundable)))

    const returnToTask = buildWorkspaceDetailHref("tasks", item.workItemId)
    const financeParams = new URLSearchParams({
        view: isRedInvoice ? "sales_invoice" : "receipt",
        salesOrderId: item.businessObjectId,
        returnTo: returnToTask,
    })
    if (caseId) financeParams.set("salesReturnCaseId", caseId)
    const financeActionHref = `/finance/customer-accounts?${financeParams.toString()}`

    const sourceTableId = `${idPrefix}-sources`
    const historyTableId = `${idPrefix}-records`
    const jumpTo = (target: string) => {
        if (target === sourceTableId && sourceTableRef.current) {
            sourceTableRef.current.locateFirst()
            return
        }
        if (target === historyTableId && historyTableRef.current) {
            historyTableRef.current.locateFirst()
            return
        }
        const element = document.getElementById(target)
        const reducedMotion = window.matchMedia(
            "(prefers-reduced-motion: reduce)",
        ).matches
        element?.focus({ preventScroll: true })
        element?.scrollIntoView({
            behavior: reducedMotion ? "instant" : "smooth",
            block: "nearest",
        })
    }

    const refreshAction = (suffix: string) => (
        <Button
            id={`${idPrefix}-${suffix}`}
            type="button"
            variant="ghost"
            size="xs"
            disabled={refreshing}
            onClick={() => void refreshAll()}
        >
            刷新最新数据
        </Button>
    )

    let notice: ReactNode = null
    if (submitResult && submitResult.status !== "succeeded") {
        notice = (
            <SalesReturnFinanceNotice
                tone={
                    submitResult.status === "unknown"
                        ? "warning"
                        : "destructive"
                }
                title={submitResult.title}
                detail={submitResult.description}
                action={
                    submitResult.status === "unknown" ? (
                        <Button
                            id={`${idPrefix}-recover`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            onClick={() =>
                                jumpTo(
                                    isRedInvoice
                                        ? `${idPrefix}-red-dialog-recover`
                                        : `${idPrefix}-refund-dialog-recover`,
                                )
                            }
                        >
                            核对提交结果
                        </Button>
                    ) : (
                        refreshAction("submit-retry")
                    )
                }
            />
        )
    } else if (sourceError) {
        notice = (
            <SalesReturnFinanceNotice
                tone="destructive"
                title={
                    isRedInvoice
                        ? "读取销项发票依据失败"
                        : "读取客户回款与退款依据失败"
                }
                detail={getErrorMessage(sourceError, "请刷新后重试。")}
                action={refreshAction("source-error-retry")}
            />
        )
    } else if (isTaskDone) {
        notice = (
            <SalesReturnFinanceNotice
                tone="success"
                title={
                    isRedInvoice
                        ? "销售退货红票待办已完成"
                        : "销售退货退款待办已完成"
                }
                detail="关联款票处理已闭环，无需重复办理。"
            />
        )
    } else if (!profile.isPending && (!canReadSources || !canExecuteAction)) {
        notice = (
            <SalesReturnFinanceNotice
                tone="warning"
                title="当前账号缺少原地办理所需权限"
                detail={
                    isRedInvoice
                        ? "当前账号缺少销项发票查看或红冲权限，暂无法在工作台直接登记红票，请联系管理员开通。"
                        : "当前账号缺少客户回款查看或退款提交权限，暂无法在工作台直接发起退款，请联系管理员开通。"
                }
                action={
                    canOpenFallbackCustomerAccounts ? (
                        <Link
                            id={`${idPrefix}-fallback-finance`}
                            href={financeActionHref}
                            className={buttonVariants({
                                variant: "ghost",
                                size: "xs",
                            })}
                        >
                            前往客户往来
                        </Link>
                    ) : undefined
                }
            />
        )
    } else if (isPostedCredit && pendingAmount == null && !sourceLoading) {
        notice = (
            <SalesReturnFinanceNotice
                tone="warning"
                title="无法核对主应收余额"
                detail={
                    canReadReceivables
                        ? "请核对主应收子账及查看范围，再刷新最新数据。"
                        : "请由有权查看主应收子账的财务人员办理。"
                }
                action={
                    canReadReceivables
                        ? refreshAction("primary-receivable-retry")
                        : undefined
                }
            />
        )
    } else if (
        !sourceLoading &&
        isRedInvoice &&
        positive(pendingAmount) &&
        invoiceAvailable.length === 0
    ) {
        notice = (
            <SalesReturnFinanceNotice
                tone="warning"
                title="未找到本销售单可红冲的已登记蓝票"
                detail="若原蓝票尚未登记或已全额红冲，请核对原销售单开票记录后刷新。"
                action={refreshAction("no-blue-retry")}
            />
        )
    } else if (
        !sourceLoading &&
        !isRedInvoice &&
        positive(pendingAmount) &&
        receiptAvailable.length === 0
    ) {
        const hasOrderInApproval = orderRefunds.some(
            (refund) => refund.status === "in_approval",
        )
        const hasSharedOtherOrderInApproval =
            !hasOrderInApproval &&
            projectedRefunds.some((refund) => refund.status === "in_approval")
        notice = (
            <SalesReturnFinanceNotice
                tone="warning"
                title={
                    hasMissingCustomerReceiptOnly
                        ? "原回款未关联经营客户，不能退款"
                        : hasOrderInApproval
                          ? "退款已提交审批"
                          : hasSharedOtherOrderInApproval
                            ? "共享回款正被其他销售单在途退款占用"
                            : "未找到本销售单可用的已过账回款余额"
                }
                detail={
                    hasMissingCustomerReceiptOnly
                        ? "请核对原回款关联的经营客户，或在客户往来中使用已关联经营客户的回款办理退款。"
                        : hasOrderInApproval
                          ? "现有在途退款审批通过并过账后，系统将自动更新本待办状态。"
                          : hasSharedOtherOrderInApproval
                            ? "待共享回款上其他销售单的在途退款审批结案后，请刷新核对可用余额。"
                            : "请核对原销售单回款核销与已发起退款记录后刷新。"
                }
                action={
                    !hasMissingCustomerReceiptOnly &&
                    (hasOrderInApproval || hasSharedOtherOrderInApproval) ? (
                        <Button
                            id={`${idPrefix}-view-refunds`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            onClick={() => jumpTo(historyTableId)}
                        >
                            查看退款记录
                        </Button>
                    ) : (
                        refreshAction("no-receipt-retry")
                    )
                }
            />
        )
    } else if (
        !sourceLoading &&
        !isRedInvoice &&
        (!isPostedCredit || positive(pendingAmount)) &&
        !positive(amountAvailableToSubmit) &&
        positive(inApprovalRefundTotal)
    ) {
        notice = (
            <SalesReturnFinanceNotice
                tone="warning"
                title="退货退款已全额提交审批"
                detail="审批通过并过账后本待办将自动完结，可在下方查看退款审批单。"
                action={
                    <Button
                        id={`${idPrefix}-jump-refunds`}
                        type="button"
                        size="xs"
                        variant="ghost"
                        onClick={() => jumpTo(historyTableId)}
                    >
                        查看退款记录
                    </Button>
                }
            />
        )
    }

    const totalForProgress = isRedInvoice
        ? positive(blueTotal)
            ? blueTotal
            : expectedReturnGross
        : positive(expectedReturnGross)
          ? expectedReturnGross
          : refundAvailableTotal
    const settledForProgress = isRedInvoice
        ? positive(blueTotal)
            ? blueReversedTotal
            : "0.00"
        : postedRefundTotal
    const progress = progressMetrics(settledForProgress, totalForProgress)
    const availableTotal = isRedInvoice
        ? blueAvailableTotal
        : refundAvailableTotal
    const shortfall =
        compareDecimal(amountAvailableToSubmit, availableTotal, 2) > 0
            ? subtractFixed(amountAvailableToSubmit, availableTotal, moneyScale)
            : null

    const invoiceTableRows: ReturnFinanceTableRow[] = invoiceSources.map(
        ({ row: inv, applied, remaining, receivableAccountId }) => ({
            key: inv.invoiceId,
            documentNo: inv.invoiceNo,
            detail:
                inv.invoiceDate && inv.invoiceDate !== "—"
                    ? inv.invoiceDate
                    : "附件开票登记",
            status: { label: inv.statusLabel, tone: inv.statusTone },
            amount: applied,
            balance: remaining,
            action:
                showSourceActions && positive(remaining) ? (
                    <Button
                        id={`${idPrefix}-invoice-${toAutomationIdSegment(inv.invoiceId)}`}
                        className="h-auto min-h-control-xs whitespace-normal"
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={!canStart}
                        onClick={() => {
                            setSubmitResult(null)
                            setActiveRedInvoice({
                                row: inv,
                                maxAmount: remaining,
                                receivableAccountId,
                            })
                        }}
                    >
                        登记红票
                    </Button>
                ) : null,
        }),
    )

    const redRecordTableRows: ReturnFinanceTableRow[] = redInvoiceRecords.map(
        ({ row: inv, amount }) => ({
            key: inv.invoiceId,
            documentNo: inv.invoiceNo,
            documentLink: (
                <Link
                    id={`${idPrefix}-red-record-${toAutomationIdSegment(inv.invoiceId)}`}
                    href={`/finance/customer-accounts?view=sales_invoice&salesOrderId=${encodeURIComponent(item.businessObjectId)}&focusId=${encodeURIComponent(inv.invoiceId)}`}
                    className="num text-primary underline underline-offset-2"
                >
                    {inv.invoiceNo}
                </Link>
            ),
            detail:
                inv.invoiceDate && inv.invoiceDate !== "—"
                    ? inv.invoiceDate
                    : "附件红票登记",
            status: { label: inv.statusLabel, tone: inv.statusTone },
            amount,
        }),
    )

    const receiptTableRows: ReturnFinanceTableRow[] = receiptSources.map(
        ({ row: receipt, allocatedOnOrder, refundable }) => {
            const missingCustomer = !hasReceiptCustomer(receipt)
            const datePart = receipt.receivedAt
                ? receipt.receivedAt.slice(0, 10)
                : undefined
            const detail = [
                datePart,
                missingCustomer ? "原回款未关联经营客户，不能退款" : undefined,
            ]
                .filter(Boolean)
                .join(" · ")
            return {
                key: receipt.receiptId,
                documentNo: receipt.receiptNo,
                detail: detail || undefined,
                status: {
                    label: receipt.statusLabel,
                    tone: receipt.statusTone,
                },
                amount: allocatedOnOrder,
                balance: refundable,
                action:
                    showSourceTableActions && positive(refundable) ? (
                        <Button
                            id={`${idPrefix}-refund-${toAutomationIdSegment(receipt.receiptId)}`}
                            className="h-auto min-h-control-xs whitespace-normal"
                            type="button"
                            size="xs"
                            variant="outline"
                            disabled={!canStart || missingCustomer}
                            title={
                                missingCustomer
                                    ? "原回款未关联经营客户，不能退款"
                                    : undefined
                            }
                            onClick={() => {
                                if (missingCustomer) return
                                setSubmitResult(null)
                                setActiveRefundReceipt({
                                    row: receipt,
                                    maxAmount: refundable,
                                })
                            }}
                        >
                            发起退款
                        </Button>
                    ) : null,
            }
        },
    )

    const refundRecordTableRows: ReturnFinanceTableRow[] = projectedRefunds.map(
        (refund) => {
            const belongsToOrder = isRefundForSalesOrder(
                refund,
                salesOrderId,
                caseId,
            )
            const scopeTag = !refund.salesReturnCaseId
                ? "独立退款"
                : caseId && refund.salesReturnCaseId === caseId
                  ? "本售后单"
                  : !belongsToOrder
                    ? refund.salesReturnNo
                        ? `同回款其他销售单（${refund.salesReturnNo}）`
                        : "同回款其他销售单"
                    : refund.salesReturnNo
                      ? `关联售后 ${refund.salesReturnNo}`
                      : "同销售单其他售后"
            return {
                key: refund.refundId,
                documentNo: refund.refundNo,
                documentLink: (
                    <Link
                        id={`${idPrefix}-refund-record-${toAutomationIdSegment(refund.refundId)}`}
                        href={`/finance/customer-accounts?view=receipt&previewKind=refund&detailId=${encodeURIComponent(refund.refundId)}`}
                        className="num text-primary underline underline-offset-2"
                    >
                        {refund.refundNo}
                    </Link>
                ),
                detail: [scopeTag, refund.reasonText]
                    .filter(Boolean)
                    .join(" · "),
                status: { label: refund.statusLabel, tone: refund.statusTone },
                amount: refund.amount,
            }
        },
    )

    const [singleBlue] = invoiceAvailable.length === 1 ? invoiceAvailable : []
    const [singleReceipt] =
        receiptAvailable.length === 1 ? receiptAvailable : []
    const activeRedInvoiceLimit = activeRedInvoice
        ? isPostedCredit
            ? capByPendingAmount(
                  invoiceSources.find(
                      ({ row }) =>
                          row.invoiceId === activeRedInvoice.row.invoiceId,
                  )?.remaining ?? "0.00",
              )
            : activeRedInvoice.maxAmount
        : "0.00"
    const activeRefundLimit = activeRefundReceipt
        ? isPostedCredit
            ? capByPendingAmount(
                  receiptSources.find(
                      ({ row }) =>
                          row.receiptId === activeRefundReceipt.row.receiptId,
                  )?.refundable ?? "0.00",
              )
            : activeRefundReceipt.maxAmount
        : "0.00"
    const suggestAmount = (maxAmount: string) =>
        positive(amountAvailableToSubmit)
            ? capByPendingAmount(maxAmount)
            : maxAmount

    const primaryLabel = isRedInvoice
        ? singleBlue
            ? "登记销项红票"
            : "选择来源蓝票"
        : singleReceipt
          ? "发起客户退款"
          : "选择来源回款"

    const startPrimary = () => {
        setSubmitResult(null)
        if (isRedInvoice) {
            if (singleBlue) {
                setActiveRedInvoice({
                    row: singleBlue.row,
                    maxAmount: singleBlue.remaining,
                    receivableAccountId: singleBlue.receivableAccountId,
                })
            } else {
                jumpTo(sourceTableId)
            }
        } else if (singleReceipt) {
            setActiveRefundReceipt({
                row: singleReceipt.row,
                maxAmount: singleReceipt.refundable,
            })
        } else {
            jumpTo(sourceTableId)
        }
    }

    const referenceActive = useRail ? railOpen : narrowOpen
    const referenceRail =
        referenceActive && canReadSalesOrder ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col bg-card">
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 py-2.5 pr-1">
                    <div className="min-w-0">
                        <h2 className="truncate text-body-compact font-semibold text-foreground">
                            原销售单对照
                        </h2>
                        {salesOrderNo ? (
                            <p className="num truncate text-xs text-muted-foreground select-all">
                                {salesOrderNo}
                            </p>
                        ) : null}
                    </div>
                    <Button
                        id={`${idPrefix}-reference-close`}
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        aria-label="收起原销售单对照栏"
                        onClick={() => {
                            setRailOpen(false)
                            setNarrowOpen(false)
                        }}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-3">
                    {orderQuery.isPending ? (
                        <div className="flex min-h-48 items-center justify-center py-10">
                            <p className="flex items-center gap-2 text-xs text-muted-foreground">
                                <Spinner aria-hidden="true" />
                                正在读取销售单…
                            </p>
                        </div>
                    ) : orderQuery.isError ? (
                        <BusinessFailureState
                            id={`${idPrefix}-reference-retry`}
                            title="销售单读取失败"
                            error={orderQuery.error}
                            onRetry={() => void orderQuery.refetch()}
                        />
                    ) : order ? (
                        <PaperDocumentViewport
                            id={`${idPrefix}-reference-paper`}
                            fitMode="width"
                            fitKey={item.businessObjectId}
                            role="region"
                            aria-label="销售单纸面"
                            tabIndex={0}
                            className="bg-transparent p-0"
                        >
                            <SalesOrderPaperDocument order={order} />
                        </PaperDocumentViewport>
                    ) : null}
                </div>
            </div>
        ) : null

    const footerSummary =
        row && pendingAmount != null ? (
            <ReturnFinanceAmounts
                amounts={
                    isRedInvoice
                        ? [
                              { label: "待冲红", value: pendingAmount },
                              { label: "蓝票可冲", value: blueAvailableTotal },
                          ]
                        : [
                              { label: "待退款", value: pendingAmount },
                              {
                                  label: "回款可退",
                                  value: refundAvailableTotal,
                              },
                          ]
                }
            />
        ) : undefined

    const footerActions =
        inSheet && authorized && !isTaskDone ? (
            <Link
                id={`${idPrefix}-open-full-task`}
                href={buildWorkspaceDetailHref("tasks", item.workItemId)}
                className={buttonVariants({ variant: "default", size: "sm" })}
            >
                打开完整任务办理
            </Link>
        ) : showSourceActions ? (
            <Button
                id={`${idPrefix}-start`}
                type="button"
                variant="default"
                size="sm"
                disabled={!canStart}
                onClick={startPrimary}
            >
                {primaryLabel}
            </Button>
        ) : !isTaskDone &&
          !canExecuteAction &&
          canOpenFallbackCustomerAccounts ? (
            <Link
                id={`${idPrefix}-open-finance`}
                href={financeActionHref}
                className={buttonVariants({ variant: "outline", size: "sm" })}
            >
                {isRedInvoice ? "前往客户往来开具红票" : "前往客户往来发起退款"}
                <ArrowUpRightIcon data-icon="inline-end" aria-hidden="true" />
            </Link>
        ) : undefined

    const showReturnGrossCol = (row?.lines ?? []).some(
        (line) => line.returnGrossAmount != null,
    )

    return (
        <>
            <WorkspaceProcessingPane
                archetype="action"
                className="@container/document"
                idPrefix={idPrefix}
                contextRail={
                    useRail && canReadSalesOrder
                        ? {
                              collapsible: true,
                              resizable: true,
                              allowOnFullWidth: true,
                              defaultWidthPercent: 38,
                              minWidthPercent: 26,
                              maxWidthPercent: 52,
                              storageKey:
                                  "erp.workspace.salesReturnFinanceRailWidth",
                              collapsed: !railOpen,
                              onCollapsedChange: (collapsed) =>
                                  setRailOpen(!collapsed),
                              label: "对照原销售单",
                              content: referenceRail,
                          }
                        : undefined
                }
                header={
                    <WorkspaceTaskIdentityHeader
                        item={item}
                        title={title}
                        compact
                        subtitle={
                            <DetailWorkspaceMeta
                                items={[
                                    customerName,
                                    salesOrderNo ? (
                                        <span
                                            key="so-no"
                                            className="num select-all"
                                        >
                                            {salesOrderNo}
                                        </span>
                                    ) : null,
                                    row?.returnNo ? (
                                        <span
                                            key="ret-no"
                                            className="num select-all"
                                        >
                                            售后单 {row.returnNo}
                                        </span>
                                    ) : null,
                                    item.dueAt && item.dueAtLabel ? (
                                        <span key="due" className="num">
                                            截止 {item.dueAtLabel}
                                        </span>
                                    ) : null,
                                ]}
                            />
                        }
                    >
                        {canReadSalesOrder ? (
                            inSheet ? (
                                <Link
                                    id={`${idPrefix}-reference-link`}
                                    href={`/sales/orders/${encodeURIComponent(item.businessObjectId)}?section=receivable`}
                                    className={buttonVariants({
                                        variant: "ghost",
                                        size: "sm",
                                    })}
                                >
                                    对照销售单
                                </Link>
                            ) : (
                                <Button
                                    id={`${idPrefix}-reference-toggle`}
                                    type="button"
                                    variant={
                                        useRail && referenceActive
                                            ? "secondary"
                                            : "ghost"
                                    }
                                    size="sm"
                                    aria-pressed={
                                        useRail ? referenceActive : undefined
                                    }
                                    aria-haspopup={
                                        useRail ? undefined : "dialog"
                                    }
                                    onClick={() => {
                                        if (useRail)
                                            setRailOpen((open) => !open)
                                        else setNarrowOpen((open) => !open)
                                    }}
                                >
                                    {useRail && referenceActive ? (
                                        <PanelRightCloseIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                        />
                                    ) : (
                                        <FileTextIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                        />
                                    )}
                                    {useRail && referenceActive
                                        ? "收起销售单"
                                        : "对照销售单"}
                                </Button>
                            )
                        ) : null}
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label={title}
            >
                <div
                    ref={canvasRef}
                    className="@container/return-finance min-w-0 space-y-5 bg-card py-1"
                >
                    {!profile.isPending && !canReadSalesReturnCase ? (
                        <BusinessFailureState
                            kind="permission"
                            title="无权查看关联售后处理单"
                            error={
                                new Error(
                                    "当前账号缺少售后处理单查看权限，请联系管理员开通。",
                                )
                            }
                        />
                    ) : !caseId || salesReturn.isError ? (
                        <BusinessFailureState
                            id={`${idPrefix}-retry`}
                            title="售后处理单读取失败"
                            error={
                                salesReturn.error ??
                                new Error(
                                    "未找到关联售后单，请刷新任务后重试。",
                                )
                            }
                            onRetry={() => {
                                if (caseId) void salesReturn.refetch()
                            }}
                        />
                    ) : profile.isPending || salesReturn.isPending || !row ? (
                        <TaskSkeleton />
                    ) : (
                        <>
                            {notice}

                            {submitResult?.status === "succeeded" ? (
                                <p
                                    role="status"
                                    className="text-xs text-success-soft-foreground"
                                >
                                    {submitResult.title}
                                    {submitResult.reference
                                        ? ` · ${submitResult.reference}`
                                        : ""}
                                </p>
                            ) : null}

                            <section
                                className="space-y-3"
                                aria-label="退货财务金额与办理状态"
                            >
                                <DecisionKpiBar
                                    idPrefix={`${idPrefix}-kpi`}
                                    columns={4}
                                    ariaLabel="退货财务金额与办理状态"
                                    items={[
                                        {
                                            id: "pending",
                                            label: isPostedCredit
                                                ? isRedInvoice
                                                    ? "超开待红票"
                                                    : "超收待退款"
                                                : isRedInvoice
                                                  ? "待冲红金额"
                                                  : "待退款金额",
                                            basis: "含税",
                                            emphasis: "primary",
                                            formulaTooltipId: `${idPrefix}-pending-formula`,
                                            formulaTooltipLabel: isRedInvoice
                                                ? "待冲红金额计算口径"
                                                : "待退款金额计算口径",
                                            formulaTooltip: isPostedCredit
                                                ? isRedInvoice
                                                    ? "主应收子账净已开票金额超出当前可开票金额的部分。"
                                                    : "主应收子账已核销回款超出当前应收金额的部分。"
                                                : isRedInvoice
                                                  ? "待冲红金额 = min(蓝票可冲余额，max(0，本售后单预计退货含税额 − 售后发起后已冲红金额))；若无退货估值则取蓝票可冲余额。"
                                                  : "待退款金额 = max(0，本售后单预计应退含税额 − (已过账关联退款 + 审批中关联退款))；若无退货估值则取可退回款余额。",
                                            value: (
                                                <FinanceMoney
                                                    value={pendingAmount}
                                                    inheritColor
                                                />
                                            ),
                                        },
                                        isPostedCredit
                                            ? {
                                                  id: "posted-credit",
                                                  label: "本次已过账红字",
                                                  basis: "含税",
                                                  emphasis: "secondary",
                                                  value: (
                                                      <FinanceMoney
                                                          value={
                                                              row.creditPostedAmount ??
                                                              null
                                                          }
                                                          inheritColor
                                                      />
                                                  ),
                                              }
                                            : {
                                                  id: "total",
                                                  label: isRedInvoice
                                                      ? "本单已开蓝票"
                                                      : "应退含税总额",
                                                  basis: isRedInvoice
                                                      ? "冲红进度"
                                                      : "退款进度",
                                                  emphasis: "secondary",
                                                  formulaTooltipId: `${idPrefix}-progress-formula`,
                                                  formulaTooltipLabel:
                                                      isRedInvoice
                                                          ? "蓝票冲红进度口径"
                                                          : "退货退款进度口径",
                                                  formulaTooltip: isRedInvoice
                                                      ? "冲红进度 = 原蓝票本单已冲红总额 ÷ 原蓝票本单分配总额。"
                                                      : "退款进度 = 本售后单已过账退款 ÷ 预计应退含税总额。",
                                                  value: (
                                                      <FinanceMoney
                                                          value={
                                                              totalForProgress
                                                          }
                                                          inheritColor
                                                      />
                                                  ),
                                                  extra: (
                                                      <div className="space-y-1">
                                                          <div
                                                              className="h-1.5 overflow-hidden rounded-full bg-muted"
                                                              aria-hidden="true"
                                                          >
                                                              <div
                                                                  className="h-full rounded-full bg-success"
                                                                  style={{
                                                                      width: `${progress.fill}%`,
                                                                  }}
                                                              />
                                                          </div>
                                                          <p className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
                                                              <span className="inline-flex items-center gap-1">
                                                                  <span
                                                                      className="size-1.5 rounded-full bg-success"
                                                                      aria-hidden="true"
                                                                  />
                                                                  {isRedInvoice
                                                                      ? "已冲红"
                                                                      : "已过账"}{" "}
                                                                  <FinanceMoney
                                                                      value={
                                                                          progress.safeSettled
                                                                      }
                                                                  />
                                                              </span>
                                                              {!isRedInvoice &&
                                                              positive(
                                                                  inApprovalRefundTotal,
                                                              ) ? (
                                                                  <span className="text-warning-soft-foreground">
                                                                      审批中{" "}
                                                                      <FinanceMoney
                                                                          value={
                                                                              inApprovalRefundTotal
                                                                          }
                                                                          inheritColor
                                                                      />
                                                                  </span>
                                                              ) : null}
                                                              <span className="num text-tiny">
                                                                  {
                                                                      progress.fillPercent
                                                                  }
                                                                  %
                                                              </span>
                                                          </p>
                                                      </div>
                                                  ),
                                              },
                                        {
                                            id: "available",
                                            label: isRedInvoice
                                                ? "蓝票可冲余额"
                                                : "原单可退回款",
                                            basis: isRedInvoice
                                                ? "有效蓝票"
                                                : "已过账回款",
                                            emphasis: "secondary",
                                            formulaTooltipId: `${idPrefix}-available-formula`,
                                            formulaTooltipLabel:
                                                "可用余额计算口径",
                                            formulaTooltip: isRedInvoice
                                                ? "各来源蓝票在目标应收子账上的可冲余额合计。"
                                                : "各来源回款在目标应收子账上的净核销金额，扣除审批中的关联退款。",
                                            value: (
                                                <FinanceMoney
                                                    value={availableTotal}
                                                    inheritColor
                                                />
                                            ),
                                            extra:
                                                pendingAmount != null ? (
                                                    <p
                                                        className={cn(
                                                            "num text-xs font-medium",
                                                            !positive(
                                                                pendingAmount,
                                                            )
                                                                ? "text-success-soft-foreground"
                                                                : shortfall
                                                                  ? "text-warning-soft-foreground"
                                                                  : "text-success-soft-foreground",
                                                        )}
                                                    >
                                                        {!positive(
                                                            pendingAmount,
                                                        ) ? (
                                                            "已结清，无需再办"
                                                        ) : !positive(
                                                              amountAvailableToSubmit,
                                                          ) ? (
                                                            "待退款审批"
                                                        ) : shortfall ? (
                                                            <>
                                                                缺口{" "}
                                                                <FinanceMoney
                                                                    value={
                                                                        shortfall
                                                                    }
                                                                    inheritColor
                                                                />
                                                            </>
                                                        ) : (
                                                            "余额充足，可覆盖待办"
                                                        )}
                                                    </p>
                                                ) : undefined,
                                        },
                                        {
                                            id: "status",
                                            label: "售后与办理门禁",
                                            basis: "处理状态",
                                            emphasis: "terms",
                                            value: (
                                                <div className="flex flex-wrap items-start gap-x-3 gap-y-1 font-normal">
                                                    <StatusBadge
                                                        appearance="text"
                                                        label={row.statusLabel}
                                                        tone={row.statusTone}
                                                    />
                                                    <StatusBadge
                                                        appearance="text"
                                                        label={
                                                            isTaskDone
                                                                ? "待办已完结"
                                                                : canStart
                                                                  ? "可原地办理"
                                                                  : "核对条件"
                                                        }
                                                        tone={
                                                            isTaskDone ||
                                                            canStart
                                                                ? "success"
                                                                : "warning"
                                                        }
                                                    />
                                                </div>
                                            ),
                                        },
                                    ]}
                                />
                            </section>

                            <WorkspaceFactGroup
                                title="售后处理依据"
                                actions={
                                    <div className="flex flex-wrap items-center gap-2">
                                        {canReadSalesOrder ? (
                                            <Link
                                                id={`${idPrefix}-open-order`}
                                                href={`/sales/orders/${encodeURIComponent(item.businessObjectId)}?section=receivable`}
                                                className="text-xs text-primary underline underline-offset-2"
                                            >
                                                原销售单
                                            </Link>
                                        ) : null}
                                        {canListSalesReturns && row.returnNo ? (
                                            <Link
                                                id={`${idPrefix}-open-return`}
                                                href={`/sales/returns?tab=sales&q=${encodeURIComponent(row.returnNo)}`}
                                                className="text-xs text-primary underline underline-offset-2"
                                            >
                                                售后处理单
                                            </Link>
                                        ) : null}
                                    </div>
                                }
                            >
                                <div className="space-y-3 border-b border-border/60 pb-4">
                                    <WorkspaceFactGrid columns={3}>
                                        <WorkspaceFactItem
                                            label="异常类型"
                                            value={row.caseTypeLabel}
                                        />
                                        <WorkspaceFactItem
                                            label="处置方式"
                                            value={row.resolutionModeLabel}
                                        />
                                        <WorkspaceFactItem
                                            label="退货路径"
                                            value={row.returnRouteLabel}
                                        />
                                        <WorkspaceFactItem
                                            label="异常说明"
                                            value={row.reason.trim()}
                                            span="full"
                                        />
                                    </WorkspaceFactGrid>
                                    <WorkspaceReturnEvidence
                                        attachmentIds={
                                            row.evidenceAttachmentIds
                                        }
                                        returnNo={row.returnNo}
                                        idPrefix={idPrefix}
                                        layout="field"
                                    />
                                </div>
                            </WorkspaceFactGroup>

                            {sourceLoading ? (
                                <p
                                    role="status"
                                    className="flex items-center gap-2 text-xs text-muted-foreground"
                                >
                                    <Spinner
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                    {isRedInvoice
                                        ? "正在读取本销售单蓝票与冲红依据…"
                                        : "正在读取本销售单回款与退款记录…"}
                                </p>
                            ) : canReadSources && !sourceError ? (
                                <>
                                    <ReturnFinanceTable
                                        ref={sourceTableRef}
                                        id={sourceTableId}
                                        title={
                                            isRedInvoice
                                                ? "来源蓝票"
                                                : "来源客户回款"
                                        }
                                        amountLabel={
                                            isRedInvoice
                                                ? "本单原分配"
                                                : "本单净核销"
                                        }
                                        balanceLabel={
                                            isRedInvoice
                                                ? "本单可冲减"
                                                : "本单可退余额"
                                        }
                                        showActions={showSourceTableActions}
                                        emptyText={
                                            isRedInvoice
                                                ? "暂无关联的已登记销项蓝票。"
                                                : "暂无关联的已过账客户回款。"
                                        }
                                        rows={
                                            isRedInvoice
                                                ? invoiceTableRows
                                                : receiptTableRows
                                        }
                                    />
                                    {(isRedInvoice
                                        ? redRecordTableRows.length > 0
                                        : refundRecordTableRows.length > 0) && (
                                        <ReturnFinanceTable
                                            ref={historyTableRef}
                                            id={historyTableId}
                                            title={
                                                isRedInvoice
                                                    ? "已登记红票记录"
                                                    : "本销售单退款记录"
                                            }
                                            amountLabel={
                                                isRedInvoice
                                                    ? "本单冲红金额"
                                                    : "退款金额"
                                            }
                                            emptyText={
                                                isRedInvoice
                                                    ? "暂无红字发票记录。"
                                                    : "暂无客户退款记录。"
                                            }
                                            rows={
                                                isRedInvoice
                                                    ? redRecordTableRows
                                                    : refundRecordTableRows
                                            }
                                        />
                                    )}
                                </>
                            ) : null}

                            <section
                                className="min-w-0 space-y-2 border-t border-border/60 pt-4"
                                aria-labelledby={`${idPrefix}-lines-title`}
                            >
                                <div className="flex items-center justify-between gap-2">
                                    <h3
                                        id={`${idPrefix}-lines-title`}
                                        className="text-section-title font-semibold"
                                    >
                                        涉及退货商品明细
                                    </h3>
                                    <span className="num text-xs text-muted-foreground">
                                        共 {row.lines.length} 项
                                    </span>
                                </div>
                                <Table
                                    aria-labelledby={`${idPrefix}-lines-title`}
                                >
                                    <TableHeader className="bg-surface-sunken [&_tr]:border-0">
                                        <TableRow>
                                            <TableHead className="rounded-l-md bg-surface-sunken whitespace-normal">
                                                商品明细
                                            </TableHead>
                                            <TableHead
                                                data-align="end"
                                                className="bg-surface-sunken whitespace-normal"
                                            >
                                                申请退回
                                            </TableHead>
                                            <TableHead
                                                data-align="end"
                                                className="bg-surface-sunken whitespace-normal"
                                            >
                                                实退数量
                                            </TableHead>
                                            <TableHead
                                                data-align="end"
                                                className="bg-surface-sunken whitespace-normal last:rounded-r-md"
                                            >
                                                合格 / 不合格
                                            </TableHead>
                                            {showReturnGrossCol ? (
                                                <TableHead
                                                    data-align="end"
                                                    className="rounded-r-md bg-surface-sunken whitespace-normal"
                                                >
                                                    退货含税金额
                                                </TableHead>
                                            ) : null}
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {row.lines.map((line, index) => {
                                            const name =
                                                line.productName ||
                                                `商品明细 ${index + 1}`
                                            const spec =
                                                line.specification &&
                                                line.specification !== "无规格"
                                                    ? line.specification
                                                    : undefined
                                            const unit = line.unit ?? ""
                                            const unqualified =
                                                lineUnqualifiedQty(line)
                                            return (
                                                <TableRow key={line.id}>
                                                    <TableCell className="py-2 whitespace-normal">
                                                        <div className="font-medium text-foreground">
                                                            {name}
                                                        </div>
                                                        {spec ? (
                                                            <div className="num mt-0.5 text-xs text-muted-foreground">
                                                                {spec}
                                                            </div>
                                                        ) : null}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        <QuantityValue
                                                            value={
                                                                line.requestedQuantity
                                                            }
                                                            unit={unit}
                                                        />
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {line.receivedQuantity !=
                                                        null ? (
                                                            <QuantityValue
                                                                value={
                                                                    line.receivedQuantity
                                                                }
                                                                unit={unit}
                                                            />
                                                        ) : (
                                                            <TableEmptyCell />
                                                        )}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {line.restockableQuantity !=
                                                        null ? (
                                                            <span className="inline-flex items-baseline justify-end gap-1">
                                                                <QuantityValue
                                                                    value={
                                                                        line.restockableQuantity
                                                                    }
                                                                    unit={unit}
                                                                />
                                                                {unqualified !=
                                                                null ? (
                                                                    <span className="num text-xs text-muted-foreground">
                                                                        /{" "}
                                                                        {
                                                                            unqualified
                                                                        }
                                                                    </span>
                                                                ) : null}
                                                            </span>
                                                        ) : (
                                                            <TableEmptyCell />
                                                        )}
                                                    </TableCell>
                                                    {showReturnGrossCol ? (
                                                        <TableCell data-align="end">
                                                            {line.returnGrossAmount !=
                                                            null ? (
                                                                <div className="space-y-0.5">
                                                                    <FinanceMoney
                                                                        value={
                                                                            line.returnGrossAmount
                                                                        }
                                                                    />
                                                                    {line.unitPriceGross ? (
                                                                        <p className="num text-tiny text-muted-foreground">
                                                                            单价{" "}
                                                                            <MoneyValue
                                                                                value={
                                                                                    line.unitPriceGross
                                                                                }
                                                                                display="exact"
                                                                            />
                                                                        </p>
                                                                    ) : null}
                                                                </div>
                                                            ) : (
                                                                <TableEmptyCell />
                                                            )}
                                                        </TableCell>
                                                    ) : null}
                                                </TableRow>
                                            )
                                        })}
                                    </TableBody>
                                    {showReturnGrossCol ? (
                                        <TableFooter className="border-0 bg-surface-sunken [&_tr]:border-b-0">
                                            <TableRow className="hover:bg-transparent">
                                                <TableCell
                                                    colSpan={4}
                                                    className="rounded-l-md text-xs"
                                                >
                                                    预计退货含税合计
                                                </TableCell>
                                                <TableCell
                                                    data-align="end"
                                                    className="rounded-r-md"
                                                >
                                                    <FinanceMoney
                                                        value={
                                                            expectedReturnGross
                                                        }
                                                    />
                                                </TableCell>
                                            </TableRow>
                                        </TableFooter>
                                    ) : null}
                                </Table>
                            </section>

                            <WorkspaceTaskFooter
                                summary={footerSummary}
                                fallback={
                                    footerActions ? (
                                        <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-3">
                                            {footerSummary}
                                            <div className="ml-auto">
                                                {footerActions}
                                            </div>
                                        </div>
                                    ) : null
                                }
                            >
                                {footerActions}
                            </WorkspaceTaskFooter>
                        </>
                    )}
                </div>
            </WorkspaceProcessingPane>

            {canReadSalesOrder &&
            !useRail &&
            !activeRedInvoice &&
            !activeRefundReceipt ? (
                <SalesOrderPaperPreviewDialog
                    salesOrderId={item.businessObjectId}
                    title={salesOrderNo}
                    open={narrowOpen}
                    onOpenChange={setNarrowOpen}
                />
            ) : null}

            {!inSheet && activeRedInvoice && row ? (
                <SalesReturnRedInvoiceDialog
                    idPrefix={`${idPrefix}-red-dialog`}
                    invoice={activeRedInvoice.row}
                    receivableAccountId={activeRedInvoice.receivableAccountId}
                    salesReturnCaseId={caseId}
                    returnNo={row.returnNo}
                    maxAmount={activeRedInvoiceLimit}
                    suggestedAmount={suggestAmount(activeRedInvoiceLimit)}
                    refreshing={refreshing}
                    onRefresh={() => void refreshAll()}
                    onClose={() => setActiveRedInvoice(null)}
                    onResult={setSubmitResult}
                    onSucceeded={handleAfterSubmitSucceeded}
                />
            ) : null}

            {!inSheet && activeRefundReceipt && row ? (
                <SalesReturnRefundDialog
                    idPrefix={`${idPrefix}-refund-dialog`}
                    receipt={activeRefundReceipt.row}
                    salesReturnCaseId={caseId}
                    returnNo={row.returnNo}
                    maxAmount={activeRefundLimit}
                    suggestedAmount={suggestAmount(activeRefundLimit)}
                    refreshing={refreshing}
                    onRefresh={() => void refreshAll()}
                    onClose={() => setActiveRefundReceipt(null)}
                    onResult={setSubmitResult}
                    onSucceeded={handleAfterSubmitSucceeded}
                />
            ) : null}
        </>
    )
}

"use client"

import type { ReactNode } from "react"
import Link from "next/link"
import { ArrowUpRightIcon } from "lucide-react"

import {
    BusinessFailureState,
    DetailHint,
    DetailInlineTable,
    DetailWorkspaceMetricItem,
    DetailWorkspaceMetrics,
    DetailWorkspaceSection,
    MoneyValue,
    QuickPreviewSheet,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import {
    InvoiceDetailBody,
    ReceiptDetailBody,
    ReceivableDetailBody,
} from "@/features/customer-receivables/components/detail-bodies"
import { customerDocumentHref } from "@/features/customer-receivables/lib/source-documents"
import { InvoiceRequestPanel } from "@/features/invoice-requests/components/request-panel"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/sales-orders"
import { useSalesOrderReceivable } from "@/features/sales-orders/hooks/use-sales-order-receivable"
import {
    amountAllocatedToTargets,
    receivableTargetIds,
} from "@/features/sales-orders/lib/sales-order-receivable"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, sumFixed } from "@/lib/fixed-decimal"
import { SalesOrderInvoiceRecords } from "./sales-order-invoice-records"

/** 分区展示本单应收、回款或发票，保留各自的权限与记录预览。 */
export function SalesOrderCustomerFinancePanel({
    order,
    section,
}: {
    order: SalesOrderDetailView
    section: "receivable" | "receipt" | "invoice"
}) {
    const state = useSalesOrderReceivable(order, section)
    const { accounts, receipts, canRead, detail } = state
    const isReceivablePreview = state.preview?.kind === "receivable"
    const readableAccounts =
        canRead("receivable_account:list") && accounts.isSuccess
            ? accounts.data
            : undefined
    const targetIds = readableAccounts
        ? receivableTargetIds(readableAccounts)
        : undefined
    const total = (
        field:
            | "openTotal"
            | "settledTotal"
            | "overSettledTotal"
            | "invoicedTotal"
            | "openInvoiceableTotal"
            | "overInvoicedTotal",
    ) => {
        if (!readableAccounts?.length) return undefined
        const amounts: string[] = []
        for (const row of readableAccounts) {
            const amount = row[field]
            if (amount == null || amount === "") return undefined
            amounts.push(amount)
        }
        return sumFixed(amounts, { maxScale: 2, outputScale: 2 })
    }
    const overSettledTotal = total("overSettledTotal")
    const overInvoicedTotal = total("overInvoicedTotal")
    const hasOverSettled =
        overSettledTotal !== undefined &&
        compareDecimal(overSettledTotal, "0", 2) > 0
    const hasOverInvoiced =
        overInvoicedTotal !== undefined &&
        compareDecimal(overInvoicedTotal, "0", 2) > 0
    const summaryMetricColumns = (2 +
        (hasOverSettled ? 1 : 0) +
        (hasOverInvoiced ? 1 : 0)) as 2 | 3 | 4
    const summaryAmount = (value?: string) =>
        value === undefined ? (
            <span className="text-body-compact font-normal text-muted-foreground">
                待确认
            </span>
        ) : (
            <MoneyValue value={value} />
        )
    const previewButton = (
        kind: "receivable" | "receipt" | "invoice",
        id: string,
        label: string,
    ) => {
        const permission =
            kind === "receivable"
                ? "receivable_account:detail"
                : kind === "receipt"
                  ? "customer_receipt:detail"
                  : "invoice:detail"
        return canRead(permission) ? (
            <Button
                id={`sales-order-${kind}-${toAutomationIdSegment(id)}-view`}
                size="sm"
                variant="ghost"
                className={detailWorkspaceStyles.inlineLinkButton}
                aria-label={`查看${label}`}
                onClick={() => state.setPreview({ kind, id })}
            >
                查看
            </Button>
        ) : null
    }
    const rowAmount = (
        allocations: Parameters<typeof amountAllocatedToTargets>[0],
    ) =>
        targetIds ? (
            <MoneyValue
                value={amountAllocatedToTargets(allocations, targetIds)}
            />
        ) : (
            "待确认"
        )
    const previewAccount = detail.data?.receivable
        ? {
              ...detail.data.receivable,
              businessTypeLabel:
                  order.nature === "card_voucher" ? "卡券" : "实物与服务",
          }
        : undefined
    const receiptTotalCount =
        canRead("customer_receipt:list") && !receipts.error
            ? receipts.data?.total
            : undefined
    const returnToPath = `/sales/orders/${encodeURIComponent(order.id)}?section=${section}`
    const customerAccountsHref = (
        view: "receivable" | "receipt" | "sales_invoice",
    ) =>
        `/finance/customer-accounts?${new URLSearchParams({
            view,
            salesOrderId: order.id,
            returnTo: returnToPath,
        })}`
    const financeDocumentHref = (
        kind: "receivable" | "receipt" | "invoice",
        id: string,
    ) =>
        `${customerDocumentHref(kind, id)}&${new URLSearchParams({
            returnTo: returnToPath,
        })}`
    const canRefundCustomer =
        canRead("customer_refund:create") &&
        canRead("customer_refund:submit") &&
        canRead("customer_receipt:list")
    const canRedInvoice = canRead("invoice:reverse") && canRead("invoice:list")
    return (
        <>
            {section !== "invoice" ? (
                <DetailWorkspaceSection width="full">
                    <DetailWorkspaceMetrics
                        columns={summaryMetricColumns}
                        variant="inline"
                        ariaLabel="本单收款摘要"
                        className={
                            summaryMetricColumns === 2 ? "max-w-xl" : undefined
                        }
                    >
                        <DetailWorkspaceMetricItem
                            emphasis="primary"
                            label={
                                <>
                                    <span>待收金额</span>
                                    <DetailHint
                                        id="sales-order-receipt-summary-hint"
                                        label="收款金额"
                                    >
                                        只统计核销到本单的已过账净额。审批中的拟核销金额不计入已核销回款。
                                    </DetailHint>
                                </>
                            }
                            value={summaryAmount(total("openTotal"))}
                        />
                        <DetailWorkspaceMetricItem
                            label="已核销回款"
                            value={summaryAmount(
                                readableAccounts?.length
                                    ? total("settledTotal")
                                    : order.receivedAmount,
                            )}
                        />
                        {hasOverSettled ? (
                            <DetailWorkspaceMetricItem
                                label="超收待退"
                                value={
                                    <MoneyValue
                                        value={overSettledTotal!}
                                        inheritColor
                                        className="text-warning-soft-foreground"
                                    />
                                }
                                detail="已核销回款超过当前净应收，待退客户"
                            />
                        ) : null}
                        {hasOverInvoiced ? (
                            <DetailWorkspaceMetricItem
                                label="超开待红票"
                                value={
                                    <MoneyValue
                                        value={overInvoicedTotal!}
                                        inheritColor
                                        className="text-warning-soft-foreground"
                                    />
                                }
                                detail="已开销项票超过当前可开票总额"
                            />
                        ) : null}
                    </DetailWorkspaceMetrics>
                </DetailWorkspaceSection>
            ) : null}

            {state.profile.isError ? (
                <DetailWorkspaceSection width="form">
                    <BusinessFailureState
                        title="票款权限读取失败"
                        error={state.profile.error}
                        onRetry={() => void state.profile.refetch()}
                    />
                </DetailWorkspaceSection>
            ) : null}

            {section === "invoice" ? (
                <>
                    <InvoiceRequestPanel
                        salesSummary={{
                            invoiced: summaryAmount(
                                readableAccounts?.length
                                    ? total("invoicedTotal")
                                    : order.invoicedAmount,
                            ),
                            uninvoiced: summaryAmount(
                                total("openInvoiceableTotal"),
                            ),
                        }}
                        invoiceRecords={
                            <SalesOrderInvoiceRecords
                                salesOrderId={order.id}
                                state={state}
                                rowAmount={rowAmount}
                                previewButton={(id, label) =>
                                    previewButton("invoice", id, label)
                                }
                            />
                        }
                        salesOrderId={order.id}
                        accountId={
                            readableAccounts?.length === 1
                                ? readableAccounts[0]?.accountId
                                : undefined
                        }
                        accountIds={readableAccounts?.map(
                            (account) => account.accountId,
                        )}
                    />
                </>
            ) : null}

            {section === "receivable" && canRead("receivable_account:list") ? (
                <DetailWorkspaceSection
                    width="full"
                    title="应收明细"
                    badge={
                        readableAccounts?.length ? (
                            <span className="num rounded-md bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                                {readableAccounts.length}
                            </span>
                        ) : null
                    }
                    actions={
                        <Button
                            id="sales-order-receivable-open-customer-accounts"
                            type="button"
                            size="sm"
                            variant="outline"
                            render={
                                <Link
                                    href={customerAccountsHref("receivable")}
                                />
                            }
                        >
                            前往客户往来办理
                            <ArrowUpRightIcon
                                data-icon="inline-end"
                                aria-hidden="true"
                            />
                        </Button>
                    }
                >
                    <ReadState
                        pending={state.profile.isPending || accounts.isLoading}
                        error={accounts.error}
                        retry={() => void accounts.refetch()}
                    >
                        {!readableAccounts?.length ? (
                            <p className="text-xs text-muted-foreground">
                                {order.currentRevisionNo == null
                                    ? "本单尚未生效，尚未形成应收。"
                                    : "本单已生效，当前可见范围未查到应收记录。"}
                            </p>
                        ) : (
                            <DetailInlineTable frame="scroll">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>应收</TableHead>
                                            <TableHead>结算主体</TableHead>
                                            <TableHead>到期日</TableHead>
                                            <TableHead>状态</TableHead>
                                            <TableHead data-align="end">
                                                待收金额
                                            </TableHead>
                                            <TableHead data-align="end">
                                                超收待退
                                            </TableHead>
                                            <TableHead data-align="end">
                                                超开待红票
                                            </TableHead>
                                            <TableHead data-align="end">
                                                操作
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {readableAccounts.map((row) => {
                                            const rowOverSettled =
                                                row.overSettledTotal != null &&
                                                compareDecimal(
                                                    row.overSettledTotal,
                                                    "0",
                                                    2,
                                                ) > 0
                                            const rowOverInvoiced =
                                                row.overInvoicedTotal != null &&
                                                compareDecimal(
                                                    row.overInvoicedTotal,
                                                    "0",
                                                    2,
                                                ) > 0
                                            return (
                                                <TableRow key={row.accountId}>
                                                    <TableCell className="num font-medium">
                                                        子账 #{row.accountSeq}
                                                    </TableCell>
                                                    <TableCell>
                                                        {
                                                            row.counterpartyPartyName
                                                        }
                                                    </TableCell>
                                                    <TableCell className="num text-muted-foreground">
                                                        {row.dueDate ||
                                                            "未约定"}
                                                    </TableCell>
                                                    <TableCell>
                                                        <StatusBadge
                                                            label={
                                                                row.statusLabel
                                                            }
                                                            tone={
                                                                row.statusTone
                                                            }
                                                        />
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        <MoneyValue
                                                            value={
                                                                row.openTotal
                                                            }
                                                        />
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {row.overSettledTotal ==
                                                        null ? (
                                                            <span className="text-xs text-muted-foreground">
                                                                待确认
                                                            </span>
                                                        ) : rowOverSettled ? (
                                                            <MoneyValue
                                                                value={
                                                                    row.overSettledTotal
                                                                }
                                                                inheritColor
                                                                className="text-warning-soft-foreground"
                                                            />
                                                        ) : (
                                                            <MoneyValue
                                                                value={
                                                                    row.overSettledTotal
                                                                }
                                                                inheritColor
                                                                className="text-muted-foreground"
                                                            />
                                                        )}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {row.overInvoicedTotal ==
                                                        null ? (
                                                            <span className="text-xs text-muted-foreground">
                                                                待确认
                                                            </span>
                                                        ) : rowOverInvoiced ? (
                                                            <MoneyValue
                                                                value={
                                                                    row.overInvoicedTotal
                                                                }
                                                                inheritColor
                                                                className="text-warning-soft-foreground"
                                                            />
                                                        ) : (
                                                            <MoneyValue
                                                                value={
                                                                    row.overInvoicedTotal
                                                                }
                                                                inheritColor
                                                                className="text-muted-foreground"
                                                            />
                                                        )}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {previewButton(
                                                            "receivable",
                                                            row.accountId,
                                                            `应收子账${row.accountSeq}`,
                                                        )}
                                                    </TableCell>
                                                </TableRow>
                                            )
                                        })}
                                    </TableBody>
                                </Table>
                            </DetailInlineTable>
                        )}
                    </ReadState>
                </DetailWorkspaceSection>
            ) : null}

            {section === "receipt" && canRead("customer_receipt:list") ? (
                <DetailWorkspaceSection
                    width="full"
                    title="回款记录"
                    badge={
                        receiptTotalCount != null && receiptTotalCount > 0 ? (
                            <span className="num rounded-md bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                                {receiptTotalCount}
                            </span>
                        ) : null
                    }
                    actions={
                        <Button
                            id="sales-order-receipt-open-customer-accounts"
                            type="button"
                            size="sm"
                            variant="outline"
                            render={
                                <Link href={customerAccountsHref("receipt")} />
                            }
                        >
                            {canRefundCustomer
                                ? "前往客户往来办理退款 / 核销"
                                : "前往客户往来"}
                            <ArrowUpRightIcon
                                data-icon="inline-end"
                                aria-hidden="true"
                            />
                        </Button>
                    }
                >
                    <ReadState
                        pending={state.profile.isPending || receipts.isLoading}
                        error={receipts.error}
                        retry={() => void receipts.refetch()}
                    >
                        {!receipts.data?.items.length ? (
                            <p className="text-xs text-muted-foreground">
                                暂无回款记录
                            </p>
                        ) : (
                            <DetailInlineTable frame="scroll">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>
                                                回款单／到账日期
                                            </TableHead>
                                            <TableHead>
                                                状态／当前审批人
                                            </TableHead>
                                            <TableHead data-align="end">
                                                单据到账金额
                                            </TableHead>
                                            <TableHead data-align="end">
                                                本单已核销
                                            </TableHead>
                                            <TableHead data-align="end">
                                                <span className="inline-flex items-center gap-1">
                                                    本单拟核销
                                                    <DetailHint
                                                        id="sales-order-pending-allocation-hint"
                                                        label="拟核销金额"
                                                    >
                                                        审批中回款拟分配给本单的金额，尚未计入已核销回款。
                                                    </DetailHint>
                                                </span>
                                            </TableHead>
                                            <TableHead data-align="end">
                                                操作
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {receipts.data.items.map((row) => (
                                            <TableRow key={row.receiptId}>
                                                <TableCell>
                                                    <span
                                                        title={row.receiptNo}
                                                        className="num block max-w-44 truncate font-medium"
                                                    >
                                                        {row.receiptNo}
                                                    </span>
                                                    <div className="num text-xs text-muted-foreground">
                                                        {row.receivedAt.slice(
                                                            0,
                                                            10,
                                                        )}
                                                    </div>
                                                </TableCell>
                                                <TableCell>
                                                    <StatusBadge
                                                        label={row.statusLabel}
                                                        tone={row.statusTone}
                                                    />
                                                    <div className="text-xs text-muted-foreground">
                                                        {
                                                            row.approval
                                                                ?.instance
                                                                ?.currentAssigneeName
                                                        }
                                                    </div>
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    <MoneyValue
                                                        value={row.amount}
                                                    />
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    {rowAmount(row.allocations)}
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    {row.status ===
                                                    "in_approval" ? (
                                                        row.pendingAllocations &&
                                                        targetIds ? (
                                                            <MoneyValue
                                                                value={sumFixed(
                                                                    row.pendingAllocations
                                                                        .filter(
                                                                            (
                                                                                line,
                                                                            ) =>
                                                                                targetIds.has(
                                                                                    line.targetId,
                                                                                ),
                                                                        )
                                                                        .map(
                                                                            (
                                                                                line,
                                                                            ) =>
                                                                                line.amountGross,
                                                                        ),
                                                                    {
                                                                        maxScale: 2,
                                                                        outputScale: 2,
                                                                    },
                                                                )}
                                                            />
                                                        ) : (
                                                            "待确认"
                                                        )
                                                    ) : (
                                                        "—"
                                                    )}
                                                </TableCell>
                                                <TableCell
                                                    data-align="end"
                                                    className="whitespace-nowrap"
                                                >
                                                    <div className="inline-flex shrink-0 items-center justify-end gap-2 whitespace-nowrap">
                                                        {previewButton(
                                                            "receipt",
                                                            row.receiptId,
                                                            row.receiptNo,
                                                        )}
                                                        {row.status ===
                                                            "posted" &&
                                                        canRefundCustomer ? (
                                                            <Button
                                                                id={`sales-order-receipt-${toAutomationIdSegment(row.receiptId)}-refund`}
                                                                size="sm"
                                                                variant="ghost"
                                                                className={
                                                                    detailWorkspaceStyles.inlineLinkButton
                                                                }
                                                                render={
                                                                    <Link
                                                                        href={financeDocumentHref(
                                                                            "receipt",
                                                                            row.receiptId,
                                                                        )}
                                                                    />
                                                                }
                                                            >
                                                                办理退款
                                                            </Button>
                                                        ) : null}
                                                    </div>
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </DetailInlineTable>
                        )}
                        {receipts.data &&
                        (receipts.data.total > 20 || state.receiptPage > 1) ? (
                            <RecordPages
                                id="sales-order-receipts"
                                page={state.receiptPage}
                                total={receipts.data.total}
                                onPage={state.setReceiptPage}
                            />
                        ) : null}
                    </ReadState>
                </DetailWorkspaceSection>
            ) : null}

            <QuickPreviewSheet
                id="sales-order-finance-preview"
                open={state.preview != null}
                onOpenChange={(open) => {
                    if (!open) state.setPreview(null)
                }}
                title={
                    previewAccount
                        ? `应收子账 #${previewAccount.accountSeq}`
                        : (detail.data?.receipt?.receiptNo ??
                          detail.data?.invoice?.invoiceNo ??
                          "票款记录")
                }
                size={isReceivablePreview ? "preview" : "detail"}
                footer={
                    <div className="flex flex-wrap items-center justify-end gap-2">
                        <Button
                            id="sales-order-finance-preview-footer-close"
                            size="sm"
                            variant="outline"
                            onClick={() => state.setPreview(null)}
                        >
                            关闭
                        </Button>
                        {detail.data?.receipt?.status === "posted" &&
                        canRefundCustomer ? (
                            <Button
                                id="sales-order-finance-preview-footer-refund"
                                size="sm"
                                render={
                                    <Link
                                        href={financeDocumentHref(
                                            "receipt",
                                            detail.data.receipt.receiptId,
                                        )}
                                    />
                                }
                            >
                                前往发起退款
                                <ArrowUpRightIcon
                                    data-icon="inline-end"
                                    aria-hidden="true"
                                />
                            </Button>
                        ) : detail.data?.invoice?.invoiceKind === "blue" &&
                          detail.data.invoice.status === "registered" &&
                          canRedInvoice ? (
                            <Button
                                id="sales-order-finance-preview-footer-red-invoice"
                                size="sm"
                                render={
                                    <Link
                                        href={financeDocumentHref(
                                            "invoice",
                                            detail.data.invoice.invoiceId,
                                        )}
                                    />
                                }
                            >
                                前往发起红字发票
                                <ArrowUpRightIcon
                                    data-icon="inline-end"
                                    aria-hidden="true"
                                />
                            </Button>
                        ) : previewAccount &&
                          canRead("receivable_account:list") ? (
                            <Button
                                id="sales-order-finance-preview-footer-open-account"
                                size="sm"
                                variant="outline"
                                render={
                                    <Link
                                        href={financeDocumentHref(
                                            "receivable",
                                            previewAccount.accountId,
                                        )}
                                    />
                                }
                            >
                                在客户往来中打开
                                <ArrowUpRightIcon
                                    data-icon="inline-end"
                                    aria-hidden="true"
                                />
                            </Button>
                        ) : null}
                    </div>
                }
            >
                {detail.isPending ? (
                    <div
                        role="status"
                        aria-label="正在加载票款详情"
                        className={
                            isReceivablePreview
                                ? "space-y-3"
                                : "space-y-3 px-sheet-inline py-5"
                        }
                    >
                        <Skeleton className="h-16 w-full" />
                        <Skeleton className="h-24 w-full" />
                    </div>
                ) : detail.isError ? (
                    <BusinessFailureState
                        title="票款详情加载失败"
                        error={detail.error}
                        onRetry={() => void detail.refetch()}
                    />
                ) : previewAccount ? (
                    <ReceivableDetailBody
                        row={previewAccount}
                        className="space-y-6 text-body-compact"
                    />
                ) : detail.data?.receipt ? (
                    <ReceiptDetailBody row={detail.data.receipt} readOnly />
                ) : detail.data?.invoice ? (
                    <InvoiceDetailBody row={detail.data.invoice} />
                ) : (
                    <p
                        className={
                            isReceivablePreview
                                ? undefined
                                : "px-sheet-inline py-5"
                        }
                    >
                        未找到可查看的记录。
                    </p>
                )}
            </QuickPreviewSheet>
        </>
    )
}

function ReadState({
    pending,
    error,
    retry,
    children,
}: {
    pending: boolean
    error: unknown
    retry: () => void
    children: ReactNode
}) {
    if (pending)
        return (
            <div role="status" aria-label="正在加载记录" className="space-y-2">
                <Skeleton className="h-8 w-full" />
                <Skeleton className="h-8 w-3/4" />
            </div>
        )
    if (error)
        return (
            <BusinessFailureState
                title="记录加载失败"
                error={error}
                onRetry={retry}
            />
        )
    return children
}

function RecordPages({
    id,
    page,
    total,
    onPage,
}: {
    id: string
    page: number
    total: number
    onPage: (page: number) => void
}) {
    return (
        <div className="mt-3 flex items-center justify-end gap-2 text-xs text-muted-foreground">
            <span className="num">共 {total} 笔</span>
            {total > 20 || page > 1 ? (
                <>
                    <Button
                        id={`${id}-previous`}
                        size="sm"
                        variant="ghost"
                        className={detailWorkspaceStyles.subtleButton}
                        disabled={page === 1}
                        onClick={() => onPage(page - 1)}
                    >
                        上一页
                    </Button>
                    <span className="num">第 {page} 页</span>
                    <Button
                        id={`${id}-next`}
                        size="sm"
                        variant="ghost"
                        className={detailWorkspaceStyles.subtleButton}
                        disabled={page * 20 >= total}
                        onClick={() => onPage(page + 1)}
                    >
                        下一页
                    </Button>
                </>
            ) : null}
        </div>
    )
}

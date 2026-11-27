"use client"

import Link from "next/link"
import { useQuery } from "@tanstack/react-query"
import { ReceivableExcessBalances } from "./receivable-excess-balances"
import { CustomerSourceDocuments } from "./customer-source-documents"
import { ReceiptFiles } from "./receipt-files"
import { ReceiptPendingAllocations } from "./receipt-pending-allocations"
import { MoneyValue } from "@/components/business"
import {
    PreviewAmount,
    PreviewSection,
    PreviewFact,
    PostedRecordNote,
    PreviewNote,
} from "@/components/business/financial-preview"
import type { ApprovalCommandView } from "@/features/approval-workflow/types"
import { ApprovalReadonly } from "@/features/approval-workflow/components/approval-readonly"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { CustomerReceiptApprovalArea } from "@/features/customer-receivables/components/customer-receipt-approval-area"
import { CustomerRefundApprovalArea } from "@/features/customer-receivables/components/customer-refund-approval-area"
import { ReceiptReversalApprovalArea } from "@/features/customer-receivables/components/receipt-reversal-approval-area"
import { customerReceiptApprovalPhase } from "@/features/customer-receivables/lib/customer-receipt-approval"
import { customerRefundApprovalPhase } from "@/features/customer-receivables/lib/customer-refund-approval"
import { receiptReversalApprovalPhase } from "@/features/customer-receivables/lib/receipt-reversal-approval"
import type {
    AllocationLine,
    CustomerRefundRow,
    ReceiptReversalRow,
    ReceiptRow,
    ReceivableAccountRow,
    SalesInvoiceRow,
} from "@/features/customer-receivables/types"
import { apiGet } from "@/lib/api"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"

const bodyClassName =
    "min-h-0 flex-1 space-y-6 overflow-auto px-sheet-inline py-5 text-body-compact"

const receivableEntryLabels: Record<string, string> = {
    original: "原始应收",
    sales_change_delta: "销售变更差额",
    sales_return_reduction: "销售退货红字冲减",
    void_reduction: "作废冲减",
    refund: "退款",
    reversal: "冲正",
}

export function ReceivableDetailBody({
    row,
    className = bodyClassName,
}: {
    row: ReceivableAccountRow
    className?: string
}) {
    return (
        <div className={className}>
            <PreviewAmount label="待收金额（含税）" value={row.openTotal}>
                <span>
                    应收总额 <MoneyValue value={row.grossTotal} />
                </span>
                <span>
                    已核销回款 <MoneyValue value={row.settledTotal} />
                </span>
            </PreviewAmount>
            <ReceivableExcessBalances
                idPrefix={`customer-receivables-detail-${toAutomationIdSegment(row.accountId)}`}
                salesOrderId={row.salesOrderId}
                overSettledTotal={row.overSettledTotal}
                overInvoicedTotal={row.overInvoicedTotal}
                permissionLimited={row.permissionLimited}
            />
            <PreviewSection title="收款安排">
                <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
                    <PreviewFact label="到期日">
                        <span className="num">{row.dueDate}</span>
                        <span className="ml-2 text-xs text-muted-foreground">
                            {row.dueStateLabel}
                        </span>
                    </PreviewFact>
                    {row.customerName !== row.counterpartyPartyName ? (
                        <PreviewFact label="经营归属客户">
                            {row.customerName}
                        </PreviewFact>
                    ) : null}
                    <PreviewFact label="业务性质">
                        {row.businessTypeLabel}
                    </PreviewFact>
                </dl>
            </PreviewSection>
            <PreviewSection title="开票进度">
                <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
                    <PreviewFact label="待开票（含税）">
                        <MoneyValue value={row.openInvoiceableTotal} />
                    </PreviewFact>
                    <PreviewFact label="净已开票（含税）">
                        <MoneyValue value={row.invoicedTotal} />
                    </PreviewFact>
                </dl>
                <PreviewNote>开票与回款独立，已开票不代表已收款。</PreviewNote>
            </PreviewSection>
            <PreviewSection title="应收构成">
                {row.entries.length ? (
                    <ul className="divide-y divide-border">
                        {row.entries.map((entry) => (
                            <li
                                key={entry.entryId}
                                className="py-3 first:pt-0 last:pb-0"
                            >
                                <div className="flex items-baseline justify-between gap-5">
                                    <span>
                                        {receivableEntryLabels[
                                            entry.entryType
                                        ] ?? "应收调整"}
                                    </span>
                                    <span className="shrink-0">
                                        <span className="mr-1 text-muted-foreground">
                                            {entry.direction === "increase"
                                                ? "+"
                                                : "−"}
                                        </span>
                                        <MoneyValue value={entry.amountGross} />
                                    </span>
                                </div>
                                <p className="mt-1 text-xs text-muted-foreground">
                                    {entry.sourceLabel} · 到期{" "}
                                    <span className="num">{entry.dueDate}</span>
                                </p>
                            </li>
                        ))}
                    </ul>
                ) : (
                    <PreviewNote>暂无应收构成记录</PreviewNote>
                )}
            </PreviewSection>
        </div>
    )
}

/**
 * 客户回款详情。草稿展示绑定卡，运行中/终态嵌入通用审批区。
 */
export function ReceiptDetailBody({
    row,
    className = bodyClassName,
    readOnly = false,
    approvalActionsInFooter = false,
    workItemId,
    expectedTaskVersion,
    workItemAllowedActions,
    onDecisionApplied,
}: {
    row: ReceiptRow
    className?: string
    readOnly?: boolean
    approvalActionsInFooter?: boolean
    workItemId?: string
    expectedTaskVersion?: string
    workItemAllowedActions?: readonly string[]
    onDecisionApplied?: (view: ApprovalCommandView) => void
}) {
    const posted = row.status === "posted" || row.status === "reversed"
    return (
        <div className={className}>
            <PreviewAmount label="待核销回款" value={row.unallocatedAmount}>
                <span>
                    到账金额 <MoneyValue value={row.amount} />
                </span>
                <span>
                    已核销 <MoneyValue value={row.allocatedTotal} />
                </span>
            </PreviewAmount>
            <PreviewSection title="到账信息">
                <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
                    <PreviewFact label="到账时间">
                        <span className="num">
                            {formatDateTime(
                                row.receivedAt,
                                "full",
                                "passthrough",
                            )}
                        </span>
                    </PreviewFact>
                    <PreviewFact label="银行引用">
                        <span className="num">
                            {row.bankReferenceRestricted
                                ? "当前不可查看"
                                : row.bankReferenceMasked || "未填写"}
                        </span>
                    </PreviewFact>
                    {row.customerName !== row.counterpartyPartyName ? (
                        <PreviewFact label="经营归属客户">
                            {row.customerName}
                        </PreviewFact>
                    ) : null}
                </dl>
            </PreviewSection>
            <PreviewSection title="回款凭证">
                <ReceiptFiles receiptId={row.receiptId} />
            </PreviewSection>
            {posted ? (
                <>
                    <AllocationSection rows={row.allocations} />
                    <CustomerSourceDocuments
                        scope={{
                            entryIds: row.allocations.map(
                                (allocation) => allocation.targetId,
                            ),
                            counterpartyPartyId: row.counterpartyPartyId,
                        }}
                    />
                </>
            ) : (
                <ReceiptPendingAllocations row={row} />
            )}
            <PreviewSection title="审批记录">
                {readOnly ? (
                    <ApprovalReadonly
                        id={`receipt-${row.receiptId}`}
                        approval={row.approval}
                    />
                ) : (
                    <CustomerReceiptApprovalArea
                        presentation={
                            approvalActionsInFooter ? "timeline" : "default"
                        }
                        phase={customerReceiptApprovalPhase(
                            row.approval,
                            row.status === "in_approval"
                                ? "IN_APPROVAL"
                                : row.status,
                        )}
                        approval={row.approval}
                        documentId={row.receiptId}
                        documentVersion={row.baselineVersion}
                        workItemId={workItemId}
                        expectedTaskVersion={expectedTaskVersion}
                        workItemAllowedActions={workItemAllowedActions}
                        onDecisionApplied={onDecisionApplied}
                    />
                )}
            </PreviewSection>
            {posted ? (
                <PreviewNote>
                    已过账回款不可编辑或删除；纠错请办理退款或冲正。
                </PreviewNote>
            ) : null}
        </div>
    )
}

/**
 * 客户退款详情。草稿展示绑定卡，运行中/终态嵌入通用审批区。
 */
export function CustomerRefundDetailBody({
    row,
    className = bodyClassName,
    approvalActionsInFooter = false,
    workItemId,
    expectedTaskVersion,
    workItemAllowedActions,
    onDecisionApplied,
}: {
    row: CustomerRefundRow
    className?: string
    approvalActionsInFooter?: boolean
    workItemId?: string
    expectedTaskVersion?: string
    workItemAllowedActions?: readonly string[]
    onDecisionApplied?: (view: ApprovalCommandView) => void
}) {
    const profileQuery = useAccountProfileQuery()
    const canViewSalesReturns = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:list",
    )
    const canReadSalesReturnDetail = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:detail",
    )
    const linkedReturnCaseQuery = useQuery({
        queryKey: [
            ...queryKeyRoots.salesReturnCases,
            "detail",
            row.salesReturnCaseId ?? "",
        ],
        queryFn: () =>
            apiGet<{ id: string; return_no: string }>(
                `/admin/sales-return-cases/${encodeURIComponent(row.salesReturnCaseId ?? "")}`,
            ),
        enabled: Boolean(
            row.salesReturnCaseId &&
            !row.salesReturnNo &&
            canReadSalesReturnDetail,
        ),
        staleTime: 60_000,
    })
    const resolvedReturnNo =
        row.salesReturnNo ?? linkedReturnCaseQuery.data?.return_no
    const returnDetailHref = resolvedReturnNo
        ? `/sales/returns?tab=sales&q=${encodeURIComponent(resolvedReturnNo)}`
        : "/sales/returns?tab=sales"
    const posted = row.status === "posted" || row.status === "reversed"
    return (
        <div className={className}>
            <PreviewAmount label="退款金额" value={row.amount} />
            <PreviewSection title="原因说明">
                <p>{row.reasonText || "未填写原因"}</p>
                <PreviewNote>
                    退款时间：
                    {formatDateTime(row.occurredAt, "full", "passthrough")}
                </PreviewNote>
                {row.salesReturnCaseId ? (
                    <p className="text-xs text-muted-foreground">
                        已关联销售售后单
                        {resolvedReturnNo ? (
                            <span className="num ml-1 font-medium text-foreground">
                                {resolvedReturnNo}
                            </span>
                        ) : null}
                        {canViewSalesReturns ? (
                            <>
                                {" · "}
                                <Link
                                    id={`customer-refund-detail-return-link-${toAutomationIdSegment(row.refundId)}`}
                                    href={returnDetailHref}
                                    className="text-primary underline-offset-2 hover:underline"
                                >
                                    前往售后与异常查看
                                </Link>
                            </>
                        ) : null}
                    </p>
                ) : null}
            </PreviewSection>
            {!row.originalReceiptId ? (
                <CustomerSourceDocuments
                    scope={{
                        entryIds: row.originalReceivableEntryId
                            ? [row.originalReceivableEntryId]
                            : [],
                        customerId: row.customerId,
                    }}
                />
            ) : null}
            <PreviewSection title="审批记录">
                <CustomerRefundApprovalArea
                    presentation={
                        approvalActionsInFooter ? "timeline" : "default"
                    }
                    phase={customerRefundApprovalPhase(
                        row.approval,
                        row.status === "in_approval"
                            ? "IN_APPROVAL"
                            : row.status,
                    )}
                    approval={row.approval}
                    documentId={row.refundId}
                    documentVersion={row.baselineVersion}
                    workItemId={workItemId}
                    expectedTaskVersion={expectedTaskVersion}
                    workItemAllowedActions={workItemAllowedActions}
                    onDecisionApplied={onDecisionApplied}
                />
            </PreviewSection>
            {posted ? <PostedRecordNote /> : null}
        </div>
    )
}

/**
 * 回款冲正详情。草稿展示绑定卡，运行中/终态嵌入通用审批区。
 */
export function ReceiptReversalDetailBody({
    row,
    className = bodyClassName,
    approvalActionsInFooter = false,
    workItemId,
    expectedTaskVersion,
    workItemAllowedActions,
    onDecisionApplied,
}: {
    row: ReceiptReversalRow
    className?: string
    approvalActionsInFooter?: boolean
    workItemId?: string
    expectedTaskVersion?: string
    workItemAllowedActions?: readonly string[]
    onDecisionApplied?: (view: ApprovalCommandView) => void
}) {
    const posted = row.status === "posted" || row.status === "reversed"
    return (
        <div className={className}>
            <PreviewAmount label="冲正金额" value={row.amount} />
            <PreviewSection title="原因说明">
                <p>{row.reasonText || "未填写原因"}</p>
                <PreviewNote>
                    冲正时间：
                    {formatDateTime(row.occurredAt, "full", "passthrough")}
                </PreviewNote>
            </PreviewSection>
            <PreviewSection title="审批记录">
                <ReceiptReversalApprovalArea
                    presentation={
                        approvalActionsInFooter ? "timeline" : "default"
                    }
                    phase={receiptReversalApprovalPhase(
                        row.approval,
                        row.status === "in_approval"
                            ? "IN_APPROVAL"
                            : row.status,
                    )}
                    approval={row.approval}
                    documentId={row.reversalId}
                    documentVersion={row.baselineVersion}
                    workItemId={workItemId}
                    expectedTaskVersion={expectedTaskVersion}
                    workItemAllowedActions={workItemAllowedActions}
                    onDecisionApplied={onDecisionApplied}
                />
            </PreviewSection>
            {posted ? <PostedRecordNote /> : null}
        </div>
    )
}

/**
 * 发票详情。Invoice 为 NO_APPROVAL，只展示发票事实与分配明细，
 * 不嵌入绑定卡、决定弹窗、撤回或改派入口。
 */
export function InvoiceDetailBody({
    row,
    className = bodyClassName,
}: {
    row: SalesInvoiceRow
    className?: string
}) {
    return (
        <div className={className}>
            <PreviewAmount
                label="待分配金额（含税）"
                value={row.unallocatedAmount}
            >
                <span>
                    发票金额 <MoneyValue value={row.grossAmount} />
                </span>
                <span>
                    已分配 <MoneyValue value={row.allocatedTotal} />
                </span>
            </PreviewAmount>
            <PreviewSection title="发票资料">
                <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
                    <PreviewFact label="开票日期">
                        <span className="num">{row.invoiceDate}</span>
                    </PreviewFact>
                    <PreviewFact label="发票代码">
                        <span className="num">{row.invoiceCode || "—"}</span>
                    </PreviewFact>
                    <PreviewFact label="不含税金额">
                        {row.netAmount == null ? (
                            "未单独采集"
                        ) : (
                            <MoneyValue value={row.netAmount} />
                        )}
                    </PreviewFact>
                    <PreviewFact label="税额">
                        {row.taxAmount == null ? (
                            "未单独采集"
                        ) : (
                            <MoneyValue value={row.taxAmount} />
                        )}
                    </PreviewFact>
                </dl>
            </PreviewSection>
            <AllocationSection rows={row.allocations} />
            <CustomerSourceDocuments
                scope={{
                    accountIds: row.allocations.map(
                        (allocation) => allocation.targetId,
                    ),
                }}
            />
            <PreviewNote>
                开票分配独立于回款。已登记发票不可编辑或删除；纠错请办理红票。
            </PreviewNote>
        </div>
    )
}

function AllocationSection({ rows }: { rows: readonly AllocationLine[] }) {
    return (
        <PreviewSection title="核销去向">
            {rows.length ? (
                <ul className="divide-y divide-border">
                    {rows.map((allocation) => (
                        <li
                            key={allocation.allocationId}
                            className="py-3 first:pt-0 last:pb-0"
                        >
                            <div className="flex items-baseline justify-between gap-5">
                                <span className="min-w-0 break-words">
                                    {allocation.targetLabel}
                                </span>
                                <MoneyValue
                                    value={allocation.amountGross}
                                    className="shrink-0"
                                />
                            </div>
                            <p className="mt-1 text-xs text-muted-foreground">
                                {allocation.action === "REVERSE"
                                    ? "撤销核销"
                                    : "核销"}{" "}
                                ·{" "}
                                <span className="num">
                                    {formatDateTime(
                                        allocation.occurredAt,
                                        "full",
                                        "passthrough",
                                    )}
                                </span>
                            </p>
                        </li>
                    ))}
                </ul>
            ) : (
                <PreviewNote>尚未关联应收单据</PreviewNote>
            )}
        </PreviewSection>
    )
}

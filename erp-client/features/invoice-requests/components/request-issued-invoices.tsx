"use client"

import Link from "next/link"
import { useMemo } from "react"
import { ArrowUpRightIcon } from "lucide-react"

import {
    BusinessFailureState,
    DetailWorkspaceSection,
    MoneyValue,
    WorkspaceFactGroup,
    detailWorkspaceStyles,
} from "@/components/business"
import { StatusBadge, type StatusTone } from "@/components/ui/status-badge"
import type { InvoiceRequestIssuedInvoice } from "@/features/file-assets/api/business-finance-files"
import { FinancialFileList } from "@/features/file-assets/components/financial-file-list"
import { useInvoiceRequestInvoices } from "@/features/file-assets/hooks/business-finance-files"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { isResourceAuthorizationPending } from "@/lib/resource-authorization"
import { cn } from "@/lib/utils"

export type LinkedSalesReturnSummary = Readonly<{
    id: string
    returnNo: string
    statusLabel: string
}>

function invoiceStatusTone(row: InvoiceRequestIssuedInvoice): StatusTone {
    if (row.invoice_kind === "red") return "warning"
    if (row.status === "registered") return "success"
    return "neutral"
}

function invoiceDisplayNumber(row: InvoiceRequestIssuedInvoice): string {
    return row.invoice_no?.trim() || "附件登记"
}

function formatRegisteredAt(seconds: number): string | null {
    if (!Number.isFinite(seconds) || seconds <= 0) return null
    return formatDateTime(new Date(seconds * 1000).toISOString(), "default")
}

function invoiceDetailHref(invoiceId: string): string {
    return `/finance/customer-accounts?${new URLSearchParams({
        view: "invoice",
        previewKind: "invoice",
        previewId: invoiceId,
    }).toString()}`
}

/** 按开票申请维度展示已登记发票（含冲销红票）及附件在线预览与下载。 */
export function InvoiceRequestIssuedInvoices({
    requestId,
    enabled = true,
    idPrefix = "invoice-request-issued",
    canOpenInvoiceDetail = false,
    linkedSalesReturns = [],
    variant = "section",
    className,
}: {
    requestId: string
    enabled?: boolean
    idPrefix?: string
    canOpenInvoiceDetail?: boolean
    linkedSalesReturns?: readonly LinkedSalesReturnSummary[]
    variant?: "section" | "embedded" | "workspace"
    className?: string
}) {
    const { query, download, loadPreview } = useInvoiceRequestInvoices(
        requestId,
        enabled,
    )
    const records = useMemo(
        () => (query.isSuccess ? query.data : []),
        [query.data, query.isSuccess],
    )
    const displayNoById = useMemo(() => {
        const map = new Map<string, string>()
        for (const row of records) {
            map.set(row.invoice_id, invoiceDisplayNumber(row))
        }
        return map
    }, [records])

    const badge =
        records.length > 0 ? (
            <span className="num rounded-md bg-muted px-2 py-0.5 text-xs text-muted-foreground">
                共 {records.length} 张
            </span>
        ) : undefined

    const body = (
        <>
            {query.isPending ? (
                <p role="status" className="text-xs text-muted-foreground">
                    正在读取已开发票…
                </p>
            ) : isResourceAuthorizationPending(query.error) ? (
                <p role="status" className="text-xs text-muted-foreground">
                    发票资料授权正在准备中，稍后将自动刷新…
                </p>
            ) : query.isError ? (
                <BusinessFailureState
                    idPrefix={`${idPrefix}-error`}
                    title="已开发票读取失败"
                    error={query.error}
                    onRetry={() => void query.refetch()}
                />
            ) : records.length > 0 ? (
                <div className="divide-y divide-border/60 border-y border-border/60">
                    {records.map((row) => {
                        const invoiceSegment = toAutomationIdSegment(
                            row.invoice_id,
                        )
                        const registeredAt = formatRegisteredAt(row.created_at)
                        const originalNo = row.original_invoice_id
                            ? displayNoById.get(row.original_invoice_id)
                            : undefined
                        const metaParts: string[] = []
                        if (row.invoice_date) {
                            metaParts.push(`开票日期 ${row.invoice_date}`)
                        } else if (registeredAt) {
                            metaParts.push(`登记于 ${registeredAt}`)
                        }
                        if (row.invoice_code?.trim()) {
                            metaParts.push(
                                `发票代码 ${row.invoice_code.trim()}`,
                            )
                        }
                        if (row.invoice_kind === "red" && originalNo) {
                            metaParts.push(`冲销原票 ${originalNo}`)
                        }

                        return (
                            <article
                                key={row.invoice_id}
                                className="space-y-3 py-4 first:pt-3.5 last:pb-3.5"
                            >
                                <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-2">
                                    <div className="min-w-0 space-y-1">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <h3 className="num font-medium wrap-anywhere text-foreground">
                                                {invoiceDisplayNumber(row)}
                                            </h3>
                                            <span className="text-xs text-muted-foreground">
                                                {row.invoice_kind_label}
                                            </span>
                                            <StatusBadge
                                                label={row.status_label}
                                                tone={invoiceStatusTone(row)}
                                                appearance="text"
                                            />
                                        </div>
                                        {metaParts.length > 0 ? (
                                            <p className="num text-xs text-muted-foreground">
                                                {metaParts.join(" · ")}
                                            </p>
                                        ) : null}
                                        {row.net_amount != null &&
                                        row.tax_amount != null ? (
                                            <p className="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-xs text-muted-foreground">
                                                <span>
                                                    不含税{" "}
                                                    <MoneyValue
                                                        value={row.net_amount}
                                                        display="exact"
                                                        inheritColor
                                                    />
                                                </span>
                                                <span>
                                                    税额{" "}
                                                    <MoneyValue
                                                        value={row.tax_amount}
                                                        display="exact"
                                                        inheritColor
                                                    />
                                                </span>
                                            </p>
                                        ) : null}
                                    </div>
                                    <div className="ml-auto flex flex-wrap items-center justify-end gap-x-4 gap-y-2">
                                        <dl className="flex flex-wrap items-baseline justify-end gap-x-2 gap-y-1">
                                            <dt className="text-xs text-muted-foreground">
                                                {row.invoice_kind === "red"
                                                    ? "红冲金额"
                                                    : "含税金额"}
                                            </dt>
                                            <dd className="whitespace-nowrap">
                                                <MoneyValue
                                                    value={row.gross_amount}
                                                    display="exact"
                                                    emphasis="strong"
                                                />
                                            </dd>
                                        </dl>
                                        {canOpenInvoiceDetail ? (
                                            <Link
                                                id={`${idPrefix}-invoice-${invoiceSegment}-detail`}
                                                href={invoiceDetailHref(
                                                    row.invoice_id,
                                                )}
                                                className={cn(
                                                    "inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs font-medium",
                                                    detailWorkspaceStyles.inlineLinkButton,
                                                )}
                                            >
                                                <span>查看发票</span>
                                                <ArrowUpRightIcon
                                                    className="size-3.5"
                                                    aria-hidden="true"
                                                />
                                            </Link>
                                        ) : null}
                                    </div>
                                </div>
                                {row.status === "red_invoiced" ? (
                                    <p className="text-xs text-warning-soft-foreground">
                                        该蓝票已红冲，对外发送前请核对关联红票或新开发票。
                                    </p>
                                ) : null}
                                {(row.invoice_kind === "red" ||
                                    row.status === "red_invoiced") &&
                                linkedSalesReturns.length > 0 ? (
                                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                                        <span>关联销售售后单：</span>
                                        {linkedSalesReturns.map((ret) => (
                                            <Link
                                                key={ret.id}
                                                id={`${idPrefix}-invoice-${invoiceSegment}-return-${toAutomationIdSegment(ret.id)}`}
                                                href={`/sales/returns?tab=sales&q=${encodeURIComponent(ret.returnNo)}`}
                                                className="num inline-flex items-center gap-0.5 text-primary underline-offset-2 hover:underline"
                                            >
                                                <span>{ret.returnNo}</span>
                                                <ArrowUpRightIcon
                                                    className="size-3 shrink-0"
                                                    aria-hidden="true"
                                                />
                                            </Link>
                                        ))}
                                    </div>
                                ) : null}
                                {row.files.length > 0 ? (
                                    <FinancialFileList
                                        files={row.files}
                                        idPrefix={`${idPrefix}-file`}
                                        onDownload={(file) =>
                                            download.mutateAsync(file)
                                        }
                                        loadPreview={loadPreview}
                                        pendingAssetId={
                                            download.isPending
                                                ? download.variables
                                                      ?.file_asset_id
                                                : undefined
                                        }
                                        showDocumentNumber={false}
                                        density="compact"
                                    />
                                ) : (
                                    <p className="text-xs text-muted-foreground">
                                        未上传发票文件
                                    </p>
                                )}
                            </article>
                        )
                    })}
                </div>
            ) : (
                <p className="text-xs text-muted-foreground">
                    暂无关联的已开发票记录；如需核对整单历史开票，可前往关联销售单查看。
                </p>
            )}
        </>
    )

    if (variant === "section") {
        return (
            <DetailWorkspaceSection
                title="已开发票"
                width="full"
                badge={badge}
                className={className}
            >
                {body}
            </DetailWorkspaceSection>
        )
    }

    if (variant === "workspace") {
        return (
            <WorkspaceFactGroup
                title="已开发票"
                className={cn("border-b border-border/60 pb-4", className)}
                actions={badge}
            >
                {body}
            </WorkspaceFactGroup>
        )
    }

    return (
        <div className={cn("space-y-3", className)}>
            <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-section-title font-semibold tracking-tight text-foreground">
                    已开发票
                </h3>
                {badge}
            </div>
            {body}
        </div>
    )
}

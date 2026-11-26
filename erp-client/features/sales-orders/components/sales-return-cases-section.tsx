"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import {
    ArrowUpRightIcon,
    BanIcon,
    CheckIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    ChevronsLeftIcon,
    ChevronsRightIcon,
    CircleCheckIcon,
    CopyIcon,
    DownloadIcon,
    EyeIcon,
    FileTextIcon,
    InfoIcon,
    PlusIcon,
    RefreshCwIcon,
    RotateCcwIcon,
    TriangleAlertIcon,
} from "lucide-react"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailHint,
    DetailInlineTable,
    DetailWorkspaceFact,
    DetailWorkspaceFacts,
    DetailWorkspaceMeta,
    DetailWorkspaceSection,
    OptionCombobox,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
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
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import {
    downloadFileAsset,
    fetchFileAssetPreviewBlob,
} from "@/features/file-assets/api"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import type {
    SalesReturnCaseRow,
    SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnCompleteDialog,
    SalesReturnReshipDialog,
    SalesReturnVoidDialog,
    SalesReturnWarehouseInspectDialog,
} from "@/features/sales-orders/components/sales-return-case-action-dialogs"
import { SalesReturnCaseCreateDialog } from "@/features/sales-orders/components/sales-return-case-create-dialog"
import { useSalesReturnCasesQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatOccurredAt,
    isPositiveQty,
    qtyWithUnit,
} from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"
import { cn } from "@/lib/utils"

type SalesOrderLineMeta = {
    name: string
    spec?: string
    unitName?: string
}

type EvidencePreviewTarget = {
    assetId: string
    label: string
    fileName: string
}

const PAGE_SIZE_OPTIONS = [10, 20, 50] as const

function isEffectiveSalesOrder(order: SalesOrderDetailView): boolean {
    if (order.currentRevisionNo == null) return false
    const code = order.primaryStatus.code
    return (
        code !== "draft" &&
        code !== "voided" &&
        code !== "in_approval" &&
        code !== "rejected"
    )
}

function getCaseMarker(row: SalesReturnCaseRow) {
    if (row.status === "voided") {
        return {
            icon: BanIcon,
            className: "bg-neutral-soft text-muted-foreground",
        }
    }
    if (row.status === "completed") {
        return {
            icon: CircleCheckIcon,
            className: "bg-success-soft text-success-soft-foreground",
        }
    }
    if (row.resolutionMode === "reship") {
        return {
            icon: RefreshCwIcon,
            className: "bg-info-soft text-info-soft-foreground",
        }
    }
    return {
        icon: RotateCcwIcon,
        className: "bg-warning-soft text-warning-soft-foreground",
    }
}

function CopyReturnNoButton({
    id,
    returnNo,
}: {
    id: string
    returnNo: string
}) {
    const [copied, setCopied] = useState(false)
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

    useEffect(() => {
        return () => {
            if (timerRef.current) clearTimeout(timerRef.current)
        }
    }, [])

    const handleCopy = async () => {
        try {
            await navigator.clipboard.writeText(returnNo)
            setCopied(true)
            if (timerRef.current) clearTimeout(timerRef.current)
            timerRef.current = setTimeout(() => setCopied(false), 1500)
        } catch {
            toast.add({
                type: "error",
                title: "复制失败",
                description: "当前浏览器环境不允许写入剪贴板。",
            })
        }
    }

    return (
        <Button
            id={id}
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label={copied ? "已复制售后处理单号" : "复制售后处理单号"}
            title={copied ? "已复制" : "复制单号"}
            className="size-5 text-muted-foreground/75 hover:text-foreground"
            onClick={() => void handleCopy()}
        >
            {copied ? (
                <CheckIcon aria-hidden="true" className="size-3 text-success" />
            ) : (
                <CopyIcon aria-hidden="true" className="size-3" />
            )}
        </Button>
    )
}

function ReturnEvidencePreviewDialog({
    target,
    onClose,
}: {
    target: EvidencePreviewTarget | null
    onClose: () => void
}) {
    const [loading, setLoading] = useState(false)
    const [downloading, setDownloading] = useState(false)
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [previewUrl, setPreviewUrl] = useState<string | null>(null)
    const [mimeType, setMimeType] = useState<string>("")

    useEffect(() => {
        if (!target) {
            setPreviewUrl(null)
            setMimeType("")
            setErrorMessage(null)
            return
        }
        let cancelled = false
        let createdUrl: string | null = null
        setLoading(true)
        setErrorMessage(null)
        setPreviewUrl(null)
        setMimeType("")

        void fetchFileAssetPreviewBlob(target.assetId)
            .then((blob) => {
                if (cancelled) return
                createdUrl = URL.createObjectURL(blob)
                setPreviewUrl(createdUrl)
                setMimeType(blob.type || "")
            })
            .catch((error: unknown) => {
                if (cancelled) return
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "凭证预览加载失败，请尝试直接下载。",
                    ),
                )
            })
            .finally(() => {
                if (!cancelled) setLoading(false)
            })

        return () => {
            cancelled = true
            if (createdUrl) URL.revokeObjectURL(createdUrl)
        }
    }, [target])

    const handleDownload = async () => {
        if (!target || downloading) return
        setDownloading(true)
        try {
            await downloadFileAsset(target.assetId, target.fileName)
        } catch (error) {
            toast.add({
                type: "error",
                title: "下载凭证失败",
                description: getErrorMessage(error, "请稍后重试。"),
            })
        } finally {
            setDownloading(false)
        }
    }

    const isImage = mimeType.startsWith("image/")
    const isPdf = mimeType === "application/pdf"

    return (
        <Dialog
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) onClose()
            }}
        >
            <DialogContent
                size="xl"
                scroll="body"
                closeButtonId="sales-return-evidence-preview-close"
            >
                <DialogHeader>
                    <DialogTitle>{target?.label ?? "售后凭证预览"}</DialogTitle>
                    <DialogDescription>
                        可在线核对客户异常凭证或直接下载留存。
                    </DialogDescription>
                </DialogHeader>
                <DialogBody>
                    {loading ? (
                        <div className="space-y-3 py-4" aria-busy="true">
                            <span className="sr-only">正在加载凭证预览…</span>
                            <Skeleton className="h-72 w-full rounded-lg" />
                        </div>
                    ) : errorMessage ? (
                        <div className="rounded-md border-l-2 border-l-destructive bg-destructive-soft/45 px-3 py-2.5 text-xs text-destructive-soft-foreground">
                            {errorMessage}
                        </div>
                    ) : previewUrl && isImage ? (
                        <div className="flex justify-center rounded-lg bg-surface-sunken/50 p-3">
                            {/* eslint-disable-next-line @next/next/no-img-element */}
                            <img
                                src={previewUrl}
                                alt={target?.label ?? "售后凭证"}
                                className="max-h-96 w-auto rounded object-contain"
                            />
                        </div>
                    ) : previewUrl && isPdf ? (
                        <iframe
                            src={previewUrl}
                            title={target?.label ?? "PDF 售后凭证"}
                            className="h-96 w-full rounded-lg border border-border/60"
                        />
                    ) : (
                        <div className="flex flex-col items-center gap-2 py-10 text-center">
                            <FileTextIcon
                                aria-hidden="true"
                                className="size-8 text-muted-foreground"
                            />
                            <p className="text-body-compact text-muted-foreground">
                                当前文件类型暂不支持内嵌预览，请点击下方按钮下载查看。
                            </p>
                        </div>
                    )}
                </DialogBody>
                <DialogFooter>
                    <Button
                        id="sales-return-evidence-preview-cancel"
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={onClose}
                    >
                        关闭
                    </Button>
                    <Button
                        id="sales-return-evidence-preview-download"
                        type="button"
                        size="sm"
                        disabled={!target || downloading}
                        onClick={() => void handleDownload()}
                    >
                        <DownloadIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {downloading ? "下载中…" : "下载凭证"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

function SalesReturnCasesSkeleton() {
    return (
        <div
            className="divide-y divide-border/60 border-y border-border/60"
            aria-busy="true"
        >
            <span className="sr-only">正在加载售后处理单…</span>
            {[0, 1, 2].map((index) => (
                <div key={index} className="space-y-3 py-5">
                    <div className="flex items-start justify-between gap-4">
                        <div className="flex items-start gap-3">
                            <Skeleton className="size-8 shrink-0 rounded-lg" />
                            <div className="space-y-2">
                                <Skeleton className="h-4 w-44" />
                                <Skeleton className="h-3.5 w-64" />
                            </div>
                        </div>
                        <Skeleton className="h-8 w-24 rounded-md" />
                    </div>
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                        <Skeleton className="h-9 w-full rounded-md" />
                        <Skeleton className="h-9 w-full rounded-md sm:col-span-2" />
                    </div>
                </div>
            ))}
        </div>
    )
}

function SalesReturnCasesPagination({
    page,
    pageSize,
    total,
    onPageChange,
    onPageSizeChange,
}: {
    page: number
    pageSize: number
    total: number
    onPageChange: (nextPage: number) => void
    onPageSizeChange?: (nextPageSize: number) => void
}) {
    const pageCount = Math.max(1, Math.ceil(total / pageSize))
    const currentPage = Math.min(Math.max(1, page), pageCount)
    const needsPager = pageCount > 1

    return (
        <div
            data-slot="sales-return-cases-pagination"
            className={cn(
                "flex flex-wrap items-center gap-x-4 gap-y-2 py-3 text-xs",
                needsPager && "justify-between",
            )}
        >
            <div className="flex min-w-0 flex-wrap items-center gap-x-2 text-muted-foreground">
                {onPageSizeChange ? (
                    <span className="inline-flex items-center gap-2">
                        <OptionCombobox
                            id="sales-return-cases-page-size"
                            size="sm"
                            allowClear={false}
                            aria-label="每页记录数"
                            className="w-18"
                            value={String(pageSize)}
                            options={PAGE_SIZE_OPTIONS.map((size) => ({
                                value: String(size),
                                label: String(size),
                            }))}
                            onValueChange={(next) => {
                                if (!next) return
                                onPageSizeChange(Number(next))
                            }}
                        />
                        <span>条 / 页</span>
                    </span>
                ) : (
                    <span className="num">{pageSize} 条 / 页</span>
                )}
                <span aria-hidden="true">·</span>
                <span className="num">共 {total} 条</span>
                {needsPager ? null : (
                    <>
                        <span aria-hidden="true">·</span>
                        <span>已全部显示</span>
                    </>
                )}
            </div>

            {needsPager ? (
                <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                    <span className="num shrink-0 text-muted-foreground">
                        第 {currentPage} / {pageCount} 页
                    </span>
                    <div
                        role="group"
                        aria-label="翻页"
                        className="flex items-center gap-1"
                    >
                        <Button
                            id="sales-return-cases-first-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage <= 1}
                            aria-label="第一页"
                            onClick={() => onPageChange(1)}
                        >
                            <ChevronsLeftIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-prev-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage <= 1}
                            aria-label="上一页"
                            onClick={() => onPageChange(currentPage - 1)}
                        >
                            <ChevronLeftIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-next-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage >= pageCount}
                            aria-label="下一页"
                            onClick={() => onPageChange(currentPage + 1)}
                        >
                            <ChevronRightIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-last-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage >= pageCount}
                            aria-label="最后一页"
                            onClick={() => onPageChange(pageCount)}
                        >
                            <ChevronsRightIcon aria-hidden="true" />
                        </Button>
                    </div>
                </div>
            ) : null}
        </div>
    )
}

function SalesReturnCaseItem({
    row,
    lineMeta,
    showOrderLink,
    inOrderDetail,
    canReship,
    canInspect,
    canComplete,
    canVoid,
    onInspect,
    onReship,
    onComplete,
    onVoid,
    onPreviewEvidence,
    onNavigateSection,
}: {
    row: SalesReturnCaseRow
    lineMeta: ReadonlyMap<string, SalesOrderLineMeta>
    showOrderLink: boolean
    inOrderDetail: boolean
    canReship: boolean
    canInspect: boolean
    canComplete: boolean
    canVoid: boolean
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onVoid: (row: SalesReturnCaseRow) => void
    onPreviewEvidence: (target: EvidencePreviewTarget) => void
    onNavigateSection?: (section: "versions" | "receivable") => void
}) {
    const seg = toAutomationIdSegment(row.id)
    const isVoided = row.status === "voided"
    const isTerminal = row.status === "completed" || isVoided
    const isReship = row.resolutionMode === "reship"
    const hasRemainingReship = row.lines.some((line) =>
        isPositiveQty(line.remainingReshipQuantity),
    )
    const hasUninspected = row.lines.some(
        (line) => line.receivedQuantity == null,
    )
    const hasAnyExecution = row.lines.some(
        (line) =>
            line.receivedQuantity != null ||
            isPositiveQty(line.reshippedQuantity),
    )
    const showReship =
        canReship && !isTerminal && isReship && hasRemainingReship
    const showInspect =
        canInspect &&
        !isTerminal &&
        row.returnRoute === "company_warehouse" &&
        hasUninspected
    // 严格对齐后端 ensure_completable 前置条件，避免在未验收/未补发/直退未完结时展示必败按钮。
    const showComplete =
        canComplete &&
        !isTerminal &&
        row.returnRoute !== "direct_to_supplier" &&
        (row.returnRoute !== "company_warehouse" || !hasUninspected) &&
        (!isReship || !hasRemainingReship)
    // 严格对齐后端 ensure_voidable：已执行仓储验收/补发或已进入直退待财务阶段不可作废。
    const showVoid =
        canVoid &&
        !isTerminal &&
        !hasAnyExecution &&
        row.status !== "pending_finance"
    const hasPrimaryOperation = showInspect || showReship
    const hasActions = showInspect || showReship || showComplete || showVoid
    const showWarehouseColumns =
        row.returnRoute === "company_warehouse" ||
        row.lines.some((line) => line.receivedQuantity != null)

    const marker = getCaseMarker(row)
    const CaseIcon = marker.icon

    const metaItems: (React.ReactNode | false | null | undefined)[] = [
        <span
            key="return-no"
            className="inline-flex min-w-0 items-center gap-1"
        >
            <span>单号</span>
            <span className="num select-all break-all text-foreground/85">
                {row.returnNo}
            </span>
            <CopyReturnNoButton
                id={`sales-return-case-${seg}-copy-no`}
                returnNo={row.returnNo}
            />
        </span>,
        showOrderLink && row.customerName ? (
            <span key="customer" className="text-foreground/85">
                {row.customerName}
            </span>
        ) : null,
        showOrderLink ? (
            row.canViewSalesOrder ? (
                <Link
                    key="order-link"
                    id={`sales-return-case-${seg}-order-link`}
                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=returns`}
                    className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                >
                    <span className="num">
                        {row.salesOrderNo
                            ? `原销售单 ${row.salesOrderNo}`
                            : "查看原销售单"}
                    </span>
                    <ArrowUpRightIcon aria-hidden="true" className="size-3" />
                </Link>
            ) : row.salesOrderNo ? (
                <span
                    key="order-no"
                    id={`sales-return-case-${seg}-order-no`}
                    className="num text-muted-foreground"
                >
                    原销售单 {row.salesOrderNo}
                </span>
            ) : null
        ) : null,
        <span key="discovered" className="num">
            发现于{" "}
            {formatOccurredAt(new Date(row.discoveredAt * 1000).toISOString())}
        </span>,
    ]

    return (
        <li
            id={`sales-return-case-${seg}`}
            className={cn(
                "space-y-4 py-5 first:pt-4 last:pb-4",
                isVoided && "opacity-70",
            )}
        >
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2.5">
                <div className="flex min-w-0 flex-1 items-start gap-3">
                    <span
                        aria-hidden="true"
                        className={cn(
                            "mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg",
                            marker.className,
                        )}
                    >
                        <CaseIcon className="size-4" />
                    </span>

                    <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                            <h3 className="text-body-compact font-semibold text-foreground">
                                {row.caseTypeLabel}
                                <span
                                    aria-hidden="true"
                                    className="mx-1.5 font-normal text-muted-foreground/60"
                                >
                                    ·
                                </span>
                                {row.resolutionModeLabel}
                            </h3>
                            <BusinessStatusBadge
                                context="list"
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                        </div>

                        <DetailWorkspaceMeta items={metaItems} />
                    </div>
                </div>

                {hasActions ? (
                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                        {showInspect ? (
                            <Button
                                id={`sales-return-case-${seg}-inspect`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onInspect(row)}
                            >
                                仓储退货验收
                            </Button>
                        ) : null}
                        {showReship ? (
                            <Button
                                id={`sales-return-case-${seg}-reship`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onReship(row)}
                            >
                                执行补发 / 重做
                            </Button>
                        ) : null}
                        {showComplete ? (
                            <Button
                                id={`sales-return-case-${seg}-complete`}
                                type="button"
                                size="sm"
                                variant={
                                    hasPrimaryOperation ? "ghost" : "outline"
                                }
                                className={
                                    hasPrimaryOperation
                                        ? detailWorkspaceStyles.subtleButton
                                        : undefined
                                }
                                onClick={() => onComplete(row)}
                            >
                                确认结案
                            </Button>
                        ) : null}
                        {showVoid ? (
                            <Button
                                id={`sales-return-case-${seg}-void`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={
                                    detailWorkspaceStyles.quietDangerButton
                                }
                                onClick={() => onVoid(row)}
                            >
                                作废
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </div>

            <DetailWorkspaceFacts columns={3} ariaLabel="售后单摘要">
                <DetailWorkspaceFact
                    label="退货路径"
                    value={row.returnRouteLabel}
                />
                <DetailWorkspaceFact
                    label="异常说明"
                    value={row.reason.trim() || "—"}
                    span={2}
                />
                {row.evidenceAttachmentIds.length > 0 ? (
                    <DetailWorkspaceFact
                        label={`异常凭证（${row.evidenceAttachmentIds.length} 份）`}
                        span="full"
                        value={
                            <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                                {row.evidenceAttachmentIds.map(
                                    (assetId, index) => (
                                        <Button
                                            key={assetId}
                                            id={`sales-return-case-${seg}-evidence-${index + 1}`}
                                            type="button"
                                            size="xs"
                                            variant="outline"
                                            onClick={() =>
                                                onPreviewEvidence({
                                                    assetId,
                                                    label: `${row.returnNo} · 异常凭证 ${index + 1}`,
                                                    fileName: `${row.returnNo}-凭证-${index + 1}`,
                                                })
                                            }
                                        >
                                            <EyeIcon
                                                data-icon="inline-start"
                                                aria-hidden="true"
                                            />
                                            查看凭证 {index + 1}
                                        </Button>
                                    ),
                                )}
                            </div>
                        }
                    />
                ) : null}
            </DetailWorkspaceFacts>

            {row.returnRoute === "direct_to_supplier" &&
            row.status === "pending_procurement" &&
            row.lines.some((line) => !line.sourceDeliveryId) ? (
                <div
                    role="status"
                    className="flex items-start gap-2 rounded-md border-l-2 border-l-warning bg-warning-soft/45 px-3 py-2 text-xs text-warning-soft-foreground"
                >
                    <TriangleAlertIcon
                        aria-hidden="true"
                        className="mt-0.5 size-3.5 shrink-0"
                    />
                    <span>
                        该处理单缺少原发货批次，采购无法自动匹配供应商直退单。请核对商品后作废并从对应发货批次重新登记。
                    </span>
                </div>
            ) : null}

            {row.returnRoute === "direct_to_supplier" &&
            row.status === "pending_finance" ? (
                <div
                    role="status"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border-l-2 border-l-info bg-info-soft/45 px-3 py-2 text-xs text-info-soft-foreground"
                >
                    <div className="flex min-w-0 items-start gap-2">
                        <InfoIcon
                            aria-hidden="true"
                            className="mt-0.5 size-3.5 shrink-0"
                        />
                        <span>
                            供应商已确认收货。请前往原销售单办理减量改单及客户退款/红票，并跟进关联采购单退款或改单结案。
                        </span>
                    </div>
                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                        {inOrderDetail && onNavigateSection ? (
                            <>
                                <Button
                                    id={`sales-return-case-${seg}-goto-versions`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    onClick={() =>
                                        onNavigateSection("versions")
                                    }
                                >
                                    前往销售改单
                                </Button>
                                <Button
                                    id={`sales-return-case-${seg}-goto-receivable`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() =>
                                        onNavigateSection("receivable")
                                    }
                                >
                                    查看客户款票
                                </Button>
                            </>
                        ) : (
                            <>
                                <Link
                                    id={`sales-return-case-${seg}-goto-versions`}
                                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=versions`}
                                    className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                                >
                                    前往销售改单
                                    <ArrowUpRightIcon
                                        aria-hidden="true"
                                        className="size-3"
                                    />
                                </Link>
                                <span
                                    aria-hidden="true"
                                    className="text-border"
                                >
                                    ·
                                </span>
                                <Link
                                    id={`sales-return-case-${seg}-goto-receivable`}
                                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=receivable`}
                                    className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                                >
                                    查看客户款票
                                    <ArrowUpRightIcon
                                        aria-hidden="true"
                                        className="size-3"
                                    />
                                </Link>
                            </>
                        )}
                    </div>
                </div>
            ) : null}

            {row.lines.length > 0 ? (
                <DetailInlineTable
                    frame="none"
                    className="border-t border-border/50"
                >
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>商品明细</TableHead>
                                <TableHead data-align="end">申请数量</TableHead>
                                {isReship ? (
                                    <>
                                        <TableHead data-align="end">
                                            已补发
                                        </TableHead>
                                        <TableHead data-align="end">
                                            待补发
                                        </TableHead>
                                    </>
                                ) : null}
                                {showWarehouseColumns ? (
                                    <>
                                        <TableHead data-align="end">
                                            仓储实收
                                        </TableHead>
                                        <TableHead data-align="end">
                                            质检与入库
                                        </TableHead>
                                    </>
                                ) : null}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {row.lines.map((line, index) => {
                                const meta = lineMeta.get(line.salesOrderLineId)
                                const itemName =
                                    meta?.name ||
                                    line.productName ||
                                    (row.lines.length > 1
                                        ? `商品明细 ${index + 1}`
                                        : "商品明细")
                                const spec =
                                    (meta?.spec && meta.spec !== "无规格"
                                        ? meta.spec
                                        : undefined) ?? line.specification
                                const unitName = meta?.unitName ?? line.unit
                                const hasRemaining = isPositiveQty(
                                    line.remainingReshipQuantity,
                                )

                                return (
                                    <TableRow key={line.id}>
                                        <TableCell className="whitespace-normal">
                                            <div className="font-medium text-foreground">
                                                {itemName}
                                            </div>
                                            {spec ? (
                                                <div className="num mt-0.5 text-xs text-muted-foreground">
                                                    {spec}
                                                </div>
                                            ) : null}
                                        </TableCell>
                                        <TableCell
                                            data-align="end"
                                            className="num font-medium text-foreground"
                                        >
                                            {qtyWithUnit(
                                                line.requestedQuantity,
                                                unitName,
                                            )}
                                        </TableCell>
                                        {isReship ? (
                                            <>
                                                <TableCell
                                                    data-align="end"
                                                    className="num text-muted-foreground"
                                                >
                                                    {qtyWithUnit(
                                                        line.reshippedQuantity,
                                                        unitName,
                                                    )}
                                                </TableCell>
                                                <TableCell
                                                    data-align="end"
                                                    className={cn(
                                                        "num",
                                                        hasRemaining
                                                            ? "font-medium text-warning-soft-foreground"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {qtyWithUnit(
                                                        line.remainingReshipQuantity,
                                                        unitName,
                                                    )}
                                                </TableCell>
                                            </>
                                        ) : null}
                                        {showWarehouseColumns ? (
                                            <>
                                                <TableCell
                                                    data-align="end"
                                                    className={cn(
                                                        "num",
                                                        line.receivedQuantity !=
                                                            null
                                                            ? "text-foreground"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {line.receivedQuantity !=
                                                    null
                                                        ? qtyWithUnit(
                                                              line.receivedQuantity,
                                                              unitName,
                                                          )
                                                        : "待验收"}
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    {line.qualityResult ? (
                                                        <span className="inline-flex items-center justify-end gap-2">
                                                            <StatusBadge
                                                                appearance="quiet"
                                                                tone={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "success"
                                                                        : "destructive"
                                                                }
                                                                label={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "合格"
                                                                        : "不合格"
                                                                }
                                                            />
                                                            <span className="num text-xs text-muted-foreground">
                                                                入库{" "}
                                                                {qtyWithUnit(
                                                                    line.restockableQuantity ??
                                                                        "0",
                                                                    unitName,
                                                                )}
                                                            </span>
                                                        </span>
                                                    ) : (
                                                        <span className="text-xs text-muted-foreground">
                                                            —
                                                        </span>
                                                    )}
                                                </TableCell>
                                            </>
                                        ) : null}
                                    </TableRow>
                                )
                            })}
                        </TableBody>
                    </Table>
                </DetailInlineTable>
            ) : null}
        </li>
    )
}

export function SalesReturnCasesSection({
    order,
    statusFilter,
    returnNoSearch,
    showOrderLink = false,
    embedded = false,
    hasHeaderPrimaryAction = false,
    page = 1,
    pageSize = 50,
    onPageChange,
    onPageSizeChange,
    onNavigateSection,
}: {
    /** 传入销售单详情时按本单过滤并展示「登记履约异常 / 售后」入口；不传时用于全局售后处理列表。 */
    order?: SalesOrderDetailView
    statusFilter?: SalesReturnCaseStatus | ""
    returnNoSearch?: string
    showOrderLink?: boolean
    /** 嵌入列表工作台时省略外层分区标题与边框包装。 */
    embedded?: boolean
    /** 详情页头已占用唯一实心主按钮时，将分区建单按钮降级为次按钮。 */
    hasHeaderPrimaryAction?: boolean
    page?: number
    pageSize?: number
    onPageChange?: (page: number) => void
    onPageSizeChange?: (pageSize: number) => void
    onNavigateSection?: (section: "versions" | "receivable") => void
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "sales_return_case:list")
    const canCreate = hasPermission(permissions, "sales_return_case:create")
    const canReship = hasPermission(permissions, "sales_return_case:reship")
    const canInspect = hasPermission(permissions, "sales_return_case:inspect")
    const canComplete = hasPermission(permissions, "sales_return_case:complete")
    const canVoid = hasPermission(permissions, "sales_return_case:void")

    const query = useSalesReturnCasesQuery(
        {
            salesOrderId: order?.id,
            status: statusFilter,
            returnNo: returnNoSearch,
            page,
            pageSize,
        },
        canList,
    )

    const [createOpen, setCreateOpen] = useState(false)
    const [reshipTarget, setReshipTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [inspectTarget, setInspectTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [previewTarget, setPreviewTarget] =
        useState<EvidencePreviewTarget | null>(null)

    const { lineLabels, lineMeta } = useMemo(() => {
        const labels = new Map<string, string>()
        const meta = new Map<string, SalesOrderLineMeta>()
        if (order) {
            for (const line of order.lineItems) {
                labels.set(line.id, line.name)
                meta.set(line.id, {
                    name: line.name,
                    spec: line.sku,
                    unitName: line.unitName,
                })
            }
        }
        return { lineLabels: labels, lineMeta: meta }
    }, [order])

    if (profileQuery.isPending) {
        return embedded ? (
            <SalesReturnCasesSkeleton />
        ) : (
            <DetailWorkspaceSection
                width={order ? "form" : "full"}
                title="履约异常与售后处理"
            >
                <SalesReturnCasesSkeleton />
            </DetailWorkspaceSection>
        )
    }

    if (!canList) {
        const denied = (
            <p className="text-xs text-muted-foreground">
                当前账号没有查看售后处理单的权限。
            </p>
        )
        return embedded ? (
            denied
        ) : (
            <DetailWorkspaceSection width="form" title="履约异常与售后处理">
                {denied}
            </DetailWorkspaceSection>
        )
    }

    const items = query.data?.items ?? []
    const totalCount = query.data?.total ?? items.length
    const canShowCreateButton = Boolean(
        order &&
        isEffectiveSalesOrder(order) &&
        canCreate &&
        order.nature === "physical_service",
    )

    const body = (
        <>
            {query.isPending ? (
                <SalesReturnCasesSkeleton />
            ) : query.isError ? (
                <BusinessFailureState
                    title="售后处理单加载失败"
                    error={query.error}
                    action={
                        <Button
                            id="sales-return-cases-retry"
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => void query.refetch()}
                        >
                            重试
                        </Button>
                    }
                />
            ) : items.length === 0 ? (
                <BusinessEmptyState
                    kind="no-data"
                    title="暂无履约异常或售后处理单"
                    description={
                        order
                            ? "如客户反馈短少、拒收、破损退货或服务不通过，可在此登记处理单。"
                            : "当前筛选条件下没有待处理或历史售后单。"
                    }
                />
            ) : (
                <>
                    <ul className="divide-y divide-border/75 border-y border-border/75">
                        {items.map((row) => (
                            <SalesReturnCaseItem
                                key={row.id}
                                row={row}
                                lineMeta={lineMeta}
                                showOrderLink={showOrderLink}
                                inOrderDetail={Boolean(order)}
                                canReship={canReship}
                                canInspect={canInspect}
                                canComplete={canComplete}
                                canVoid={canVoid}
                                onInspect={setInspectTarget}
                                onReship={setReshipTarget}
                                onComplete={setCompleteTarget}
                                onVoid={setVoidTarget}
                                onPreviewEvidence={setPreviewTarget}
                                onNavigateSection={onNavigateSection}
                            />
                        ))}
                    </ul>
                    {onPageChange ? (
                        <SalesReturnCasesPagination
                            page={page}
                            pageSize={pageSize}
                            total={totalCount}
                            onPageChange={onPageChange}
                            onPageSizeChange={onPageSizeChange}
                        />
                    ) : null}
                </>
            )}

            {order ? (
                <SalesReturnCaseCreateDialog
                    open={createOpen}
                    onOpenChange={setCreateOpen}
                    order={order}
                    onCreated={(created) =>
                        toast.add({
                            type: "success",
                            title: "已登记履约异常 / 售后处理单",
                            description: `处理单号 ${created.returnNo}（${created.resolutionModeLabel}）。`,
                        })
                    }
                />
            ) : null}

            <SalesReturnReshipDialog
                target={reshipTarget}
                lineLabels={lineLabels}
                onClose={() => setReshipTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "补发 / 重做已执行",
                        description: `${updated.returnNo} 已登记补发并唤醒客户验收。`,
                    })
                }
            />

            <SalesReturnWarehouseInspectDialog
                target={inspectTarget}
                lineLabels={lineLabels}
                onClose={() => setInspectTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "仓储退货验收已完成",
                        description: `${updated.returnNo} 合格退货数量已计入仓库可用库存。`,
                    })
                }
            />

            <SalesReturnCompleteDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已结案",
                        description: `${updated.returnNo} 状态已更新为已完成。`,
                    })
                }
            />

            <SalesReturnVoidDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已作废",
                        description: `${updated.returnNo} 已作废，原履约批次可验收数量已恢复。`,
                    })
                }
            />

            <ReturnEvidencePreviewDialog
                target={previewTarget}
                onClose={() => setPreviewTarget(null)}
            />
        </>
    )

    if (embedded) {
        return <div className="min-w-0 space-y-2">{body}</div>
    }

    return (
        <DetailWorkspaceSection
            width={order ? "form" : "full"}
            title="履约异常与售后处理"
            badge={
                <div className="inline-flex items-center gap-1">
                    {totalCount > 0 ? (
                        <span className="num rounded-md bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                            {totalCount}
                        </span>
                    ) : null}
                    <DetailHint
                        id="sales-return-cases-rule-hint"
                        label="履约异常与售后处理规则"
                    >
                        短少、拒收、退货与服务不通过独立建单；补发完成后自动唤醒客户验收，退回公司仓由仓储验收合格后重新入库。
                    </DetailHint>
                </div>
            }
            actions={
                canShowCreateButton ? (
                    <Button
                        id="sales-return-cases-open-create"
                        type="button"
                        size="sm"
                        variant={hasHeaderPrimaryAction ? "outline" : "default"}
                        onClick={() => setCreateOpen(true)}
                    >
                        <PlusIcon data-icon="inline-start" aria-hidden="true" />
                        登记履约异常 / 售后
                    </Button>
                ) : undefined
            }
        >
            {body}
        </DetailWorkspaceSection>
    )
}

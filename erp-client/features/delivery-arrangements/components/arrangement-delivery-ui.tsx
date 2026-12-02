"use client"

import * as React from "react"
import {
    CheckIcon,
    ChevronRightIcon,
    CopyIcon,
    LockIcon,
    MapPinIcon,
    TriangleAlertIcon,
} from "lucide-react"

import { detailWorkspaceStyles } from "@/components/business"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type { SalesArrangementState } from "../hooks/use-sales-arrangement"
import {
    formatArrangementQuantity,
    formatCopyableAddress,
    type DerivedAddressGroup,
    type DerivedArrangementLine,
} from "../lib/arrangement-model"
import type { ArrangementDetailViewMode } from "./arrangement-detail-sheet"

function useCopyAddressAction() {
    const [copiedKey, setCopiedKey] = React.useState<string | null>(null)
    const timerRef = React.useRef<number | null>(null)

    React.useEffect(() => {
        return () => {
            if (timerRef.current != null) {
                window.clearTimeout(timerRef.current)
            }
        }
    }, [])

    const copy = React.useCallback(
        (
            copyId: string,
            target: { recipient: string; phone: string; fullAddress: string },
        ) => {
            const text = formatCopyableAddress(target)
            if (!text || typeof navigator === "undefined") return
            void navigator.clipboard
                ?.writeText(text)
                .then(() => {
                    setCopiedKey(copyId)
                    if (timerRef.current != null) {
                        window.clearTimeout(timerRef.current)
                    }
                    timerRef.current = window.setTimeout(() => {
                        setCopiedKey(null)
                    }, 1800)
                    toast.add({
                        title: "收货地址已复制",
                        description: `${target.recipient} · ${target.phone}`,
                        type: "success",
                        timeout: 2200,
                    })
                })
                .catch(() => {
                    toast.add({
                        title: "复制失败",
                        description:
                            "当前浏览器未授予剪贴板权限，请手动选中复制。",
                        type: "warning",
                        timeout: 3000,
                    })
                })
        },
        [],
    )

    return { copiedKey, copy }
}

/** 概览「交易约定」内的轻量收货安排摘要，引导进入「交付与验收」查看或处理。 */
export function ArrangementOverviewFieldValue({
    salesOrderId,
    arrangement,
    onOpenFulfillment,
}: {
    salesOrderId: string
    arrangement: SalesArrangementState
    onOpenFulfillment?: () => void
}) {
    const orderSeg = toAutomationIdSegment(salesOrderId)
    const idPrefix = `sales-overview-arrangement-${orderSeg}`

    if (arrangement.query.isPending) {
        return <span className="text-xs text-muted-foreground">正在读取…</span>
    }

    if (arrangement.query.isError) {
        return (
            <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                <span className="text-xs text-muted-foreground">暂不可用</span>
                <Button
                    id={`${idPrefix}-retry`}
                    type="button"
                    variant="link"
                    size="xs"
                    className="h-auto px-0 py-0 text-xs font-normal text-primary"
                    onClick={() => void arrangement.query.refetch()}
                >
                    重试
                </Button>
            </div>
        )
    }

    const { data, summary } = arrangement
    if (!data || !summary || summary.totalLines === 0) {
        return <span>—</span>
    }

    const jumpAction = (label: string) =>
        onOpenFulfillment ? (
            <Button
                id={`${idPrefix}-open`}
                type="button"
                variant="link"
                size="xs"
                className="h-auto shrink-0 gap-0.5 px-0 py-0 text-xs font-normal text-primary"
                onClick={onOpenFulfillment}
            >
                {label}
                <ChevronRightIcon
                    aria-hidden="true"
                    className="size-3 shrink-0"
                />
            </Button>
        ) : null

    if (data.source_changed) {
        return (
            <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <StatusBadge tone="warning" label="待核对" />
                    {jumpAction("前往核对")}
                </div>
                <p className="text-xs text-muted-foreground">
                    销售内容已更新，请重新核对收货安排
                </p>
            </div>
        )
    }

    if (summary.overallStatus === "unset") {
        return (
            <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <StatusBadge tone="warning" label="待补地址" />
                    {jumpAction("前往补充")}
                </div>
                <p className="num text-xs text-muted-foreground">
                    共 {summary.totalLines} 项商品暂未填写收货地址
                </p>
            </div>
        )
    }

    if (summary.overallStatus === "partial") {
        return (
            <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <StatusBadge
                        tone="warning"
                        label={`待补 ${summary.pendingLineCount} 项`}
                    />
                    {jumpAction("前往补充")}
                </div>
                <p className="num text-xs text-muted-foreground">
                    已配 {summary.uniqueAddressCount} 个地址
                    {summary.shippedLineCount > 0
                        ? ` · ${summary.shippedLineCount} 项含已发`
                        : ""}
                </p>
            </div>
        )
    }

    if (summary.unifiedDestination) {
        const dest = summary.unifiedDestination
        const preview = [dest.recipient, dest.regionName || dest.address]
            .filter(Boolean)
            .join(" · ")
        return (
            <div className="space-y-0.5">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                    <span
                        className="min-w-0 truncate"
                        title={dest.fullAddress || preview}
                    >
                        {preview || "统一收货"}
                    </span>
                    {jumpAction("查看")}
                </div>
                <p className="num text-xs text-muted-foreground">
                    已配齐 · 统一发往 1 个地址
                    {dest.hasShipped ? " · 含已发" : ""}
                </p>
            </div>
        )
    }

    return (
        <div className="space-y-0.5">
            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <span className="num">
                    分送 {summary.uniqueAddressCount} 个地址
                </span>
                {jumpAction("查看")}
            </div>
            <p className="num text-xs text-muted-foreground">
                已配齐 · 共 {summary.totalLines} 项商品
                {summary.shippedLineCount > 0
                    ? ` · ${summary.shippedLineCount} 项含已发`
                    : ""}
            </p>
        </div>
    )
}

/** 交付分区表头动作：调整/补充收货安排 + 打开全部地址明细抽屉。 */
export function ArrangementDeliveryHeaderActions({
    salesOrderId,
    arrangement,
    canEdit,
    onRequestEdit,
    onOpenAllAddresses,
}: {
    salesOrderId: string
    arrangement: SalesArrangementState
    canEdit: boolean
    onRequestEdit: () => void
    onOpenAllAddresses: (view: ArrangementDetailViewMode) => void
}) {
    const { enabled, data, summary } = arrangement
    if (!enabled || !data || !summary || summary.totalLines === 0) return null

    const idPrefix = `sales-arrangement-${toAutomationIdSegment(salesOrderId)}`
    const editable = canEdit && !data.blocked_reason
    const isTrivialSingle = Boolean(
        summary.unifiedDestination &&
        summary.totalLines === 1 &&
        summary.totalShippedCount === 0,
    )
    const showDetailAction =
        !isTrivialSingle &&
        (summary.totalAllocationCount > 0 || summary.totalShippedCount > 0)

    if (!editable && !showDetailAction) return null

    return (
        <>
            {showDetailAction ? (
                <Button
                    id={`${idPrefix}-open-all`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.subtleButton}
                    onClick={() =>
                        onOpenAllAddresses(
                            summary.uniqueAddressCount > 1
                                ? "address"
                                : "product",
                        )
                    }
                >
                    {summary.uniqueAddressCount > 0 ? (
                        <>
                            查看全部地址
                            <span className="num text-muted-foreground">
                                ({summary.uniqueAddressCount})
                            </span>
                        </>
                    ) : (
                        "查看地址明细"
                    )}
                    <ChevronRightIcon
                        data-icon="inline-end"
                        aria-hidden="true"
                    />
                </Button>
            ) : null}
            {editable ? (
                <Button
                    id={`${idPrefix}-adjust`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.subtleButton}
                    onClick={onRequestEdit}
                >
                    <MapPinIcon data-icon="inline-start" aria-hidden="true" />
                    {summary.overallStatus === "complete"
                        ? "调整安排"
                        : "补充地址"}
                </Button>
            ) : null}
        </>
    )
}

/** 交付明细表上方的紧凑收货安排状态栏与异常提醒。 */
export function ArrangementDeliveryBanner({
    salesOrderId,
    arrangement,
    canEdit,
    onRequestEdit,
}: {
    salesOrderId: string
    arrangement: SalesArrangementState
    canEdit: boolean
    onRequestEdit: () => void
}) {
    const { copiedKey, copy } = useCopyAddressAction()
    const idPrefix = `sales-arrangement-${toAutomationIdSegment(salesOrderId)}`

    if (!arrangement.enabled) return null

    if (arrangement.query.isPending) {
        return (
            <p role="status" className="text-xs text-muted-foreground">
                正在读取当前收货安排…
            </p>
        )
    }

    if (arrangement.query.isError) {
        return (
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-lg border border-border/75 bg-surface-sunken/35 px-3.5 py-2.5 text-body-compact text-muted-foreground">
                <span>
                    当前收货安排暂不可用：
                    {getErrorMessage(
                        arrangement.query.error,
                        "请点击重新读取。",
                    )}
                </span>
                <Button
                    id={`${idPrefix}-retry`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.subtleButton}
                    onClick={() => void arrangement.query.refetch()}
                >
                    重新读取
                </Button>
            </div>
        )
    }

    const { data, summary } = arrangement
    if (!data || !summary || summary.totalLines === 0) return null

    const editable = canEdit && !data.blocked_reason
    const footnote =
        data.registered_packages > 0
            ? `进行中发货任务已登记 ${data.registered_packages} 个包裹；改址需重新核对受影响包裹，已发包裹保持原地址`
            : summary.totalShippedCount > 0
              ? "已发包裹保持原地址；未发部分可在履约前继续补充或调整"
              : editable
                ? "调整收货安排不影响销售审批版本"
                : null

    return (
        <div className="space-y-2">
            {data.blocked_reason ? (
                <div
                    role="alert"
                    className="flex items-start gap-2 rounded-lg border border-warning-border bg-warning-soft/70 px-3.5 py-2.5 text-body-compact text-warning-soft-foreground"
                >
                    <TriangleAlertIcon
                        aria-hidden="true"
                        className="mt-0.5 size-4 shrink-0"
                    />
                    <span>{data.blocked_reason}</span>
                </div>
            ) : null}

            {data.source_changed ? (
                <div
                    role="status"
                    className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-lg border border-warning-border bg-warning-soft/70 px-3.5 py-2.5 text-body-compact text-warning-soft-foreground"
                >
                    <div className="flex min-w-0 items-center gap-2">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-4 shrink-0"
                        />
                        <span>销售内容已有更新，请重新核对当前收货安排。</span>
                    </div>
                    {editable ? (
                        <Button
                            id={`${idPrefix}-review-source-changed`}
                            type="button"
                            variant="ghost"
                            size="sm"
                            className={detailWorkspaceStyles.subtleButton}
                            onClick={onRequestEdit}
                        >
                            核对安排
                        </Button>
                    ) : null}
                </div>
            ) : null}

            {summary.overallStatus === "unset" ? (
                <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-lg border border-warning-border bg-warning-soft/75 px-3.5 py-2.5 text-body-compact text-warning-soft-foreground">
                    <div className="flex min-w-0 items-center gap-2">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-4 shrink-0"
                        />
                        <span className="num">
                            暂未安排收货地址 · 共 {summary.totalLines}{" "}
                            项商品待补，补齐后可安排发货。
                        </span>
                    </div>
                    {editable ? (
                        <Button
                            id={`${idPrefix}-empty-setup`}
                            type="button"
                            variant="ghost"
                            size="sm"
                            className={detailWorkspaceStyles.subtleButton}
                            onClick={onRequestEdit}
                        >
                            <MapPinIcon
                                data-icon="inline-start"
                                aria-hidden="true"
                            />
                            补充收货地址
                        </Button>
                    ) : null}
                </div>
            ) : summary.overallStatus === "partial" ? (
                <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-lg border border-warning-border bg-warning-soft/75 px-3.5 py-2.5 text-body-compact text-warning-soft-foreground">
                    <div className="flex min-w-0 items-center gap-2">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-4 shrink-0"
                        />
                        <span className="num">
                            收货安排待补 · 还有 {summary.pendingLineCount}{" "}
                            项商品未补齐地址
                            {summary.uniqueAddressCount > 0
                                ? ` · 已配 ${summary.uniqueAddressCount} 个地址`
                                : ""}
                            {summary.shippedLineCount > 0
                                ? ` · ${summary.shippedLineCount} 项含已发`
                                : ""}
                        </span>
                    </div>
                    {editable ? (
                        <Button
                            id={`${idPrefix}-partial-setup`}
                            type="button"
                            variant="ghost"
                            size="sm"
                            className={detailWorkspaceStyles.subtleButton}
                            onClick={onRequestEdit}
                        >
                            <MapPinIcon
                                data-icon="inline-start"
                                aria-hidden="true"
                            />
                            补充地址
                        </Button>
                    ) : null}
                </div>
            ) : summary.unifiedDestination ? (
                <UnifiedDestinationStrip
                    idPrefix={idPrefix}
                    dest={summary.unifiedDestination}
                    footnote={footnote}
                    copiedKey={copiedKey}
                    onCopy={copy}
                />
            ) : (
                <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 rounded-lg border border-border/75 bg-surface-sunken/35 px-3.5 py-2.5">
                    <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1">
                        <StatusBadge
                            tone="success"
                            appearance="quiet"
                            label="收货安排已配齐"
                        />
                        <span className="num text-xs text-muted-foreground">
                            分送 {summary.uniqueAddressCount} 个收货地址 · 共{" "}
                            {summary.totalLines} 项商品
                            {summary.singleUnitTotals
                                ? ` · 合计 ${formatArrangementQuantity(summary.singleUnitTotals.total, summary.singleUnitTotals.unit)}`
                                : ""}
                            {summary.shippedLineCount > 0
                                ? ` · ${summary.shippedLineCount} 项含已发`
                                : ""}
                        </span>
                    </div>
                    {footnote ? (
                        <span className="text-xs text-muted-foreground">
                            {footnote}
                        </span>
                    ) : null}
                </div>
            )}
        </div>
    )
}

function UnifiedDestinationStrip({
    idPrefix,
    dest,
    footnote,
    copiedKey,
    onCopy,
}: {
    idPrefix: string
    dest: DerivedAddressGroup
    footnote: string | null
    copiedKey: string | null
    onCopy: (
        copyId: string,
        target: { recipient: string; phone: string; fullAddress: string },
    ) => void
}) {
    const isCopied = copiedKey === dest.key
    return (
        <div className="space-y-1.5 rounded-lg border border-border/75 bg-surface-sunken/35 px-3.5 py-2.5">
            <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <MapPinIcon
                            aria-hidden="true"
                            className="size-3.5 shrink-0 text-primary"
                        />
                        <span className="font-medium text-foreground">
                            {dest.recipient}
                        </span>
                        <span className="num text-muted-foreground">
                            {dest.phone}
                        </span>
                        <span className="rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground">
                            全单统一收货
                        </span>
                        <StatusBadge
                            tone="success"
                            appearance="quiet"
                            label="已配齐"
                        />
                        {dest.hasShipped ? (
                            <StatusBadge
                                tone="info"
                                appearance="quiet"
                                icon={LockIcon}
                                label="含已发"
                            />
                        ) : null}
                    </div>
                    <p className="pl-5.5 break-words text-body-compact text-foreground/90">
                        {dest.fullAddress}
                    </p>
                </div>

                <Button
                    id={`${idPrefix}-unified-copy`}
                    type="button"
                    variant="ghost"
                    size="xs"
                    className={detailWorkspaceStyles.quietButton}
                    onClick={() => onCopy(dest.key, dest)}
                >
                    {isCopied ? (
                        <>
                            <CheckIcon
                                aria-hidden="true"
                                className="size-3 text-success"
                            />
                            已复制
                        </>
                    ) : (
                        <>
                            <CopyIcon aria-hidden="true" className="size-3" />
                            复制地址
                        </>
                    )}
                </Button>
            </div>
            {footnote ? (
                <p className="pl-5.5 text-xs text-muted-foreground">
                    {footnote}
                </p>
            ) : null}
        </div>
    )
}

/** 交付明细表行内实时收货安排摘要：替代旧商业版本快照，点击下钻单品抽屉或直接补地址。 */
export function ArrangementLineInlineSummary({
    salesOrderId,
    line,
    unifiedDestination,
    editable,
    onInspectLine,
    onRequestEdit,
}: {
    salesOrderId: string
    line: DerivedArrangementLine
    unifiedDestination?: DerivedAddressGroup
    editable: boolean
    onInspectLine: (lineId: string) => void
    onRequestEdit: (lineId: string) => void
}) {
    const prefix = `sales-arrangement-${toAutomationIdSegment(salesOrderId)}-line-${toAutomationIdSegment(line.lineId)}`

    if (unifiedDestination) {
        if (line.hasShipped) {
            return (
                <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5">
                    <Button
                        id={`${prefix}-inspect`}
                        type="button"
                        variant="link"
                        size="sm"
                        className="h-auto max-w-full justify-start gap-1 px-0 py-0 text-left text-xs font-normal text-primary/90 hover:text-primary"
                        onClick={() => onInspectLine(line.lineId)}
                    >
                        <MapPinIcon
                            aria-hidden="true"
                            className="size-3 shrink-0"
                        />
                        <span className="num min-w-0 truncate">
                            全单统一收货 · 已发{" "}
                            {formatArrangementQuantity(
                                line.shippedQuantity,
                                line.unit,
                            )}
                        </span>
                        <ChevronRightIcon
                            aria-hidden="true"
                            className="size-3 shrink-0 opacity-75"
                        />
                    </Button>
                </div>
            )
        }
        return (
            <span className="mt-1 inline-flex items-center gap-1 text-xs text-muted-foreground">
                <MapPinIcon aria-hidden="true" className="size-3 shrink-0" />
                同上方全单统一收货
            </span>
        )
    }

    if (line.allocations.length === 0) {
        return (
            <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
                <span className="num inline-flex items-center gap-1 font-medium text-warning-soft-foreground">
                    <TriangleAlertIcon
                        aria-hidden="true"
                        className="size-3 shrink-0"
                    />
                    待补收货地址（
                    {formatArrangementQuantity(line.pendingQuantity, line.unit)}
                    ）
                </span>
                {editable ? (
                    <Button
                        id={`${prefix}-fill`}
                        type="button"
                        variant="link"
                        size="xs"
                        className="h-auto px-0 py-0 text-xs font-medium text-primary"
                        onClick={() => onRequestEdit(line.lineId)}
                    >
                        补充地址
                    </Button>
                ) : null}
                {line.unmatchedShipped.length > 0 ? (
                    <Button
                        id={`${prefix}-shipped-snapshot`}
                        type="button"
                        variant="link"
                        size="xs"
                        className="h-auto gap-0.5 px-0 py-0 text-xs font-normal text-muted-foreground hover:text-foreground"
                        onClick={() => onInspectLine(line.lineId)}
                    >
                        含已发快照
                        <ChevronRightIcon
                            aria-hidden="true"
                            className="size-3 shrink-0"
                        />
                    </Button>
                ) : null}
            </div>
        )
    }

    const first = line.allocations[0]
    const singleAddress = line.allocations.length === 1 && first != null
    const triggerText = singleAddress
        ? [first.recipient, first.regionName || first.address]
              .filter(Boolean)
              .join(" · ")
        : `分送 ${line.allocations.length} 个地址${line.recipientPreview ? ` · ${line.recipientPreview}` : ""}`

    return (
        <div className="mt-1 space-y-0.5">
            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <Button
                    id={`${prefix}-inspect`}
                    type="button"
                    variant="link"
                    size="sm"
                    title={singleAddress ? first.fullAddress : undefined}
                    aria-label={`查看${line.itemName}的收货安排，共${line.allocations.length}个地址`}
                    className="h-auto max-w-72 justify-start gap-1 px-0 py-0 text-left text-xs font-normal text-primary/90 hover:text-primary"
                    onClick={() => onInspectLine(line.lineId)}
                >
                    <MapPinIcon
                        aria-hidden="true"
                        className="size-3 shrink-0"
                    />
                    <span className="min-w-0 truncate">{triggerText}</span>
                    <ChevronRightIcon
                        aria-hidden="true"
                        className="size-3 shrink-0 opacity-75"
                    />
                </Button>

                {line.hasShipped ? (
                    <span className="num inline-flex items-center gap-1 rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground">
                        <LockIcon
                            aria-hidden="true"
                            className="size-2.5 shrink-0"
                        />
                        已发{" "}
                        {formatArrangementQuantity(
                            line.shippedQuantity,
                            line.unit,
                        )}
                    </span>
                ) : null}
            </div>

            {line.hasPending ? (
                <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                    <span className="num inline-flex items-center gap-1 text-warning-soft-foreground">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-3 shrink-0"
                        />
                        已配{" "}
                        {formatArrangementQuantity(
                            line.allocatedQuantity,
                            line.unit,
                        )}{" "}
                        / {formatArrangementQuantity(line.quantity, line.unit)}{" "}
                        · 待补{" "}
                        {formatArrangementQuantity(
                            line.pendingQuantity,
                            line.unit,
                        )}
                    </span>
                    {editable ? (
                        <Button
                            id={`${prefix}-fill`}
                            type="button"
                            variant="link"
                            size="xs"
                            className="h-auto px-0 py-0 text-xs font-medium text-primary"
                            onClick={() => onRequestEdit(line.lineId)}
                        >
                            补充地址
                        </Button>
                    ) : null}
                </div>
            ) : null}
        </div>
    )
}

"use client"

import { useMemo, useState } from "react"
import { useMutation } from "@tanstack/react-query"
import {
    downloadAcceptanceEvidence,
    fetchAcceptanceEvidenceBlob,
} from "@/features/sales-orders/lib/acceptance-mutations"

import {
    BanIcon,
    CircleAlertIcon,
    CircleCheckIcon,
    DownloadIcon,
    EyeIcon,
    type LucideIcon,
    RotateCcwIcon,
    UserRoundIcon,
} from "lucide-react"

import {
    BusinessStatusBadge,
    DetailWorkspaceSection,
    QuantityValue,
    UnifiedMaterialViewer,
    detailWorkspaceStyles,
    type MaterialFileItem,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import {
    statusToneMarkerClass,
    type StatusTone,
} from "@/components/ui/status-badge"
import {
    Timeline,
    TimelineDescription,
    TimelineHeader,
    TimelineItem,
    TimelineMarker,
    TimelineTime,
    TimelineTitle,
} from "@/components/ui/timeline"
import {
    isPositiveQty,
    visibleAcceptanceNo,
} from "@/features/sales-orders/lib/acceptance-model"
import type { AcceptanceHistoryItem } from "@/features/sales-orders/lib/acceptance-types"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { cn } from "@/lib/utils"

export function AcceptanceHistoryList({
    history,
    canReverse,
    onReverse,
    canCreateReturn = false,
    onCreateReturn,
    surface = "task",
    className,
    showGuidance = true,
}: {
    history: AcceptanceHistoryItem[]
    canReverse: boolean
    onReverse: (item: AcceptanceHistoryItem) => void
    canCreateReturn?: boolean
    onCreateReturn?: (item: AcceptanceHistoryItem) => void
    surface?: "task" | "detail"
    className?: string
    showGuidance?: boolean
}) {
    const [previewAcceptanceId, setPreviewAcceptanceId] = useState<
        string | null
    >(null)
    const ordered = useMemo(
        () => [...history].sort(compareHistoryNewestFirst),
        [history],
    )
    const byId = useMemo(
        () => new Map(history.map((item) => [item.acceptanceId, item])),
        [history],
    )
    const previewFiles = useMemo<readonly MaterialFileItem[]>(
        () =>
            ordered
                .filter((item) => Boolean(item.evidenceAttachmentId))
                .map((item) => {
                    const no = visibleAcceptanceNo(item.acceptanceNo)
                    const label = no ? `签收单凭证 · ${no}` : "签收单凭证"
                    return {
                        id: item.acceptanceId,
                        name: label,
                        loadPreview: (signal) =>
                            fetchAcceptanceEvidenceBlob(
                                item.acceptanceId,
                                signal,
                            ),
                        onDownload: () =>
                            downloadAcceptanceEvidence(
                                item.acceptanceId,
                                item.acceptanceNo,
                            ),
                    }
                }),
        [ordered],
    )
    const guidance = showGuidance
        ? "已确认的验收记录不可修改；如有误录，可通过冲正新增一条反向记录。"
        : undefined

    const content =
        ordered.length === 0 ? (
            <p className="text-xs text-muted-foreground">还没有验收记录。</p>
        ) : (
            <>
                <Timeline aria-label="验收记录时间线">
                    {ordered.map((item) => (
                        <HistoryEntry
                            key={item.acceptanceId}
                            item={item}
                            relatedOriginal={
                                item.reversalOfAcceptanceId
                                    ? byId.get(item.reversalOfAcceptanceId)
                                    : undefined
                            }
                            relatedReversal={
                                item.reversedByAcceptanceId
                                    ? byId.get(item.reversedByAcceptanceId)
                                    : undefined
                            }
                            canReverse={canReverse}
                            onReverse={onReverse}
                            canCreateReturn={canCreateReturn}
                            onCreateReturn={onCreateReturn}
                            onPreviewEvidence={setPreviewAcceptanceId}
                        />
                    ))}
                </Timeline>
                {previewFiles.length > 0 ? (
                    <UnifiedMaterialViewer
                        mode="dialog"
                        files={previewFiles}
                        activeFileId={previewAcceptanceId ?? undefined}
                        onActiveFileChange={setPreviewAcceptanceId}
                        open={previewAcceptanceId !== null}
                        onOpenChange={(next) => {
                            if (!next) setPreviewAcceptanceId(null)
                        }}
                        idPrefix="sales-orders-acceptance-evidence-viewer"
                    />
                ) : null}
            </>
        )

    if (surface === "detail") {
        return (
            <DetailWorkspaceSection
                width="form"
                title="验收记录"
                badge={
                    ordered.length > 0 ? (
                        <span className="num text-xs text-muted-foreground">
                            共 {ordered.length} 条
                        </span>
                    ) : undefined
                }
                subtitle={guidance}
                className={className}
            >
                {content}
            </DetailWorkspaceSection>
        )
    }

    return (
        <DetailWorkspaceSection
            width="full"
            divider={false}
            className={className ?? "py-0"}
            title="验收记录"
            subtitle={guidance}
        >
            {content}
        </DetailWorkspaceSection>
    )
}

function HistoryEntry({
    item,
    relatedOriginal,
    relatedReversal,
    canReverse,
    onReverse,
    canCreateReturn,
    onCreateReturn,
    onPreviewEvidence,
}: {
    item: AcceptanceHistoryItem
    relatedOriginal?: AcceptanceHistoryItem
    relatedReversal?: AcceptanceHistoryItem
    canReverse: boolean
    onReverse: (item: AcceptanceHistoryItem) => void
    canCreateReturn: boolean
    onCreateReturn?: (item: AcceptanceHistoryItem) => void
    onPreviewEvidence: (acceptanceId: string) => void
}) {
    const download = useMutation({
        mutationFn: () =>
            downloadAcceptanceEvidence(item.acceptanceId, item.acceptanceNo),
    })
    const tone = historyTone(item)
    const Icon = historyMarkerIcon(item, tone)
    const occurredAt = item.acceptedAt || item.postedAt
    const recordedBy = item.recordedBy.trim()
    const comment = item.comment?.trim() ?? ""
    const acceptanceNo = visibleAcceptanceNo(item.acceptanceNo)
    const relatedOriginalNo = visibleAcceptanceNo(relatedOriginal?.acceptanceNo)
    const relatedReversalNo = visibleAcceptanceNo(relatedReversal?.acceptanceNo)
    const isPostedNormal =
        item.status === "POSTED" && !item.reversalOfAcceptanceId
    const canReverseThis = isPostedNormal && canReverse
    const canReturnThis =
        isPostedNormal && canCreateReturn && Boolean(onCreateReturn)
    const showReversedBy =
        item.status === "REVERSED" && Boolean(relatedReversalNo)
    const hasActions =
        Boolean(item.evidenceAttachmentId) || canReturnThis || canReverseThis
    const seg = toAutomationIdSegment(item.acceptanceId)

    return (
        <TimelineItem
            className={cn(item.status === "REVERSED" && "opacity-75")}
        >
            <TimelineMarker className={statusToneMarkerClass[tone]}>
                <Icon aria-hidden="true" />
            </TimelineMarker>
            <TimelineHeader className="items-center justify-between">
                <TimelineTitle className="flex min-w-0 flex-wrap items-center gap-2">
                    <span>
                        {item.reversalOfAcceptanceId ? "验收冲正" : "验收通过"}
                    </span>
                    {acceptanceNo ? (
                        <span className="num font-normal text-muted-foreground">
                            {acceptanceNo}
                        </span>
                    ) : null}
                    <BusinessStatusBadge
                        context="preview"
                        label={historyStatusLabel(item)}
                        tone={tone}
                    />
                </TimelineTitle>
                {occurredAt ? (
                    <TimelineTime dateTime={occurredAt} className="num">
                        {formatDateTime(occurredAt, "full")}
                    </TimelineTime>
                ) : null}
            </TimelineHeader>
            <TimelineDescription className="flex flex-col gap-2">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                    {recordedBy ? (
                        <span className="inline-flex items-center gap-1">
                            <UserRoundIcon
                                aria-hidden="true"
                                className="size-3.5 shrink-0"
                            />
                            <span>{recordedBy}</span>
                        </span>
                    ) : null}
                    {relatedOriginalNo ? (
                        <span>
                            {recordedBy ? "· " : ""}冲正 {relatedOriginalNo}
                        </span>
                    ) : null}
                    {showReversedBy ? (
                        <span>
                            {recordedBy || relatedOriginalNo ? "· " : ""}已被{" "}
                            {relatedReversalNo} 冲正
                        </span>
                    ) : null}
                    {!item.evidenceAttachmentId ? (
                        <span>
                            {recordedBy || relatedOriginalNo || showReversedBy
                                ? "· "
                                : ""}
                            未上传签收单凭证
                        </span>
                    ) : null}
                </div>

                {comment ? (
                    <p className="rounded-lg bg-muted/55 px-3 py-1.5 text-body-compact text-foreground">
                        {comment}
                    </p>
                ) : null}

                {item.lines.length > 0 ? (
                    <ul className="divide-y divide-border/50 rounded-lg bg-muted/30 px-3 py-1">
                        {item.lines.map((line) => (
                            <HistoryLineRow
                                key={`${line.salesOrderLineId}-${line.lineNo}`}
                                line={line}
                            />
                        ))}
                    </ul>
                ) : null}

                {hasActions ? (
                    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                        {item.evidenceAttachmentId ? (
                            <>
                                <Button
                                    id={`sales-orders-acceptance-history-${seg}-preview`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={() =>
                                        onPreviewEvidence(item.acceptanceId)
                                    }
                                >
                                    <EyeIcon
                                        data-icon="inline-start"
                                        aria-hidden="true"
                                    />
                                    预览
                                </Button>
                                <LoadingButton
                                    id={`sales-orders-acceptance-history-${seg}-download`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    loading={download.isPending}
                                    onClick={() => download.mutate()}
                                >
                                    <DownloadIcon
                                        data-icon="inline-start"
                                        aria-hidden="true"
                                    />
                                    {download.isPending
                                        ? "下载中…"
                                        : "下载签收单凭证"}
                                </LoadingButton>
                            </>
                        ) : null}
                        {canReturnThis ? (
                            <Button
                                id={`sales-orders-acceptance-history-${seg}-return`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.subtleButton}
                                onClick={() => onCreateReturn?.(item)}
                            >
                                <RotateCcwIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                                发起退货
                            </Button>
                        ) : null}
                        {canReverseThis ? (
                            <Button
                                id={`sales-orders-acceptance-history-${seg}-reverse`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={
                                    detailWorkspaceStyles.quietDangerButton
                                }
                                onClick={() => onReverse(item)}
                            >
                                <RotateCcwIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                                冲正误录
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </TimelineDescription>
        </TimelineItem>
    )
}

function HistoryLineRow({
    line,
}: {
    line: AcceptanceHistoryItem["lines"][number]
}) {
    const hasPass = isPositiveQty(line.acceptedQuantity)
    return (
        <li className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-1.5 text-body-compact">
            <span className="min-w-0 text-foreground">
                <span className="num text-muted-foreground">
                    {line.lineNo} ·{" "}
                </span>
                {line.itemSnapshot}
            </span>
            <span className="num flex shrink-0 flex-wrap items-center gap-x-2 text-xs">
                {hasPass ? (
                    <span className="inline-flex items-baseline gap-1 font-medium text-success-soft-foreground">
                        <span>通过</span>
                        <QuantityValue
                            value={line.acceptedQuantity}
                            unit={line.unitName}
                            className="text-xs font-medium text-success-soft-foreground"
                        />
                    </span>
                ) : null}
            </span>
        </li>
    )
}

function compareHistoryNewestFirst(
    left: AcceptanceHistoryItem,
    right: AcceptanceHistoryItem,
) {
    const rightTime = Date.parse(right.acceptedAt || right.postedAt)
    const leftTime = Date.parse(left.acceptedAt || left.postedAt)
    if (Number.isFinite(rightTime) && Number.isFinite(leftTime)) {
        return rightTime - leftTime
    }
    return right.acceptanceNo.localeCompare(left.acceptanceNo, "zh-CN")
}

function historyStatusLabel(item: AcceptanceHistoryItem) {
    if (item.reversalOfAcceptanceId) return "冲正记录"
    if (item.status === "REVERSED") return "已冲正"
    return "已确认"
}

function historyTone(item: AcceptanceHistoryItem): StatusTone {
    if (item.status === "REVERSED") return "void"
    if (item.reversalOfAcceptanceId) return "warning"
    return "success"
}

function historyMarkerIcon(
    item: AcceptanceHistoryItem,
    tone: StatusTone,
): LucideIcon {
    if (item.reversalOfAcceptanceId) return RotateCcwIcon
    if (tone === "success") return CircleCheckIcon
    if (tone === "warning") return CircleAlertIcon
    return BanIcon
}

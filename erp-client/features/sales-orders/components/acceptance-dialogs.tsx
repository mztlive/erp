"use client"

import { FormalActionConfirmDialog } from "@/components/business"
import { ReasonTextareaField } from "@/components/business/reason-textarea-field"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    acceptanceConfirmLines,
    visibleAcceptanceNo,
    type AcceptanceBatchSelection,
    type AcceptanceConfirmLine,
} from "@/features/sales-orders/lib/acceptance-model"
import type { AcceptanceHistoryItem } from "@/features/sales-orders/lib/acceptance-types"
import { utf8ByteLength } from "@/lib/validation/reason-length"

const REVERSE_REASON_MAX_BYTES = 512

export function AcceptanceDialogs({
    confirmOpen,
    onConfirmOpenChange,
    selected,
    onConfirmAcceptance,
    reverseTarget,
    onReverseOpenChange,
    reverseReason,
    onReverseReasonChange,
    onConfirmReverse,
}: {
    confirmOpen: boolean
    onConfirmOpenChange: (open: boolean) => void
    selected: AcceptanceBatchSelection
    onConfirmAcceptance: () => Promise<void>
    reverseTarget: AcceptanceHistoryItem | null
    onReverseOpenChange: (open: boolean) => void
    reverseReason: string
    onReverseReasonChange: (value: string) => void
    onConfirmReverse: () => Promise<void>
}) {
    const confirmLines = acceptanceConfirmLines(selected)
    const reverseAcceptanceNo = visibleAcceptanceNo(reverseTarget?.acceptanceNo)

    return (
        <>
            <FormalActionConfirmDialog
                actionVariant="default"
                id="sales-orders-acceptance-confirm"
                open={confirmOpen}
                onOpenChange={onConfirmOpenChange}
                title="确认客户验收"
                actionLabel="登记本次验收"
                confirmLabel="确认本次验收"
                fromStatus={{ label: "待登记", tone: "warning" }}
                toStatus={{ label: "验收通过", tone: "success" }}
                description={`核对下面 ${confirmLines.length.toLocaleString("zh-CN")} 个批次的验收通过数量。`}
                formContent={
                    <AcceptanceConfirmSelection lines={confirmLines} />
                }
                onConfirm={onConfirmAcceptance}
            />

            <FormalActionConfirmDialog
                actionVariant="destructive"
                layout="compact"
                id="sales-orders-acceptance-reverse"
                open={Boolean(reverseTarget)}
                onOpenChange={onReverseOpenChange}
                title={
                    reverseAcceptanceNo
                        ? `冲正 ${reverseAcceptanceNo}？`
                        : "冲正这条验收记录？"
                }
                description="原记录会保留，并增加一条冲正记录；对应批次重新变为待验。"
                actionLabel="冲正"
                confirmLabel="确认冲正"
                cancelLabel="取消"
                fromStatus={{ label: "已确认", tone: "success" }}
                toStatus={{ label: "已冲正", tone: "warning" }}
                formContent={
                    <ReasonTextareaField
                        id="sales-orders-acceptance-reverse-reason"
                        mode="utf8-bytes"
                        max={REVERSE_REASON_MAX_BYTES}
                        label="冲正理由"
                        rows={3}
                        required
                        value={reverseReason}
                        onChange={onReverseReasonChange}
                        placeholder="说明误录原因"
                    />
                }
                confirmDisabled={
                    !reverseReason.trim() ||
                    utf8ByteLength(reverseReason) > REVERSE_REASON_MAX_BYTES
                }
                onConfirm={onConfirmReverse}
            />
        </>
    )
}

const CONFIRM_COLLAPSE_THRESHOLD = 6

function ConfirmLineItem({ line }: { line: AcceptanceConfirmLine }) {
    return (
        <li className="flex items-start justify-between gap-3 px-4 py-2.5">
            <div className="min-w-0 space-y-0.5 wrap-anywhere">
                <p className="flex flex-wrap items-center gap-1.5 text-body-compact font-medium text-foreground">
                    <span>{line.itemLabel}</span>
                    {line.isReship ? (
                        <StatusBadge tone="info" label="补发" />
                    ) : null}
                </p>
                <p className="text-xs text-muted-foreground">
                    {line.fulfillmentLabel}
                </p>
            </div>
            <StatusBadge
                className="shrink-0"
                tone="success"
                label={line.resultText}
            />
        </li>
    )
}

export function AcceptanceConfirmSelection({
    lines,
    skippedCount = 0,
}: {
    lines: readonly AcceptanceConfirmLine[]
    skippedCount?: number
}) {
    if (lines.length <= CONFIRM_COLLAPSE_THRESHOLD) {
        return (
            <div className="space-y-2">
                <ul
                    aria-label="本次验收批次"
                    className="max-h-[min(24rem,50dvh)] divide-y divide-border overflow-y-auto rounded-lg border border-border"
                >
                    {lines.map((line) => (
                        <ConfirmLineItem
                            key={line.fulfillmentLineId}
                            line={line}
                        />
                    ))}
                </ul>
                {skippedCount > 0 ? (
                    <p className="text-xs text-muted-foreground">
                        另有{" "}
                        <span className="num font-medium text-foreground">
                            {skippedCount}
                        </span>{" "}
                        个待验批次本次暂不登记，提交后仍保留待验状态。
                    </p>
                ) : null}
            </div>
        )
    }

    return (
        <div className="space-y-3">
            <details
                open={lines.length <= 10}
                className="rounded-lg border border-border"
            >
                <summary className="flex cursor-pointer items-center justify-between gap-2 px-4 py-2.5 text-xs font-medium text-foreground select-none hover:bg-muted/40">
                    <span>
                        本次验收通过的批次（
                        <span className="num">{lines.length}</span> 批）
                    </span>
                    <span className="font-normal text-muted-foreground">
                        展开 / 收起明细
                    </span>
                </summary>
                <ul
                    aria-label="本次验收批次"
                    className="max-h-[min(18rem,40dvh)] divide-y divide-border overflow-y-auto border-t border-border"
                >
                    {lines.map((line) => (
                        <ConfirmLineItem
                            key={line.fulfillmentLineId}
                            line={line}
                        />
                    ))}
                </ul>
            </details>

            {skippedCount > 0 ? (
                <p className="text-xs text-muted-foreground">
                    另有{" "}
                    <span className="num font-medium text-foreground">
                        {skippedCount}
                    </span>{" "}
                    个待验批次本次暂不登记，提交后仍保留待验状态。
                </p>
            ) : null}
        </div>
    )
}

"use client"

import { useMutation } from "@tanstack/react-query"
import {
    AlertTriangleIcon,
    ArrowUpRightIcon,
    DownloadIcon,
    EyeIcon,
    RefreshCwIcon,
    XCircleIcon,
} from "lucide-react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { Progress, ProgressLabel } from "@/components/ui/progress"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type { TaskCenterItemView } from "@/lib/background-jobs"
import { downloadTransfer, readTransferResult } from "@/lib/data-transfer"
import { useRouter } from "@/lib/navigation"
import { useRecoverDataTransferMutation } from "../hooks/queries"
import { downloadRowImportFailures } from "../lib/row-import-download"
import {
    resolveTaskPresentation,
    type TaskActionDescriptor,
} from "../lib/task-taxonomy"

export type TaskCenterCardProps = {
    item: TaskCenterItemView
    onOpenDetail?: (item: TaskCenterItemView) => void
    onRequestCancel?: (item: TaskCenterItemView) => void
    onNavigate?: (href: string) => void
    nowSecs?: number
}

export function TaskCenterCard({
    item,
    onOpenDetail,
    onRequestCancel,
    onNavigate,
    nowSecs,
}: TaskCenterCardProps) {
    const router = useRouter()
    const cardId = `workspace-task-card-${toAutomationIdSegment(item.id)}`
    const presentation = resolveTaskPresentation(item, nowSecs)

    const exportDownload = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: async () => {
            const file = await readTransferResult(item.id, false)
            downloadTransfer(file)
        },
        retry: false,
        onError: (error) => {
            toast.add({
                title: "下载失败",
                description: getErrorMessage(
                    error,
                    "请稍后重试或返回业务列表重新导出",
                ),
                type: "error",
            })
        },
    })

    const rowFailureDownload = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: () => downloadRowImportFailures(item),
        retry: false,
        onError: (error) => {
            toast.add({
                title: "下载失败明细失败",
                description: getErrorMessage(error, "仅原提交人可下载失败明细"),
                type: "error",
            })
        },
    })

    const recoverMutation = useRecoverDataTransferMutation(false)

    const renderActionButton = (
        action: TaskActionDescriptor,
        suffix: string,
        isPrimary: boolean,
    ) => {
        const buttonId = `${cardId}-${suffix}`
        const variant = action.variant ?? (isPrimary ? "default" : "outline")

        switch (action.kind) {
            case "download_export":
                return (
                    <LoadingButton
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant={variant}
                        loading={exportDownload.isPending}
                        disabled={action.disabled || exportDownload.isPending}
                        onClick={() => exportDownload.mutate()}
                    >
                        <DownloadIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {exportDownload.isPending ? "准备下载…" : action.label}
                    </LoadingButton>
                )
            case "download_row_failures":
                return (
                    <LoadingButton
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant={variant}
                        loading={rowFailureDownload.isPending}
                        disabled={
                            action.disabled || rowFailureDownload.isPending
                        }
                        onClick={() => rowFailureDownload.mutate()}
                    >
                        <DownloadIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {rowFailureDownload.isPending
                            ? "准备下载…"
                            : action.label}
                    </LoadingButton>
                )
            case "recover_batch":
                return (
                    <LoadingButton
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant={variant}
                        loading={recoverMutation.isPending}
                        disabled={action.disabled || recoverMutation.isPending}
                        onClick={() =>
                            recoverMutation.mutate(item.id, {
                                onSuccess: () => {
                                    toast.add({
                                        title: "已完成只读核对",
                                        description:
                                            "已根据原操作记录刷新本批结果。",
                                        type: "info",
                                    })
                                },
                                onError: (error) => {
                                    toast.add({
                                        title: "结果核对失败",
                                        description: getErrorMessage(
                                            error,
                                            "暂未能确认全部结果，请稍后再试",
                                        ),
                                        type: "error",
                                    })
                                },
                            })
                        }
                    >
                        <RefreshCwIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {recoverMutation.isPending ? "正在核对…" : action.label}
                    </LoadingButton>
                )
            case "open_target_route": {
                const href = action.href
                if (!href) return null
                return (
                    <Button
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant={variant}
                        onClick={() => {
                            onNavigate?.(href)
                            router.push(href)
                        }}
                    >
                        {action.label}
                        <ArrowUpRightIcon
                            data-icon="inline-end"
                            aria-hidden="true"
                        />
                    </Button>
                )
            }
            case "open_detail":
                return (
                    <Button
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant={variant}
                        onClick={() => onOpenDetail?.(item)}
                    >
                        <EyeIcon data-icon="inline-start" aria-hidden="true" />
                        {action.label}
                    </Button>
                )
            case "cancel_task":
                return (
                    <Button
                        key={buttonId}
                        id={buttonId}
                        type="button"
                        size="sm"
                        variant="outline"
                        className="text-destructive hover:bg-destructive-soft hover:text-destructive"
                        onClick={() => onRequestCancel?.(item)}
                    >
                        <XCircleIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {action.label}
                    </Button>
                )
        }
    }

    const showInlineDetailButton =
        Boolean(onOpenDetail) &&
        presentation.primaryAction?.kind !== "open_detail" &&
        (item.source === "background_job" ||
            item.source === "catalog_adoption_batch" ||
            item.source === "contract_import" ||
            item.source === "sales_selection_prepare")

    return (
        <article
            id={cardId}
            data-slot="workspace-task-card"
            data-task-id={item.id}
            data-task-source={item.source}
            data-task-family={item.task_family}
            data-task-status={item.status}
            data-business-effect={item.business_effect_status}
            className="space-y-2.5 rounded-lg border border-border bg-card p-3 text-body-compact text-card-foreground"
        >
            <div className="flex items-start justify-between gap-2">
                <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5">
                        <h4 className="truncate font-medium text-foreground">
                            {item.title}
                        </h4>
                        <span className="num text-tiny text-muted-foreground">
                            {item.task_no}
                        </span>
                    </div>
                    {presentation.subtitle && (
                        <p className="truncate text-xs text-muted-foreground">
                            {presentation.subtitle}
                        </p>
                    )}
                </div>
                <StatusBadge
                    tone={presentation.statusTone}
                    label={presentation.statusLabel}
                    className="shrink-0"
                />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-1.5 text-xs">
                <StatusBadge
                    tone={presentation.effectTone}
                    label={presentation.effectLabel}
                    appearance="text"
                />
                <span className="text-muted-foreground">
                    {presentation.stageText}
                </span>
            </div>

            {presentation.progressMode === "determinate" ? (
                <Progress
                    value={presentation.progressValue}
                    max={presentation.progressMax}
                    aria-label={item.title}
                >
                    {presentation.progressText ? (
                        <ProgressLabel className="num text-xs text-muted-foreground">
                            {presentation.progressText}
                        </ProgressLabel>
                    ) : null}
                </Progress>
            ) : presentation.progressMode === "indeterminate" ? (
                <div
                    aria-hidden="true"
                    className="h-1.5 w-full overflow-hidden rounded-full bg-muted"
                >
                    <div className="h-full w-2/5 animate-pulse rounded-full bg-primary/70" />
                </div>
            ) : null}

            {presentation.metrics.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                    {presentation.metrics.map((metric) => (
                        <span
                            key={metric.key}
                            className="inline-flex items-center gap-1 rounded-sm bg-muted px-2 py-0.5 text-tiny text-foreground"
                        >
                            <span className="text-muted-foreground">
                                {metric.label}
                            </span>
                            <span
                                className={
                                    metric.tone === "destructive" &&
                                    metric.value > 0
                                        ? "num font-medium text-destructive"
                                        : metric.tone === "warning" &&
                                            metric.value > 0
                                          ? "num font-medium text-warning"
                                          : "num font-medium"
                                }
                            >
                                {metric.value}
                            </span>
                        </span>
                    ))}
                </div>
            )}

            {presentation.expiryText && (
                <p className="num text-xs text-muted-foreground">
                    {presentation.expiryText}
                </p>
            )}

            {presentation.warningText ? (
                <Alert
                    variant={
                        presentation.statusTone === "destructive"
                            ? "destructive"
                            : "warning"
                    }
                    className="px-2.5 py-2 text-xs"
                >
                    <AlertTriangleIcon
                        className="size-3.5"
                        aria-hidden="true"
                    />
                    <AlertDescription className="text-xs">
                        {presentation.warningText}
                    </AlertDescription>
                </Alert>
            ) : (
                <p className="text-xs text-muted-foreground">
                    {presentation.guidanceText ||
                        presentation.effectDescription}
                </p>
            )}

            {presentation.ownerDownloadRestricted && (
                <p className="text-xs text-muted-foreground">
                    仅原提交人可下载失败明细。
                </p>
            )}

            <div className="flex flex-wrap items-center gap-2 pt-0.5">
                {presentation.primaryAction &&
                    renderActionButton(
                        presentation.primaryAction,
                        "primary",
                        true,
                    )}
                {presentation.secondaryActions.map((action, index) =>
                    renderActionButton(
                        action,
                        `secondary-${toAutomationIdSegment(action.kind)}-${index}`,
                        false,
                    ),
                )}
                {showInlineDetailButton && (
                    <Button
                        id={`${cardId}-detail`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        onClick={() => onOpenDetail?.(item)}
                    >
                        查看详情
                    </Button>
                )}
            </div>
        </article>
    )
}

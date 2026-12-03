"use client"

import { useState } from "react"
import { AlertTriangleIcon, ArrowUpRightIcon } from "lucide-react"

import { BusinessFailureState, QuickPreviewSheet } from "@/components/business"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
    DescriptionDetails,
    DescriptionItem,
    DescriptionList,
    DescriptionTerm,
} from "@/components/ui/description-list"
import { LoadingButton } from "@/components/ui/loading-button"
import { Progress, ProgressLabel } from "@/components/ui/progress"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type {
    BackgroundJobView,
    JobStatus,
    TaskCenterItemView,
} from "@/lib/background-jobs"
import { downloadTransfer, readTransferResult } from "@/lib/data-transfer"
import { useRouter } from "@/lib/navigation"
import type { BackgroundJobItemStatus } from "../api"
import {
    useOwnBackgroundJobItemsQuery,
    useRecoverDataTransferMutation,
    useTaskCenterItemQuery,
} from "../hooks/queries"
import {
    IMPORT_RESULT_LABELS,
    TASK_FAMILY_LABELS,
    formatJobDateTime,
} from "../labels"
import { downloadRowImportFailures } from "../lib/row-import-download"
import { resolveTaskPresentation } from "../lib/task-taxonomy"
import { BackgroundJobItemResults } from "./background-job-item-results"
import { DataTransferTaskResult } from "./data-transfer-task-result"

function toSyntheticBackgroundJob(item: TaskCenterItemView): BackgroundJobView {
    const status: JobStatus =
        item.status === "review_pending" ? "succeeded" : item.status
    const metaAssetId =
        typeof item.detail_meta?.result_file_asset_id === "string"
            ? item.detail_meta.result_file_asset_id
            : null
    const inferredAssetId =
        metaAssetId ??
        (item.finished_at !== null &&
        (item.can_download ||
            item.task_family === "preview_import" ||
            item.task_family === "batch_write") &&
        item.status !== "failed" &&
        item.status !== "cancelled"
            ? item.id
            : null)
    return {
        id: item.id,
        job_no: item.task_no,
        job_type:
            item.task_family === "export"
                ? "export"
                : item.task_family === "batch_write"
                  ? "batch"
                  : "import",
        domain_job_type: item.domain_job_type,
        domain_job_id: null,
        selection_snapshot_id: null,
        requested_by: "",
        status,
        total_count: item.total_count,
        processed_count: item.processed_count,
        success_count: item.success_count,
        skipped_count: item.skipped_count,
        failed_count: item.failed_count,
        started_at: item.started_at,
        finished_at: item.finished_at,
        last_progress_at: null,
        result_expires_at: item.result_expires_at,
        result_file_asset_id: inferredAssetId,
        error_summary: item.error_summary,
        version: item.version ?? 1,
        created_at: item.created_at,
    }
}

export type TaskCenterDetailSheetProps = {
    item: TaskCenterItemView | null
    open: boolean
    onOpenChange: (open: boolean) => void
    onRequestCancel?: (item: TaskCenterItemView) => void
    onNavigate?: (href: string) => void
}

export function TaskCenterDetailSheet({
    item,
    open,
    onOpenChange,
    onRequestCancel,
    onNavigate,
}: TaskCenterDetailSheetProps) {
    const router = useRouter()
    const itemIdentity = item ? `${item.source}:${item.id}` : null
    const [prevItemIdentity, setPrevItemIdentity] = useState<string | null>(
        itemIdentity,
    )
    const [itemsPage, setItemsPage] = useState(1)
    const [itemStatus, setItemStatus] = useState<
        BackgroundJobItemStatus | undefined
    >(undefined)
    const [downloading, setDownloading] = useState(false)

    if (itemIdentity !== prevItemIdentity) {
        setPrevItemIdentity(itemIdentity)
        setItemsPage(1)
        setItemStatus(undefined)
    }

    const liveQuery = useTaskCenterItemQuery(
        item?.source ?? null,
        item?.id ?? null,
        open && Boolean(item),
    )
    const current = liveQuery.data ?? item
    const presentation = current ? resolveTaskPresentation(current) : null

    const isRowImport =
        current?.source === "background_job" &&
        current.task_family === "row_import" &&
        current.domain_job_type !== "LEGACY_IMPORT"

    const effectiveStatus: BackgroundJobItemStatus | undefined =
        itemStatus ??
        (current && (current.failed_count > 0 || current.unknown_count > 0)
            ? "failed"
            : undefined)

    const ownItemsQuery = useOwnBackgroundJobItemsQuery(
        open && isRowImport && current ? current.id : null,
        itemsPage,
        Boolean(current?.is_active),
        {
            status: effectiveStatus,
            pageSize: 10,
        },
    )

    const recoverMutation = useRecoverDataTransferMutation(false)
    const idPrefix = "workspace-task-detail-sheet"
    const detailId = current ? toAutomationIdSegment(current.id) : "empty"

    const handleDownloadExport = async () => {
        if (!current) return
        setDownloading(true)
        try {
            const file = await readTransferResult(current.id, false)
            downloadTransfer(file)
        } catch (error) {
            toast.add({
                title: "下载失败",
                description: getErrorMessage(error, "请稍后重试"),
                type: "error",
            })
        } finally {
            setDownloading(false)
        }
    }

    const handleDownloadRowFailures = async () => {
        if (!current) return
        setDownloading(true)
        try {
            await downloadRowImportFailures(current)
        } catch (error) {
            toast.add({
                title: "下载失败明细失败",
                description: getErrorMessage(error, "仅原提交人可下载失败明细"),
                type: "error",
            })
        } finally {
            setDownloading(false)
        }
    }

    const rowStatuses: BackgroundJobItemStatus[] = [
        "failed",
        "unprocessed",
        "success",
        "skipped",
    ]

    return (
        <QuickPreviewSheet
            idPrefix={idPrefix}
            size="preview"
            open={open && Boolean(current)}
            onOpenChange={onOpenChange}
            title={current?.title ?? "任务详情"}
            identity={
                current ? (
                    <span className="num break-all">
                        任务号：{current.task_no} ·{" "}
                        {TASK_FAMILY_LABELS[current.task_family]}
                    </span>
                ) : null
            }
            summary={
                presentation ? (
                    <div className="flex flex-wrap items-center gap-2">
                        <StatusBadge
                            tone={presentation.statusTone}
                            label={presentation.statusLabel}
                        />
                        <StatusBadge
                            tone={presentation.effectTone}
                            label={presentation.effectLabel}
                            appearance="text"
                        />
                    </div>
                ) : null
            }
            footer={
                current ? (
                    <>
                        <Button
                            id={`${idPrefix}-done-${detailId}`}
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                        >
                            关闭
                        </Button>
                        {current.source === "background_job" &&
                        current.is_active &&
                        current.can_cancel &&
                        onRequestCancel ? (
                            <Button
                                id={`${idPrefix}-cancel-${detailId}`}
                                type="button"
                                variant="destructive"
                                onClick={() => onRequestCancel(current)}
                            >
                                取消任务
                            </Button>
                        ) : null}
                    </>
                ) : null
            }
        >
            {liveQuery.isError && !current ? (
                <BusinessFailureState
                    error={liveQuery.error}
                    action={
                        <Button
                            id={`${idPrefix}-retry-${detailId}`}
                            type="button"
                            variant="outline"
                            onClick={() => void liveQuery.refetch()}
                        >
                            重试
                        </Button>
                    }
                />
            ) : current && presentation ? (
                <div className="space-y-5 text-body-compact">
                    <section className="space-y-2">
                        <p className="font-medium text-foreground">
                            {presentation.stageText}
                        </p>
                        <p className="text-muted-foreground">
                            {presentation.effectDescription}
                        </p>
                        {presentation.progressMode === "determinate" && (
                            <Progress
                                value={presentation.progressValue}
                                max={presentation.progressMax}
                                aria-label={current.title}
                            >
                                {presentation.progressText ? (
                                    <ProgressLabel className="num">
                                        {presentation.progressText}
                                    </ProgressLabel>
                                ) : null}
                            </Progress>
                        )}
                        {presentation.warningText && (
                            <Alert
                                variant={
                                    presentation.statusTone === "destructive"
                                        ? "destructive"
                                        : "warning"
                                }
                            >
                                <AlertTriangleIcon
                                    className="size-4"
                                    aria-hidden="true"
                                />
                                <AlertDescription>
                                    {presentation.warningText}
                                </AlertDescription>
                            </Alert>
                        )}
                    </section>

                    {presentation.metrics.length > 0 && (
                        <dl className="grid grid-cols-2 gap-2.5">
                            {presentation.metrics.map((metric) => (
                                <div
                                    key={metric.key}
                                    className="rounded-lg border border-border px-3 py-2"
                                >
                                    <dt className="text-xs text-muted-foreground">
                                        {metric.label}
                                    </dt>
                                    <dd className="num mt-0.5 font-medium">
                                        {metric.value}
                                    </dd>
                                </div>
                            ))}
                        </dl>
                    )}

                    {current.source === "background_job" &&
                    current.domain_job_type === "DATA_TRANSFER" ? (
                        <DataTransferTaskResult
                            key={current.id}
                            job={toSyntheticBackgroundJob(current)}
                            portal={false}
                            onNavigate={(href) => {
                                onOpenChange(false)
                                onNavigate?.(href)
                            }}
                        />
                    ) : isRowImport ? (
                        <section className="space-y-3">
                            <div className="flex flex-wrap gap-1.5">
                                {rowStatuses.map((statusOption) => (
                                    <Button
                                        key={statusOption}
                                        id={`${idPrefix}-filter-${detailId}-${statusOption}`}
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        aria-pressed={
                                            effectiveStatus === statusOption
                                        }
                                        className="aria-pressed:border-foreground/40 aria-pressed:bg-accent"
                                        onClick={() => {
                                            setItemStatus(statusOption)
                                            setItemsPage(1)
                                        }}
                                    >
                                        {IMPORT_RESULT_LABELS[statusOption]}
                                    </Button>
                                ))}
                            </div>
                            <BackgroundJobItemResults
                                previewJob={toSyntheticBackgroundJob(current)}
                                itemsPage={itemsPage}
                                onPageChange={setItemsPage}
                                itemsQuery={ownItemsQuery}
                                action={
                                    !presentation.ownerDownloadRestricted &&
                                    !current.is_active &&
                                    (current.can_download ||
                                        current.failed_count > 0 ||
                                        current.unknown_count > 0) ? (
                                        <LoadingButton
                                            id={`${idPrefix}-download-failures-${detailId}`}
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            loading={downloading}
                                            disabled={downloading}
                                            onClick={() =>
                                                void handleDownloadRowFailures()
                                            }
                                        >
                                            下载失败明细
                                        </LoadingButton>
                                    ) : null
                                }
                            />
                        </section>
                    ) : (
                        <section className="flex flex-wrap gap-2">
                            {presentation.primaryAction?.kind ===
                                "download_export" && (
                                <LoadingButton
                                    id={`${idPrefix}-download-export-${detailId}`}
                                    type="button"
                                    loading={downloading}
                                    disabled={downloading}
                                    onClick={() => void handleDownloadExport()}
                                >
                                    {presentation.primaryAction.label}
                                </LoadingButton>
                            )}
                            {presentation.primaryAction?.kind ===
                                "recover_batch" && (
                                <LoadingButton
                                    id={`${idPrefix}-recover-${detailId}`}
                                    type="button"
                                    loading={recoverMutation.isPending}
                                    disabled={recoverMutation.isPending}
                                    onClick={() =>
                                        recoverMutation.mutate(current.id, {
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
                                                    description:
                                                        getErrorMessage(
                                                            error,
                                                            "暂未能确认全部结果，请稍后再试",
                                                        ),
                                                    type: "error",
                                                })
                                            },
                                        })
                                    }
                                >
                                    {presentation.primaryAction.label}
                                </LoadingButton>
                            )}
                            {presentation.resolvedTargetRoute && (
                                <Button
                                    id={`${idPrefix}-open-route-${detailId}`}
                                    type="button"
                                    variant="outline"
                                    onClick={() => {
                                        const href =
                                            presentation.resolvedTargetRoute
                                        if (!href) return
                                        onOpenChange(false)
                                        onNavigate?.(href)
                                        router.push(href)
                                    }}
                                >
                                    {presentation.primaryAction?.kind ===
                                    "open_target_route"
                                        ? presentation.primaryAction.label
                                        : "打开关联页面"}
                                    <ArrowUpRightIcon
                                        data-icon="inline-end"
                                        aria-hidden="true"
                                    />
                                </Button>
                            )}
                        </section>
                    )}

                    <section className="space-y-2 border-t border-border pt-4">
                        <h3 className="font-medium">任务时间记录</h3>
                        <DescriptionList columns="one">
                            <DescriptionItem>
                                <DescriptionTerm>创建时间</DescriptionTerm>
                                <DescriptionDetails className="num">
                                    {formatJobDateTime(current.created_at)}
                                </DescriptionDetails>
                            </DescriptionItem>
                            <DescriptionItem>
                                <DescriptionTerm>开始时间</DescriptionTerm>
                                <DescriptionDetails className="num">
                                    {formatJobDateTime(current.started_at)}
                                </DescriptionDetails>
                            </DescriptionItem>
                            <DescriptionItem>
                                <DescriptionTerm>结束时间</DescriptionTerm>
                                <DescriptionDetails className="num">
                                    {formatJobDateTime(current.finished_at)}
                                </DescriptionDetails>
                            </DescriptionItem>
                            {current.result_expires_at !== null && (
                                <DescriptionItem>
                                    <DescriptionTerm>有效期至</DescriptionTerm>
                                    <DescriptionDetails className="num">
                                        {formatJobDateTime(
                                            current.result_expires_at,
                                        )}
                                    </DescriptionDetails>
                                </DescriptionItem>
                            )}
                        </DescriptionList>
                    </section>
                </div>
            ) : null}
        </QuickPreviewSheet>
    )
}

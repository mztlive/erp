"use client"

import { useMemo, useState } from "react"
import { AlertCircleIcon, RefreshCwIcon } from "lucide-react"

import { Alert, AlertDescription } from "@/components/ui/alert"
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
import { LoadingButton } from "@/components/ui/loading-button"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import type { TaskCenterItemView } from "@/lib/background-jobs"
import {
    useCancelOwnBackgroundJobMutation,
    useTaskCenterInfiniteQuery,
    useTaskCenterQuery,
} from "../hooks/queries"
import { TaskCenterCard } from "./task-center-card"
import { TaskCenterDetailSheet } from "./task-center-detail-sheet"

export type TaskCenterFilter = "all" | "active" | "attention"

const EMPTY_ITEMS: TaskCenterItemView[] = []
const TASK_CENTER_PAGE_SIZE = 50

export type TaskCenterListProps = {
    enabled?: boolean
    activeFallback?: boolean
    filter?: TaskCenterFilter
    onFilterChange?: (filter: TaskCenterFilter) => void
    onNavigate?: (href: string) => void
    footer?: React.ReactNode
}

export function TaskCenterList({
    enabled = true,
    activeFallback = true,
    filter: controlledFilter,
    onFilterChange,
    onNavigate,
    footer,
}: TaskCenterListProps) {
    const [uncontrolledFilter, setUncontrolledFilter] =
        useState<TaskCenterFilter>("all")
    const filter = controlledFilter ?? uncontrolledFilter
    const setFilter = (next: TaskCenterFilter) => {
        if (controlledFilter === undefined) {
            setUncontrolledFilter(next)
        }
        onFilterChange?.(next)
    }

    const [detailItem, setDetailItem] = useState<TaskCenterItemView | null>(
        null,
    )
    const [cancelTarget, setCancelTarget] = useState<TaskCenterItemView | null>(
        null,
    )
    const [cancelFeedback, setCancelFeedback] = useState<string | null>(null)

    const query = useTaskCenterInfiniteQuery(
        {
            page_size: TASK_CENTER_PAGE_SIZE,
            active_only: filter === "active",
            attention_only: filter === "attention",
        },
        { enabled, activeFallback },
    )
    const allCountQuery = useTaskCenterQuery(
        { page: 1, page_size: 1, counts_only: true },
        { enabled: enabled && filter !== "all", activeFallback: false },
    )
    const cancelMutation = useCancelOwnBackgroundJobMutation()

    const pages = query.data?.pages
    const items = useMemo(() => {
        if (!pages?.length) return EMPTY_ITEMS
        const seen = new Set<string>()
        const deduplicated: TaskCenterItemView[] = []
        for (const page of pages) {
            for (const item of page.items) {
                const key = `${item.source}:${item.id}`
                if (seen.has(key)) continue
                seen.add(key)
                deduplicated.push(item)
            }
        }
        return deduplicated
    }, [pages])
    const visibleItems = useMemo(() => {
        if (filter === "active") return items.filter((item) => item.is_active)
        if (filter === "attention") {
            return items.filter(
                (item) => !item.is_active && item.needs_attention,
            )
        }
        return items
    }, [filter, items])
    const latestPage = pages?.[pages.length - 1]
    const filteredTotal = latestPage?.total ?? visibleItems.length

    const handleConfirmCancel = async () => {
        if (!cancelTarget || cancelTarget.source !== "background_job") return
        setCancelFeedback(null)
        try {
            await cancelMutation.mutateAsync({
                id: cancelTarget.id,
                version: cancelTarget.version ?? 1,
            })
            toast.add({
                title: "任务已取消",
                description:
                    "尚未开始的部分不再执行；已经写入生效的行仍保持生效，不会回滚。",
                type: "info",
            })
            setCancelTarget(null)
        } catch (error) {
            const msg = getErrorMessage(error, "取消任务失败，请稍后重试")
            setCancelFeedback(msg)
            toast.add({
                title: "取消任务失败",
                description: msg,
                type: "error",
            })
            setCancelTarget(null)
        }
    }

    const totalCount =
        filter === "all"
            ? (latestPage?.total ?? items.length)
            : (allCountQuery.data?.total ??
              (latestPage
                  ? Math.max(
                        latestPage.total,
                        latestPage.active_count + latestPage.attention_count,
                    )
                  : items.length))
    const activeCount = latestPage?.active_count ?? 0
    const attentionCount = latestPage?.attention_count ?? 0

    return (
        <div className="flex flex-col gap-3">
            <div className="flex items-center justify-between gap-2">
                <div
                    role="tablist"
                    aria-label="筛选后台任务"
                    className="flex flex-wrap items-center gap-1"
                >
                    <Button
                        id="workspace-tasks-filter-all"
                        type="button"
                        role="tab"
                        size="sm"
                        variant={filter === "all" ? "secondary" : "ghost"}
                        aria-selected={filter === "all"}
                        onClick={() => setFilter("all")}
                    >
                        全部
                        <span className="num text-muted-foreground">
                            {totalCount}
                        </span>
                    </Button>
                    <Button
                        id="workspace-tasks-filter-active"
                        type="button"
                        role="tab"
                        size="sm"
                        variant={filter === "active" ? "secondary" : "ghost"}
                        aria-selected={filter === "active"}
                        onClick={() => setFilter("active")}
                    >
                        进行中
                        <span className="num text-muted-foreground">
                            {activeCount}
                        </span>
                    </Button>
                    <Button
                        id="workspace-tasks-filter-attention"
                        type="button"
                        role="tab"
                        size="sm"
                        variant={filter === "attention" ? "secondary" : "ghost"}
                        aria-selected={filter === "attention"}
                        onClick={() => setFilter("attention")}
                    >
                        待处理
                        <span className="num text-muted-foreground">
                            {attentionCount}
                        </span>
                    </Button>
                </div>

                <Button
                    id="workspace-tasks-refresh"
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    aria-label="刷新任务列表"
                    disabled={query.isFetching}
                    onClick={() => {
                        void query.refetch()
                        if (filter !== "all") {
                            void allCountQuery.refetch()
                        }
                    }}
                >
                    <RefreshCwIcon
                        className={
                            query.isFetching
                                ? "size-3.5 animate-spin"
                                : "size-3.5"
                        }
                        aria-hidden="true"
                    />
                </Button>
            </div>

            {cancelFeedback && (
                <Alert variant="destructive" role="alert">
                    <AlertCircleIcon className="size-4" aria-hidden="true" />
                    <AlertDescription>{cancelFeedback}</AlertDescription>
                </Alert>
            )}

            {query.isPending && !query.data ? (
                <p className="py-6 text-center text-xs text-muted-foreground">
                    正在读取后台任务…
                </p>
            ) : query.isError ? (
                <Alert variant="destructive" role="alert">
                    <AlertCircleIcon className="size-4" aria-hidden="true" />
                    <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
                        <span>
                            {getErrorMessage(
                                query.error,
                                "后台任务列表加载失败",
                            )}
                        </span>
                        <Button
                            id="workspace-tasks-list-retry"
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => {
                                void query.refetch()
                                if (filter !== "all") {
                                    void allCountQuery.refetch()
                                }
                            }}
                        >
                            重试
                        </Button>
                    </AlertDescription>
                </Alert>
            ) : visibleItems.length === 0 ? (
                <p className="py-6 text-center text-xs text-muted-foreground">
                    {filter === "active"
                        ? "当前没有进行中的后台任务"
                        : filter === "attention"
                          ? "当前没有待核对或异常的任务"
                          : "暂无后台任务记录"}
                </p>
            ) : (
                <div className="max-h-96 space-y-2.5 overflow-y-auto pr-0.5">
                    {visibleItems.map((item) => (
                        <TaskCenterCard
                            key={`${item.source}:${item.id}`}
                            item={item}
                            onOpenDetail={(selected) => setDetailItem(selected)}
                            onRequestCancel={(selected) => {
                                if (
                                    selected.source !== "background_job" ||
                                    !selected.is_active ||
                                    !selected.can_cancel
                                ) {
                                    return
                                }
                                setCancelFeedback(null)
                                setCancelTarget(selected)
                            }}
                            onNavigate={onNavigate}
                        />
                    ))}
                    {query.hasNextPage ? (
                        <div className="flex justify-center pt-1">
                            <LoadingButton
                                id="workspace-tasks-load-more"
                                type="button"
                                size="sm"
                                variant="outline"
                                loading={query.isFetchingNextPage}
                                disabled={query.isFetchingNextPage}
                                onClick={() => void query.fetchNextPage()}
                            >
                                {query.isFetchingNextPage
                                    ? "正在加载更多…"
                                    : `加载更多（已显示 ${visibleItems.length} / ${filteredTotal}）`}
                            </LoadingButton>
                        </div>
                    ) : null}
                </div>
            )}

            {footer ? (
                <div className="border-t border-border pt-2">{footer}</div>
            ) : null}

            <TaskCenterDetailSheet
                key={
                    detailItem
                        ? `${detailItem.source}:${detailItem.id}`
                        : "empty"
                }
                item={detailItem}
                open={Boolean(detailItem)}
                onOpenChange={(open) => {
                    if (!open) setDetailItem(null)
                }}
                onRequestCancel={(selected) => {
                    if (
                        selected.source !== "background_job" ||
                        !selected.is_active ||
                        !selected.can_cancel
                    ) {
                        return
                    }
                    setCancelFeedback(null)
                    setCancelTarget(selected)
                }}
                onNavigate={onNavigate}
            />

            <Dialog
                open={Boolean(cancelTarget)}
                onOpenChange={(open) => {
                    if (!open && !cancelMutation.isPending) {
                        setCancelTarget(null)
                    }
                }}
            >
                <DialogContent
                    size="sm"
                    closeButtonId="workspace-tasks-cancel-dialog-close"
                    showCloseButton={!cancelMutation.isPending}
                >
                    <DialogHeader>
                        <DialogTitle>取消任务</DialogTitle>
                        <DialogDescription>
                            取消后尚未开始的部分不再执行；已经写入生效的行不会回滚，仍保持生效。
                        </DialogDescription>
                    </DialogHeader>
                    <DialogBody>
                        <p className="text-body-compact text-muted-foreground">
                            确认取消「{cancelTarget?.title}」？
                        </p>
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="workspace-tasks-cancel-back"
                            type="button"
                            variant="outline"
                            disabled={cancelMutation.isPending}
                            onClick={() => setCancelTarget(null)}
                        >
                            返回
                        </Button>
                        <LoadingButton
                            id="workspace-tasks-cancel-confirm"
                            type="button"
                            variant="destructive"
                            loading={cancelMutation.isPending}
                            disabled={cancelMutation.isPending}
                            onClick={() => void handleConfirmCancel()}
                        >
                            {cancelMutation.isPending ? "取消中…" : "确认取消"}
                        </LoadingButton>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </div>
    )
}

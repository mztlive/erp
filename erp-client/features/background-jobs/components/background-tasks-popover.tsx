"use client"

import * as React from "react"
import { ListTodoIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
    Popover,
    PopoverContent,
    PopoverTitle,
    PopoverTrigger,
} from "@/components/ui/popover"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { useRouter } from "@/lib/navigation"
import { hasPermission } from "@/lib/permissions"
import { cn } from "@/lib/utils"
import { WORKSPACE_OPEN_BACKGROUND_TASKS_EVENT } from "@/lib/workspace-tabs"
import { useTaskCenterActiveCountQuery } from "../hooks/queries"
import { TaskCenterList } from "./task-center-list"

const OPEN_CHILD_OVERLAY_SELECTOR = [
    '[data-slot="dialog-content"]:not([data-closed])',
    '[data-slot="alert-dialog-content"]:not([data-closed])',
    '[data-slot="sheet-content"]:not([data-closed])',
].join(", ")

function hasOpenChildOverlay(): boolean {
    if (typeof document === "undefined") return false
    return document.querySelector(OPEN_CHILD_OVERLAY_SELECTOR) !== null
}

export function BackgroundTasksPopover() {
    const [open, setOpen] = React.useState(false)
    const router = useRouter()

    React.useEffect(() => {
        const handleOpen = () => {
            setOpen(true)
        }
        window.addEventListener(
            WORKSPACE_OPEN_BACKGROUND_TASKS_EVENT,
            handleOpen,
        )
        return () => {
            window.removeEventListener(
                WORKSPACE_OPEN_BACKGROUND_TASKS_EVENT,
                handleOpen,
            )
        }
    }, [])

    const profileQuery = useAccountProfileQuery()
    const profile = profileQuery.data
    const countQuery = useTaskCenterActiveCountQuery(Boolean(profile))

    const activeCount = countQuery.data?.activeCount ?? 0
    const attentionCount = countQuery.data?.attentionCount ?? 0
    const badgeCount = countQuery.data?.badgeCount ?? 0
    const canViewBackgroundJobs = hasPermission(
        profile?.permissions,
        "background_job:list",
    )

    const handleOpenChange = React.useCallback<
        NonNullable<React.ComponentProps<typeof Popover>["onOpenChange"]>
    >((nextOpen, eventDetails) => {
        if (
            !nextOpen &&
            eventDetails?.reason !== "trigger-press" &&
            hasOpenChildOverlay()
        ) {
            eventDetails?.cancel()
            return
        }
        setOpen(nextOpen)
    }, [])

    const navigateAndClose = React.useCallback(
        (href: string) => {
            setOpen(false)
            router.push(href)
        },
        [router],
    )

    return (
        <Popover open={open} onOpenChange={handleOpenChange}>
            <PopoverTrigger
                render={
                    <Button
                        id="workspace-topbar-tasks-trigger"
                        data-workspace-nav="topnav-background-tasks"
                        variant="ghost"
                        size="icon-sm"
                        className="relative text-muted-foreground hover:text-foreground"
                        aria-label={
                            badgeCount > 0
                                ? `后台任务，${badgeCount} 项进行中或待处理`
                                : "后台任务"
                        }
                        title={
                            badgeCount > 0
                                ? `后台任务（${badgeCount} 项进行中或待处理）`
                                : "后台任务"
                        }
                    />
                }
            >
                <ListTodoIcon className="size-4" aria-hidden="true" />
                {badgeCount > 0 ? (
                    <span
                        id="workspace-topbar-tasks-badge"
                        className={cn(
                            "num pointer-events-none absolute top-0.5 right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-tiny leading-none font-semibold ring-2 ring-card",
                            attentionCount > 0 && activeCount === 0
                                ? "bg-destructive text-destructive-foreground"
                                : "bg-primary text-primary-foreground",
                        )}
                    >
                        {badgeCount > 99 ? "99+" : badgeCount}
                    </span>
                ) : null}
            </PopoverTrigger>
            <PopoverContent
                id="workspace-tasks-popover"
                data-slot="workspace-tasks-popover"
                align="end"
                collisionPadding={12}
                className="w-96 max-w-[calc(100vw-2rem)] min-w-0 gap-3"
            >
                <div className="flex items-center justify-between gap-2">
                    <PopoverTitle>后台任务</PopoverTitle>
                    {badgeCount > 0 ? (
                        <span className="num text-xs text-muted-foreground">
                            {activeCount > 0
                                ? `${activeCount} 项进行中`
                                : `${attentionCount} 项待处理`}
                        </span>
                    ) : null}
                </div>

                <TaskCenterList
                    enabled={open}
                    activeFallback={open}
                    onNavigate={() => setOpen(false)}
                    footer={
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            {canViewBackgroundJobs ? (
                                <Button
                                    id="workspace-tasks-open-background-jobs"
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={() =>
                                        navigateAndClose(
                                            "/governance/background-jobs",
                                        )
                                    }
                                >
                                    全部后台任务
                                </Button>
                            ) : null}
                            <Button
                                id="workspace-tasks-open-my-transfers"
                                type="button"
                                variant="ghost"
                                size="sm"
                                onClick={() =>
                                    navigateAndClose("/account/data-transfers")
                                }
                            >
                                个人文件任务
                            </Button>
                        </div>
                    }
                />
            </PopoverContent>
        </Popover>
    )
}

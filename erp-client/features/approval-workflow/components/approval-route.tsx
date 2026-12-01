"use client"

import {
    ArrowRightIcon,
    CheckIcon,
    CircleAlertIcon,
    Clock3Icon,
    MinusIcon,
    SkipForwardIcon,
} from "lucide-react"

import { StatusBadge } from "@/components/ui/status-badge"
import { cn } from "@/lib/utils"
import {
    displayActorName,
    displayExecutionStatus,
    displayReadableName,
    displayUnixSeconds,
} from "../display"
import type { ApprovalRoute as ApprovalRouteView } from "../types"

/** 本轮完整审批链条：状态与冻结人员均来自服务端，不按前端角色推断。 */
export function ApprovalRoute({
    route,
    orientation = "vertical",
}: {
    route: ApprovalRouteView
    orientation?: "vertical" | "horizontal"
}) {
    const horizontal = orientation === "horizontal"
    return (
        <ol
            aria-label="完整审批人链条"
            className={cn(
                "min-w-0 flex-1",
                horizontal ? "flex gap-5 overflow-x-auto py-2" : "space-y-5",
            )}
        >
            {route.nodes.map((node, index) => {
                const current =
                    node.result === "ACTIVE" || node.result === "BLOCKED"
                const approved = node.result === "APPROVED"
                const skipped = node.result === "SKIPPED"
                const failed =
                    node.result === "REJECTED" || node.result === "BLOCKED"
                const Icon = approved
                    ? CheckIcon
                    : failed
                      ? CircleAlertIcon
                      : current
                        ? Clock3Icon
                        : skipped
                          ? SkipForwardIcon
                          : MinusIcon
                const status =
                    node.result === "NOT_REACHED"
                        ? "未执行"
                        : displayExecutionStatus(node.result)
                return (
                    <li
                        key={node.key}
                        aria-current={current ? "step" : undefined}
                        className={cn(
                            "relative",
                            horizontal
                                ? "flex w-52 shrink-0 flex-col items-start gap-3 rounded-lg border border-border p-4 pr-8"
                                : "grid grid-cols-[2rem_minmax(0,1fr)] gap-x-3 gap-y-1",
                            horizontal &&
                                current &&
                                "border-warning-border bg-warning-soft/40",
                            horizontal &&
                                skipped &&
                                "border-border/70 bg-muted/30",
                        )}
                    >
                        {index < route.nodes.length - 1 ? (
                            horizontal ? (
                                <ArrowRightIcon
                                    aria-hidden="true"
                                    className="absolute top-6 right-2 size-4 text-muted-foreground"
                                />
                            ) : (
                                <span
                                    aria-hidden="true"
                                    className="absolute top-9 left-4 h-[calc(100%-12px)] w-px bg-border"
                                />
                            )
                        ) : null}
                        <span
                            aria-hidden="true"
                            className={cn(
                                "relative row-span-2 flex size-8 items-center justify-center rounded-full border",
                                approved
                                    ? "border-success-border bg-success-soft text-success-soft-foreground"
                                    : failed
                                      ? "border-destructive-border bg-destructive/10 text-destructive"
                                      : current
                                        ? "border-warning-border bg-warning-soft text-warning-soft-foreground ring-4 ring-warning/5"
                                        : skipped
                                          ? "border-neutral-border bg-neutral-soft text-neutral-soft-foreground"
                                          : "border-border bg-background text-muted-foreground",
                            )}
                        >
                            <Icon className="size-4" />
                        </span>
                        <span
                            className={cn(
                                "text-body-compact wrap-anywhere",
                                current ? "font-semibold" : "font-medium",
                                skipped && "text-muted-foreground",
                            )}
                        >
                            {displayReadableName(node.name, node.key) ||
                                "审批节点未标注"}
                        </span>
                        {skipped ? (
                            <div
                                className={cn(
                                    "flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground wrap-anywhere",
                                    !horizontal && "col-start-2",
                                )}
                            >
                                <span>
                                    {displayActorName(node.assigneeName) ||
                                        "系统自动跳过"}
                                </span>
                                <StatusBadge
                                    tone="neutral"
                                    label={status}
                                    title={node.skipReason || status}
                                />
                            </div>
                        ) : (
                            <span
                                className={cn(
                                    "col-start-2 text-xs wrap-anywhere",
                                    approved
                                        ? "text-success-soft-foreground"
                                        : failed
                                          ? "text-destructive"
                                          : "text-muted-foreground",
                                )}
                            >
                                {displayActorName(node.assigneeName) ||
                                    "审批人未标注"}{" "}
                                · {status}
                            </span>
                        )}
                        {skipped && node.skipReason ? (
                            <p
                                title={node.skipReason}
                                className={cn(
                                    "text-xs text-muted-foreground whitespace-pre-wrap break-words",
                                    !horizontal && "col-start-2",
                                )}
                            >
                                {node.skipReason}
                            </p>
                        ) : null}
                        {node.execution?.decidedAt ? (
                            <time
                                className={cn(
                                    "num text-xs text-muted-foreground",
                                    !horizontal && "col-start-2",
                                )}
                                dateTime={
                                    displayUnixSeconds(node.execution.decidedAt)
                                        ?.dateTime
                                }
                            >
                                {
                                    displayUnixSeconds(node.execution.decidedAt)
                                        ?.label
                                }
                            </time>
                        ) : null}
                        {node.execution?.decisionReason ? (
                            <p
                                className={cn(
                                    "col-start-2 mt-1 rounded-lg border px-3 py-2 text-xs whitespace-pre-wrap break-words",
                                    approved
                                        ? "border-success-border bg-success-soft text-success-soft-foreground"
                                        : failed
                                          ? "border-destructive-border bg-destructive-soft text-destructive-soft-foreground"
                                          : "border-border bg-muted text-foreground",
                                )}
                            >
                                {node.execution.decisionReason}
                            </p>
                        ) : null}
                    </li>
                )
            })}
        </ol>
    )
}

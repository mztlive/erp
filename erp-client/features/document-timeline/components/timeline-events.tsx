"use client"
import { BanIcon, CheckIcon, XIcon } from "lucide-react"
import {
    StatusBadge,
    statusToneMarkerClass,
} from "@/components/ui/status-badge"
import {
    Timeline,
    TimelineItem,
    TimelineMarker,
    TimelineTitle,
} from "@/components/ui/timeline"
import { MoneyValue } from "@/components/business"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    formatDate,
    formatDateTime,
    formatTime,
    unixSecondsToIsoOrEmpty,
} from "@/lib/datetime"
import { approvalResultText } from "@/lib/ui-text"
import { cn } from "@/lib/utils"
import type { TimelineEvent } from "../types"

const approvalPresentation = {
    APPROVED: {
        label: approvalResultText.approved,
        tone: "success",
        icon: CheckIcon,
        marker: statusToneMarkerClass.success,
    },
    REJECTED: {
        label: approvalResultText.rejected,
        tone: "destructive",
        icon: XIcon,
        marker: statusToneMarkerClass.destructive,
    },
    CANCELLED: {
        label: approvalResultText.cancelled,
        tone: "neutral",
        icon: BanIcon,
        marker: statusToneMarkerClass.neutral,
    },
} as const

export function TimelineEvents({
    events,
    idPrefix,
    groupByDate = false,
    currentDocument,
    plainApprovalReasons = false,
}: {
    events: TimelineEvent[]
    idPrefix: string
    groupByDate?: boolean
    currentDocument?: { type: string; id: string }
    plainApprovalReasons?: boolean
}) {
    if (events.length === 0)
        return (
            <p className="py-5 text-xs text-muted-foreground">
                暂无相关业务动态。
            </p>
        )
    if (groupByDate) {
        const groups = new Map<string, TimelineEvent[]>()
        for (const event of events) {
            const date = formatDate(unixSecondsToIsoOrEmpty(event.occurred_at))
            const group = groups.get(date) ?? []
            group.push(event)
            groups.set(date, group)
        }
        return (
            <div className="space-y-6">
                {Array.from(groups, ([date, items]) => (
                    <section key={date} aria-label={date} className="space-y-3">
                        <h3 className="text-xs font-medium text-muted-foreground">
                            {date}
                        </h3>
                        <TimelineEventList
                            events={items}
                            idPrefix={idPrefix}
                            timeOnly
                            currentDocument={currentDocument}
                            plainApprovalReasons={plainApprovalReasons}
                        />
                    </section>
                ))}
            </div>
        )
    }
    return (
        <TimelineEventList
            events={events}
            idPrefix={idPrefix}
            currentDocument={currentDocument}
            plainApprovalReasons={plainApprovalReasons}
        />
    )
}

export function resolveTimelineEventHref(event: TimelineEvent): string | null {
    const docNo = event.document_number.trim()
    if (event.document_type === "sales_return_case") {
        if (docNo) {
            return `/sales/returns?tab=sales&q=${encodeURIComponent(docNo)}`
        }
        return "/sales/returns?tab=sales"
    }
    if (event.document_type === "purchase_return_order") {
        if (docNo && (!event.href || event.href.includes("/sales/orders/"))) {
            return `/sales/returns?tab=purchase&q=${encodeURIComponent(docNo)}`
        }
    }
    return event.href ?? null
}

function TimelineEventList({
    events,
    idPrefix,
    timeOnly = false,
    currentDocument,
    plainApprovalReasons = false,
}: {
    events: TimelineEvent[]
    idPrefix: string
    timeOnly?: boolean
    currentDocument?: { type: string; id: string }
    plainApprovalReasons?: boolean
}) {
    return (
        <Timeline aria-label="业务时间线">
            {events.map((event) => {
                const isCurrentDocument =
                    currentDocument != null &&
                    currentDocument.id === event.document_id &&
                    (currentDocument.type === event.document_type ||
                        (currentDocument.type === "sales_order" &&
                            event.document_type === "voucher_sales_order"))
                const approval = event.approval
                const presentation = approval
                    ? approvalPresentation[approval.result]
                    : undefined
                const Icon = presentation?.icon
                const rejected = approval?.result === "REJECTED"
                const occurredIso = new Date(
                    event.occurred_at * 1000,
                ).toISOString()
                const showActor =
                    Boolean(event.actor_name) &&
                    event.actor_name !== "审批流程" &&
                    !(
                        event.id.startsWith("allocation:") &&
                        event.actor_name === "未记录操作人"
                    )
                const eventHref = resolveTimelineEventHref(event)
                return (
                    <TimelineItem key={event.id} className="min-w-0 pb-6">
                        <TimelineMarker
                            aria-hidden="true"
                            className={presentation?.marker}
                        >
                            {Icon ? (
                                <Icon className="size-3.5" />
                            ) : (
                                <span className="size-1.5 rounded-full bg-muted-foreground" />
                            )}
                        </TimelineMarker>
                        <TimelineTitle className="flex min-h-6 min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
                            <span className="min-w-0 break-words">
                                {approval
                                    ? (approval.node_name ??
                                      (event.title &&
                                      event.title !== "通过" &&
                                      event.title !== "驳回"
                                          ? event.title
                                          : "审批决定"))
                                    : event.title}
                            </span>
                            {presentation && (
                                <StatusBadge
                                    tone={presentation.tone}
                                    icon={presentation.icon}
                                    label={presentation.label}
                                />
                            )}
                        </TimelineTitle>
                        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                            <time className="num" dateTime={occurredIso}>
                                {timeOnly
                                    ? formatTime(occurredIso)
                                    : formatDateTime(occurredIso, "full")}
                            </time>
                            {showActor && <span>{event.actor_name}</span>}
                            {approval?.round_no != null && (
                                <span>第 {approval.round_no} 轮</span>
                            )}
                            {event.after_submission && (
                                <StatusBadge
                                    tone="warning"
                                    label="本次提交后新动态"
                                />
                            )}
                        </div>
                        {!isCurrentDocument && (
                            <p className="mt-1 text-xs text-muted-foreground">
                                {event.document_label}
                                {event.document_number
                                    ? ` · ${event.document_number}`
                                    : " · 未记录单号"}
                            </p>
                        )}
                        {event.amount != null && (
                            <p className="mt-2 text-body-compact">
                                {event.amount_label}：
                                <MoneyValue value={event.amount} />
                            </p>
                        )}
                        {event.business_date && (
                            <p className="mt-1 text-xs text-muted-foreground">
                                业务日期：{event.business_date}
                            </p>
                        )}
                        {event.details.length > 0 && (
                            <div
                                className={cn(
                                    "mt-2 text-xs",
                                    rejected && !plainApprovalReasons
                                        ? "rounded-lg border border-destructive-border bg-destructive-soft px-3 py-2 text-destructive-soft-foreground"
                                        : "text-muted-foreground",
                                )}
                            >
                                {rejected && (
                                    <p className="mb-1 font-medium">
                                        {approvalResultText.rejectionReason}
                                    </p>
                                )}
                                <ul className="space-y-1">
                                    {event.details.map((detail, index) => (
                                        <li
                                            key={`${event.id}-${index}`}
                                            className="whitespace-pre-wrap break-words"
                                        >
                                            {detail}
                                        </li>
                                    ))}
                                </ul>
                            </div>
                        )}
                        {eventHref && !isCurrentDocument && (
                            <a
                                id={`${idPrefix}-open-${toAutomationIdSegment(event.id)}`}
                                href={eventHref}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="mt-2 inline-block text-xs text-primary underline-offset-4 hover:underline"
                            >
                                打开{event.document_label}
                            </a>
                        )}
                    </TimelineItem>
                )
            })}
        </Timeline>
    )
}

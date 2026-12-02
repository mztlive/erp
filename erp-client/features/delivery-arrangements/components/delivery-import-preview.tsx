"use client"

import { useState } from "react"

import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import { regionFullName, type RegionIndex } from "@/features/regions"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compactFixed } from "@/lib/fixed-decimal"
import type {
    DeliveryAllocationCore,
    DeliveryChangeCore,
    DeliveryImportIssueCore,
} from "../lib/delivery-sheet-codec"

const CHANGE_PAGE_SIZE = 30

export type DeliveryImportPreviewGroup = {
    key: string
    label: string
    unitName: string
    changes: readonly DeliveryChangeCore<DeliveryAllocationCore>[]
    summary: {
        summary: string
        status: string
        complete: boolean
        overAllocated?: boolean
    }
    blocking?: boolean
}

function addressText(
    address: DeliveryAllocationCore,
    regions: RegionIndex,
    unit: string,
) {
    const region =
        address.region_name?.trim() ||
        (address.region_code
            ? regionFullName(regions, address.region_code)
            : "")
    const qty = compactFixed(address.quantity)
    return `${address.recipient} · ${address.phone} · ${region}${address.address} · ${unit ? `${qty} ${unit}` : qty}`
}

export function DeliveryImportPreview({
    groups,
    issues,
    skipped,
    regions,
    filename,
    prefix,
    allowPartial = false,
    onDownloadIssues,
}: {
    groups: readonly DeliveryImportPreviewGroup[]
    issues: readonly DeliveryImportIssueCore[]
    skipped: number
    regions: RegionIndex
    filename: string
    prefix: string
    allowPartial?: boolean
    onDownloadIssues: () => void
}) {
    const [expandedKey, setExpandedKey] = useState("")
    const [visibleLimit, setVisibleLimit] = useState(CHANGE_PAGE_SIZE)
    const changed = groups.filter((group) => group.changes.length > 0)

    return (
        <div className="space-y-3">
            <p role="status" className="num break-words text-body-compact">
                {filename} · {changed.length} 项商品有地址变更
                {skipped > 0 ? ` · 跳过 ${skipped} 行重复地址` : ""}
                {issues.length > 0 ? ` · ${issues.length} 条问题` : ""}
            </p>

            {issues.length > 0 ? (
                <div className="space-y-2 rounded-lg border border-destructive/30 bg-destructive-soft/40 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <p className="text-body-compact font-medium text-destructive">
                            修改问题行后重新导入
                        </p>
                        <Button
                            id={`${prefix}-download-issues`}
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={onDownloadIssues}
                        >
                            下载问题行
                        </Button>
                    </div>
                    <ul className="space-y-1 text-body-compact text-destructive">
                        {issues.slice(0, 25).map((issue, index) => (
                            <li
                                key={`${issue.row}-${issue.label}-${index}`}
                                className="break-words"
                            >
                                第 {issue.row} 行
                                {issue.label ? ` · ${issue.label}` : ""}：
                                {issue.message}
                            </li>
                        ))}
                    </ul>
                    {issues.length > 25 ? (
                        <p className="num text-xs text-muted-foreground">
                            下载问题行可查看全部 {issues.length} 条。
                        </p>
                    ) : null}
                </div>
            ) : null}

            {groups.length > 0 ? (
                <ul className="divide-y divide-border/70 rounded-lg border border-border/75">
                    {groups.map((group) => {
                        const id = `${prefix}-${toAutomationIdSegment(group.key)}`
                        const isExpanded = expandedKey === group.key
                        const isBlocking = Boolean(
                            group.blocking ??
                            (!allowPartial && !group.summary.complete),
                        )
                        const badge = group.summary.complete ? (
                            <StatusBadge
                                tone="success"
                                appearance="quiet"
                                label="已配齐"
                            />
                        ) : isBlocking ? (
                            <StatusBadge tone="destructive" label="待修正" />
                        ) : (
                            <StatusBadge
                                tone="warning"
                                appearance="quiet"
                                label="部分待补"
                            />
                        )

                        const visibleChanges = isExpanded
                            ? group.changes.slice(0, visibleLimit)
                            : []
                        const hasMoreChanges =
                            isExpanded && group.changes.length > visibleLimit

                        return (
                            <li
                                key={group.key}
                                className="space-y-2 px-3.5 py-2.5"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="min-w-0 flex-1 space-y-0.5 break-words text-body-compact">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <p className="font-medium text-foreground">
                                                {group.label}
                                            </p>
                                            {badge}
                                        </div>
                                        <p
                                            className={
                                                isBlocking
                                                    ? "num text-xs text-destructive"
                                                    : "num text-xs text-muted-foreground"
                                            }
                                        >
                                            {group.summary.summary}
                                            {!group.summary.complete &&
                                            group.summary.status
                                                ? ` · ${group.summary.status}`
                                                : ""}
                                        </p>
                                    </div>
                                    {group.changes.length > 0 ? (
                                        <Button
                                            id={`${id}-toggle`}
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            aria-expanded={isExpanded}
                                            aria-controls={`${id}-changes`}
                                            onClick={() => {
                                                if (isExpanded) {
                                                    setExpandedKey("")
                                                } else {
                                                    setExpandedKey(group.key)
                                                    setVisibleLimit(
                                                        CHANGE_PAGE_SIZE,
                                                    )
                                                }
                                            }}
                                        >
                                            {isExpanded
                                                ? "收起变更"
                                                : `查看 ${group.changes.length} 项变更`}
                                        </Button>
                                    ) : null}
                                </div>

                                <div id={`${id}-changes`} hidden={!isExpanded}>
                                    {isExpanded ? (
                                        <div className="space-y-2 rounded-md bg-muted/35 p-3 text-body-compact">
                                            <ul className="space-y-2">
                                                {visibleChanges.map(
                                                    (
                                                        { before, after },
                                                        index,
                                                    ) => (
                                                        <li
                                                            key={`${index}-${before?.recipient ?? ""}-${after?.recipient ?? ""}`}
                                                            className="break-words"
                                                        >
                                                            <p className="font-medium text-foreground">
                                                                {before && after
                                                                    ? "修改"
                                                                    : before
                                                                      ? "移除"
                                                                      : "新增"}
                                                            </p>
                                                            {before ? (
                                                                <p className="text-xs text-muted-foreground">
                                                                    {after
                                                                        ? "原地址 · "
                                                                        : ""}
                                                                    {addressText(
                                                                        before,
                                                                        regions,
                                                                        group.unitName,
                                                                    )}
                                                                </p>
                                                            ) : null}
                                                            {after ? (
                                                                <p className="text-xs text-foreground/90">
                                                                    {before
                                                                        ? "导入后 · "
                                                                        : ""}
                                                                    {addressText(
                                                                        after,
                                                                        regions,
                                                                        group.unitName,
                                                                    )}
                                                                </p>
                                                            ) : null}
                                                        </li>
                                                    ),
                                                )}
                                            </ul>
                                            {hasMoreChanges ? (
                                                <div className="flex items-center justify-between border-t border-border/60 pt-2">
                                                    <span className="num text-xs text-muted-foreground">
                                                        已显示{" "}
                                                        {visibleChanges.length}{" "}
                                                        / {group.changes.length}{" "}
                                                        项变更
                                                    </span>
                                                    <Button
                                                        id={`${id}-more-changes`}
                                                        type="button"
                                                        variant="outline"
                                                        size="xs"
                                                        onClick={() =>
                                                            setVisibleLimit(
                                                                (n) =>
                                                                    n +
                                                                    CHANGE_PAGE_SIZE,
                                                            )
                                                        }
                                                    >
                                                        再显示{" "}
                                                        {Math.min(
                                                            CHANGE_PAGE_SIZE,
                                                            group.changes
                                                                .length -
                                                                visibleLimit,
                                                        )}{" "}
                                                        项
                                                    </Button>
                                                </div>
                                            ) : null}
                                        </div>
                                    ) : null}
                                </div>
                            </li>
                        )
                    })}
                </ul>
            ) : null}
        </div>
    )
}

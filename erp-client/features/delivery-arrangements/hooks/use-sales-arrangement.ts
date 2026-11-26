"use client"

import * as React from "react"

import { useProductUnitNames } from "@/hooks/use-product-unit-names"
import type { ArrangementView } from "../api"
import {
    deriveArrangementSummary,
    type ArrangementLineMeta,
    type DerivedArrangementLine,
    type DerivedArrangementSummary,
} from "../lib/arrangement-model"
import { useArrangement } from "./queries"

export type SalesArrangementState = Readonly<{
    enabled: boolean
    query: ReturnType<typeof useArrangement>
    data?: ArrangementView
    summary?: DerivedArrangementSummary
    lineMap: ReadonlyMap<string, DerivedArrangementLine>
    unitLabels: Readonly<Record<string, string>>
    hasPending: boolean
    sourceChanged: boolean
    needsAttention: boolean
}>

/** 销售单详情共享的履约收货安排状态，供概览摘要、Tab 徽标、侧边栏提醒与交付明细表共用。 */
export function useSalesArrangement({
    salesOrderId,
    enabled,
    lineMeta,
}: {
    salesOrderId: string
    enabled: boolean
    lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
}): SalesArrangementState {
    const query = useArrangement("sales-orders", salesOrderId, enabled)
    const { names } = useProductUnitNames(
        [],
        enabled && Boolean(query.data?.lines.length),
    )

    const summary = React.useMemo(
        () =>
            enabled && query.data
                ? deriveArrangementSummary(query.data, lineMeta, names)
                : undefined,
        [enabled, query.data, lineMeta, names],
    )

    const lineMap = React.useMemo<ReadonlyMap<string, DerivedArrangementLine>>(
        () =>
            new Map((summary?.lines ?? []).map((line) => [line.lineId, line])),
        [summary],
    )

    const unitLabels = React.useMemo<Readonly<Record<string, string>>>(() => {
        const labels: Record<string, string> = {}
        for (const line of summary?.lines ?? []) {
            if (line.unit) labels[line.lineId] = line.unit
        }
        return labels
    }, [summary])

    const hasPending = Boolean(
        enabled && summary && summary.overallStatus !== "complete",
    )
    const sourceChanged = Boolean(enabled && query.data?.source_changed)
    const needsAttention = hasPending || sourceChanged

    return React.useMemo(
        () => ({
            enabled,
            query,
            data: enabled ? query.data : undefined,
            summary,
            lineMap,
            unitLabels,
            hasPending,
            sourceChanged,
            needsAttention,
        }),
        [
            enabled,
            query,
            summary,
            lineMap,
            unitLabels,
            hasPending,
            sourceChanged,
            needsAttention,
        ],
    )
}

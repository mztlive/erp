"use client"

import * as React from "react"

import {
    defaultBatchDraft,
    type AcceptanceBatchSelection,
} from "@/features/sales-orders/lib/acceptance-model"
import type { AcceptanceEligibleFact } from "@/features/sales-orders/lib/acceptance-types"

export type AcceptanceSelectionApi = ReturnType<typeof useAcceptanceSelection>

export function useAcceptanceSelection() {
    const [selected, setSelected] = React.useState<AcceptanceBatchSelection>(
        () => new Map(),
    )
    const skippedDrafts = React.useRef<AcceptanceBatchSelection>(new Map())

    const skipFact = React.useCallback((fulfillmentLineId: string) => {
        setSelected((prev) => {
            const next = new Map(prev)
            const draft = next.get(fulfillmentLineId)
            if (draft) skippedDrafts.current.set(fulfillmentLineId, draft)
            next.delete(fulfillmentLineId)
            return next
        })
    }, [])

    const includeFact = React.useCallback((fact: AcceptanceEligibleFact) => {
        setSelected((prev) => {
            const next = new Map(prev)
            next.set(
                fact.fulfillmentLineId,
                prev.get(fact.fulfillmentLineId) ??
                    skippedDrafts.current.get(fact.fulfillmentLineId) ??
                    defaultBatchDraft(fact),
            )
            return next
        })
    }, [])

    const updateDraft = React.useCallback(
        (fulfillmentLineId: string, patch: Partial<{ qty: string }>) => {
            setSelected((prev) => {
                const current = prev.get(fulfillmentLineId)
                if (!current) return prev
                const next = new Map(prev)
                next.set(fulfillmentLineId, { ...current, ...patch })
                return next
            })
        },
        [],
    )

    const replace = React.useCallback((next: AcceptanceBatchSelection) => {
        skippedDrafts.current.clear()
        setSelected(next)
    }, [])

    const reset = React.useCallback(() => {
        skippedDrafts.current.clear()
        setSelected(new Map())
    }, [])

    return {
        selected,
        skipFact,
        includeFact,
        updateDraft,
        replace,
        reset,
    }
}

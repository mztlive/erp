"use client"

import * as React from "react"
import type { PaginationState } from "@tanstack/react-table"

import type { LedgerPatchUrl } from "./use-inventory-ledger-url-state"

export interface InventoryLedgerPaginationInput {
    pageSize: number
    page: number
    patchUrl: LedgerPatchUrl
}

export function useInventoryLedgerPagination({
    pageSize,
    page,
    patchUrl,
}: InventoryLedgerPaginationInput) {
    const [pagination, setPagination] = React.useState<PaginationState>({
        pageIndex: Math.max(0, page - 1),
        pageSize,
    })

    const resetPagination = React.useCallback(() => {
        setPagination((p) => (p.pageIndex === 0 ? p : { ...p, pageIndex: 0 }))
    }, [])

    const handlePaginationChange = React.useCallback(
        (next: PaginationState) => {
            setPagination(next)
            patchUrl(
                {
                    page:
                        next.pageIndex === 0
                            ? null
                            : String(next.pageIndex + 1),
                    pageSize: String(next.pageSize),
                },
                { replace: true },
            )
        },
        [patchUrl],
    )

    // URL（页码 / pageSize）变化时同步分页状态
    React.useEffect(() => {
        const expectedPageIndex = Math.max(0, page - 1)
        setPagination((current) =>
            current.pageIndex === expectedPageIndex &&
            current.pageSize === pageSize
                ? current
                : { pageIndex: expectedPageIndex, pageSize },
        )
    }, [page, pageSize])

    return { pagination, resetPagination, handlePaginationChange }
}

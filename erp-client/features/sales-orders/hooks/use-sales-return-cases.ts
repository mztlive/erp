"use client"

import { useMemo } from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { fetchSalesOrderDetail } from "@/features/sales-orders/api/sales-orders"

import {
    cancelSalesReturnCaseApproval,
    completeSalesReturnCase,
    confirmSalesReturnCredit,
    createSalesReturnCase,
    createSalesReturnCasesBatch,
    fetchSalesReturnCase,
    fetchSalesReturnCases,
    keepSalesReturnInWarehouse,
    procurementReturnSalesReturnCase,
    reshipSalesReturnCase,
    submitSalesReturnCase,
    updateSalesReturnCaseDraft,
    voidSalesReturnCase,
    waiveSupplierRecovery,
    warehouseInspectSalesReturnCase,
    type SalesReturnCaseListParams,
    type SalesReturnCaseRow,
    type SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import { queryKeyRoots } from "@/lib/query-key-roots"

const OPEN_RETURN_STATUSES: readonly SalesReturnCaseStatus[] = [
    "draft",
    "in_approval",
    "rejected",
    "pending_warehouse_acceptance",
    "pending_procurement",
    "pending_finance",
    "processing",
]

export const salesReturnCaseKeys = {
    all: queryKeyRoots.salesReturnCases,
    detail: (id: string) =>
        [...queryKeyRoots.salesReturnCases, "detail", id] as const,
    list: (params: SalesReturnCaseListParams) =>
        [...queryKeyRoots.salesReturnCases, "list", params] as const,
    openSummary: (salesOrderId: string) =>
        [
            ...queryKeyRoots.salesReturnCases,
            "open-summary",
            salesOrderId,
        ] as const,
}

export function useSalesReturnSourceOrderQuery(salesOrderId: string) {
    return useQuery({
        queryKey: [...queryKeyRoots.salesOrders, "return-source", salesOrderId],
        queryFn: () =>
            fetchSalesOrderDetail(
                salesOrderId,
                undefined,
                undefined,
                undefined,
                { sourceOnly: true },
            ),
        enabled: Boolean(salesOrderId),
    })
}

export function useSalesReturnCasesQuery(
    params: SalesReturnCaseListParams,
    enabled = true,
) {
    return useQuery({
        queryKey: salesReturnCaseKeys.list(params),
        queryFn: () => fetchSalesReturnCases(params),
        enabled,
    })
}

export function useSalesReturnCaseQuery(id: string, enabled = true) {
    return useQuery({
        queryKey: salesReturnCaseKeys.detail(id),
        queryFn: () => fetchSalesReturnCase(id),
        enabled: enabled && Boolean(id),
    })
}

/**
 * 准确统计单张销售单下未完结（处理中）的售后处理单数量、行级覆盖与总单数：
 * 分别按在途状态查询 total，避免 50 条历史单据截断掩盖在途售后。
 */
export function useSalesOrderOpenReturnsSummary(
    salesOrderId: string,
    enabled: boolean,
) {
    const query = useQuery({
        queryKey: salesReturnCaseKeys.openSummary(salesOrderId),
        enabled: enabled && Boolean(salesOrderId),
        queryFn: async () => {
            const [allPage, ...openPages] = await Promise.all([
                fetchSalesReturnCases({
                    salesOrderId,
                    page: 1,
                    pageSize: 1,
                }),
                ...OPEN_RETURN_STATUSES.map((status) =>
                    fetchSalesReturnCases({
                        salesOrderId,
                        status,
                        page: 1,
                        pageSize: 100,
                    }),
                ),
            ])
            const openCount = openPages.reduce(
                (sum, page) => sum + page.total,
                0,
            )
            const openItems: SalesReturnCaseRow[] = openPages.flatMap(
                (page) => page.items,
            )
            return {
                totalCount: allPage.total,
                openCount,
                openItems,
            }
        },
    })

    const openLineCounts = useMemo(() => {
        const counts = new Map<string, number>()
        for (const item of query.data?.openItems ?? []) {
            const seenInCase = new Set<string>()
            for (const line of item.lines) {
                if (seenInCase.has(line.salesOrderLineId)) continue
                seenInCase.add(line.salesOrderLineId)
                counts.set(
                    line.salesOrderLineId,
                    (counts.get(line.salesOrderLineId) ?? 0) + 1,
                )
            }
        }
        return counts
    }, [query.data?.openItems])

    return {
        ...query,
        totalCount: query.data?.totalCount ?? 0,
        openCount: query.data?.openCount ?? 0,
        openItems: query.data?.openItems ?? [],
        openLineCounts,
    }
}

function useInvalidateAfterSalesReturnMutation() {
    const queryClient = useQueryClient()
    return async (salesOrderId?: string) => {
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesReturnCases,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesOrders,
        })
        await Promise.all(
            [
                queryKeyRoots.workItems,
                queryKeyRoots.approvals,
                queryKeyRoots.workspaceHome,
                queryKeyRoots.purchaseOrders,
                queryKeyRoots.purchaseReturnOrders,
                queryKeyRoots.fulfillmentOperations,
                queryKeyRoots.customerReceivables,
                queryKeyRoots.invoiceRequests,
                queryKeyRoots.supplierPayables,
                ["actual-profit-loss"] as const,
                ["document-timeline"] as const,
                ["inventory"] as const,
            ].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
        )
        if (salesOrderId) {
            await queryClient.invalidateQueries({
                queryKey: [
                    ...queryKeyRoots.salesOrders,
                    "detail",
                    salesOrderId,
                ],
            })
        }
    }
}

export function useCreateSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: createSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useCreateSalesReturnCasesBatchMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: createSalesReturnCasesBatch,
        onSuccess: async (result, input) => {
            await invalidate(
                input.salesOrderId || result.cases[0]?.salesOrderId,
            )
        },
    })
}

export function useUpdateSalesReturnCaseDraftMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: updateSalesReturnCaseDraft,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useSubmitSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: submitSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useCancelSalesReturnCaseApprovalMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: cancelSalesReturnCaseApproval,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useReshipSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: reshipSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useWarehouseInspectSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: warehouseInspectSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useCompleteSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: completeSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useConfirmSalesReturnCreditMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: confirmSalesReturnCredit,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useKeepSalesReturnInWarehouseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: keepSalesReturnInWarehouse,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useVoidSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: voidSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useWaiveSupplierRecoveryMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: waiveSupplierRecovery,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

export function useProcurementReturnSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: procurementReturnSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

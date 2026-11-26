"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
    completeSalesReturnCase,
    createSalesReturnCase,
    fetchSalesReturnCase,
    fetchSalesReturnCases,
    reshipSalesReturnCase,
    voidSalesReturnCase,
    warehouseInspectSalesReturnCase,
    type SalesReturnCaseListParams,
} from "@/features/sales-orders/api/sales-return-cases"
import { queryKeyRoots } from "@/lib/query-key-roots"

export const salesReturnCaseKeys = {
    all: queryKeyRoots.salesReturnCases,
    detail: (id: string) =>
        [...queryKeyRoots.salesReturnCases, "detail", id] as const,
    list: (params: SalesReturnCaseListParams) =>
        [...queryKeyRoots.salesReturnCases, "list", params] as const,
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

export function useSalesReturnCaseQuery(id: string) {
    return useQuery({
        queryKey: salesReturnCaseKeys.detail(id),
        queryFn: () => fetchSalesReturnCase(id),
        enabled: Boolean(id),
    })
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
                queryKeyRoots.workspaceHome,
                queryKeyRoots.purchaseOrders,
                queryKeyRoots.purchaseReturnOrders,
                queryKeyRoots.fulfillmentOperations,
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

export function useVoidSalesReturnCaseMutation() {
    const invalidate = useInvalidateAfterSalesReturnMutation()
    return useMutation({
        mutationFn: voidSalesReturnCase,
        onSuccess: async (row) => {
            await invalidate(row.salesOrderId)
        },
    })
}

"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
    completeSalesReturnCase,
    createSalesReturnCase,
    fetchSalesReturnCases,
    reshipSalesReturnCase,
    voidSalesReturnCase,
    warehouseInspectSalesReturnCase,
    type SalesReturnCaseListParams,
} from "@/features/sales-orders/api/sales-return-cases"
import { queryKeyRoots } from "@/lib/query-key-roots"

export const salesReturnCaseKeys = {
    all: queryKeyRoots.salesReturnCases,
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

function useInvalidateAfterSalesReturnMutation() {
    const queryClient = useQueryClient()
    return async (salesOrderId?: string) => {
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesReturnCases,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesOrders,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.workItems,
        })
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

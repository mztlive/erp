"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
    createPurchaseReturnOrder,
    fetchPurchaseReturnOrders,
    outboundPurchaseReturnOrder,
    type PurchaseReturnOrderListQuery,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { queryKeyRoots } from "@/lib/query-key-roots"

export const purchaseReturnOrderKeys = {
    all: queryKeyRoots.purchaseReturnOrders,
    list: (params: PurchaseReturnOrderListQuery) =>
        [...queryKeyRoots.purchaseReturnOrders, "list", params] as const,
}

/**
 * 读取原采购单关联的采购退货。PurchaseReturnOrder 为 NO_APPROVAL，
 * 查询结果不含审批绑定，不得当作审批待办。
 *
 * @param purchaseOrderId 原采购单 ID；空值时不请求。
 */
export function usePurchaseReturnOrdersQuery(
    purchaseOrderId: string,
    enabled: boolean,
) {
    const client = useQueryClient()
    const firstKey = purchaseReturnOrderKeys.list({ purchaseOrderId })
    const baseline =
        client.getQueryData<
            Awaited<ReturnType<typeof fetchPurchaseReturnOrders>>
        >(firstKey)
    const scopeVersion = baseline?.scopeVersion
    return useQuery({
        queryKey: purchaseReturnOrderKeys.list({
            purchaseOrderId,
            scopeVersion,
        }),
        queryFn: () =>
            fetchPurchaseReturnOrders({ purchaseOrderId, scopeVersion }),
        enabled: enabled && purchaseOrderId.length > 0,
        select: (result) => result.rows,
    })
}

/** 读取全局采购退货队列（供售后与退货工作台按状态/单号查看与执行出库）。 */
export function usePurchaseReturnOrdersQueueQuery(
    params: { status?: string; purchaseReturnNo?: string },
    enabled = true,
) {
    return useQuery({
        queryKey: purchaseReturnOrderKeys.list(params),
        queryFn: () => fetchPurchaseReturnOrders(params),
        enabled,
    })
}

function useInvalidateAfterPurchaseReturnMutation() {
    const queryClient = useQueryClient()
    return async () => {
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.purchaseReturnOrders,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.purchaseOrders,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesReturnCases,
        })
        await queryClient.invalidateQueries({
            queryKey: queryKeyRoots.workItems,
        })
    }
}

export function useCreatePurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: createPurchaseReturnOrder,
        onSuccess: async () => {
            await invalidate()
        },
    })
}

export function useOutboundPurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: outboundPurchaseReturnOrder,
        onSuccess: async () => {
            await invalidate()
        },
    })
}

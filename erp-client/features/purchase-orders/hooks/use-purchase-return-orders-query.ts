"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
    cancelPurchaseReturnOrderApproval,
    completePurchaseReturnOrder,
    createPurchaseReturnOrder,
    fetchPurchaseReturnOrder,
    fetchPurchaseReturnOrders,
    outboundPurchaseReturnOrder,
    submitPurchaseReturnOrder,
    updatePurchaseReturnOrderDraft,
    voidPurchaseReturnOrder,
    type PurchaseReturnOrderListQuery,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { queryKeyRoots } from "@/lib/query-key-roots"

export const purchaseReturnOrderKeys = {
    all: queryKeyRoots.purchaseReturnOrders,
    detail: (id: string) =>
        [...queryKeyRoots.purchaseReturnOrders, "detail", id] as const,
    list: (params: PurchaseReturnOrderListQuery) =>
        [...queryKeyRoots.purchaseReturnOrders, "list", params] as const,
}

/**
 * 读取原采购单关联的采购退货。
 *
 * @param purchaseOrderId 原采购单 ID；空值时不请求。
 */
export function usePurchaseReturnOrdersQuery(
    purchaseOrderId: string,
    enabled: boolean,
) {
    return useQuery({
        queryKey: purchaseReturnOrderKeys.list({ purchaseOrderId }),
        queryFn: () => fetchPurchaseReturnOrders({ purchaseOrderId }),
        enabled: enabled && purchaseOrderId.length > 0,
        select: (result) => result.rows,
    })
}

export function usePurchaseReturnOrderQuery(id: string, enabled = true) {
    return useQuery({
        queryKey: purchaseReturnOrderKeys.detail(id),
        queryFn: () => fetchPurchaseReturnOrder(id),
        enabled: enabled && id.length > 0,
    })
}

/** 读取全局采购退货队列（供售后与退货工作台按状态/单号/分页查看与执行出库）。 */
export function usePurchaseReturnOrdersQueueQuery(
    params: {
        status?: string
        purchaseReturnNo?: string
        page?: number
        pageSize?: number
    },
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
        await Promise.all([
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.purchaseReturnOrders,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.purchaseOrders,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.salesReturnCases,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.salesOrders,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.workItems,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.approvals,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.workspaceHome,
            }),
            queryClient.invalidateQueries({
                queryKey: queryKeyRoots.supplierPayables,
            }),
            queryClient.invalidateQueries({
                queryKey: ["document-timeline"],
            }),
            queryClient.invalidateQueries({
                queryKey: ["inventory"],
            }),
        ])
    }
}

export function useCreatePurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: createPurchaseReturnOrder,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useUpdatePurchaseReturnOrderDraftMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: updatePurchaseReturnOrderDraft,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useSubmitPurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: submitPurchaseReturnOrder,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useCancelPurchaseReturnOrderApprovalMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: cancelPurchaseReturnOrderApproval,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useOutboundPurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: outboundPurchaseReturnOrder,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useCompletePurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: completePurchaseReturnOrder,
        onSuccess: () => {
            void invalidate()
        },
    })
}

export function useVoidPurchaseReturnOrderMutation() {
    const invalidate = useInvalidateAfterPurchaseReturnMutation()
    return useMutation({
        mutationFn: voidPurchaseReturnOrder,
        onSuccess: () => {
            void invalidate()
        },
    })
}

"use client"

import { useMemo } from "react"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import { useScopedListQuery } from "@/lib/use-scoped-list-query"
import { confirmDirectReturn, syncReturnFinance } from "../api/direct-returns"
import { approvalKeys } from "@/features/approval-workflow/queries"
import {
    acquireDraftEditToken,
    cancelPurchaseOrderApproval,
    createPurchaseOrdersFromSourcing,
    fetchCreationBases,
    fetchPurchaseOrderCenter,
    fetchPurchaseOrderExportData,
    fetchPurchaseOrders,
    maintainPurchaseSource,
    savePurchaseOrderDraft,
    startPurchaseChange,
    submitPurchaseChange,
    voidPurchaseChange,
    submitPurchaseOrderForReview,
    voidPurchaseOrderDraft,
    waivePurchaseFreight,
} from "@/features/purchase-orders/api/purchase-orders"
import type {
    CreationBasesQuery,
    PurchaseOrderListQuery,
} from "@/features/purchase-orders/api/purchase-orders"
import { fetchPurchaseDeliveryOptions } from "@/features/purchase-orders/api/purchase-delivery-options"
import {
    confirmExpenseOccurrence,
    createExpensePurchase,
    type ConfirmExpenseOccurrenceInput,
    type CreateExpensePurchaseInput,
} from "@/features/purchase-orders/api/purchase-expenses"
import { inquiryExpenseCandidatesKey } from "./expense-source-queries"
import { workItemKeys } from "@/features/work-items/queries"
import { queryKeyRoots } from "@/lib/query-key-roots"

export const purchaseOrderKeys = {
    all: ["purchase-orders"] as const,
    lists: () => [...purchaseOrderKeys.all, "list"] as const,
    list: (query: PurchaseOrderListQuery) =>
        [...purchaseOrderKeys.lists(), query] as const,
    detail: (id: string) => [...purchaseOrderKeys.all, "detail", id] as const,
    center: (
        id: string,
        options?: { changeOrderId?: string; scopeVersion?: string },
    ) =>
        [
            ...purchaseOrderKeys.detail(id),
            {
                changeOrderId: options?.changeOrderId ?? "",
                scopeVersion: options?.scopeVersion,
            },
        ] as const,
    creationBases: () => [...purchaseOrderKeys.all, "creation-bases"] as const,
    bases: (query: CreationBasesQuery = {}) =>
        [...purchaseOrderKeys.creationBases(), query] as const,
    exportData: (query: PurchaseOrderListQuery) =>
        [...purchaseOrderKeys.all, "export", query] as const,
    deliveryOptions: (id: string) =>
        [...purchaseOrderKeys.detail(id), "delivery-options"] as const,
}

/**
 * 采购单写操作成功后失效单据、审批实例与任务缓存。
 *
 * @param queryClient 当前 QueryClient。
 */
const invalidatePurchaseOrderApprovalCaches = async (
    queryClient: ReturnType<typeof useQueryClient>,
) => {
    await Promise.all([
        queryClient.invalidateQueries({ queryKey: purchaseOrderKeys.all }),
        queryClient.invalidateQueries({ queryKey: approvalKeys.all }),
        queryClient.invalidateQueries({ queryKey: workItemKeys.all }),
        queryClient.invalidateQueries({
            queryKey: queryKeyRoots.workspaceHome,
        }),
        queryClient.invalidateQueries({ queryKey: queryKeyRoots.salesOrders }),
        queryClient.invalidateQueries({
            queryKey: queryKeyRoots.salesReturnCases,
        }),
        queryClient.invalidateQueries({
            queryKey: queryKeyRoots.purchaseReturnOrders,
        }),
        queryClient.invalidateQueries({
            queryKey: queryKeyRoots.supplierPayables,
        }),
        queryClient.invalidateQueries({
            queryKey: ["document-timeline"],
        }),
    ])
}

export function usePurchaseOrdersQuery(
    query: PurchaseOrderListQuery,
    options?: { enabled?: boolean },
) {
    return useScopedListQuery({
        query,
        queryKey: purchaseOrderKeys.list,
        fetchPage: fetchPurchaseOrders,
        enabled: options?.enabled ?? true,
    })
}

/**
 * 读取采购修改原单或办理变更时可选的预计交付日上限与收件地址剩余量。
 *
 * @param purchaseOrderId 采购单 ID。
 * @param enabled 仅在编辑或变更对话框打开时读取。
 */
export function usePurchaseDeliveryOptionsQuery(
    purchaseOrderId: string,
    enabled: boolean,
) {
    return useQuery({
        queryKey: purchaseOrderKeys.deliveryOptions(purchaseOrderId),
        queryFn: () => fetchPurchaseDeliveryOptions(purchaseOrderId),
        enabled: enabled && Boolean(purchaseOrderId),
        staleTime: 0,
    })
}

export function usePurchaseOrderExportDataQuery(query: PurchaseOrderListQuery) {
    const mutation = useMutation({
        mutationFn: () => fetchPurchaseOrderExportData(query),
    })
    return { ...mutation, isFetching: mutation.isPending }
}

/**
 * 读取采购单对象中心。可按变更单 ID 精确挂上对应审批投影。
 *
 * @param purchaseOrderId 采购单 ID。
 * @param options.changeOrderId 任务或 URL 指定的采购变更单。
 */
export function usePurchaseOrderCenterQuery(
    purchaseOrderId: string,
    options?: { changeOrderId?: string },
) {
    const client = useQueryClient()
    const firstKey = purchaseOrderKeys.center(purchaseOrderId, {
        changeOrderId: options?.changeOrderId,
    })
    const baseline =
        client.getQueryData<
            Awaited<ReturnType<typeof fetchPurchaseOrderCenter>>
        >(firstKey)
    const scopeVersion = baseline?.scopeVersion
    const result = useQuery({
        queryKey: purchaseOrderKeys.center(purchaseOrderId, {
            changeOrderId: options?.changeOrderId,
            scopeVersion,
        }),
        queryFn: () =>
            fetchPurchaseOrderCenter(purchaseOrderId, {
                changeOrderId: options?.changeOrderId,
                scopeVersion,
            }),
        enabled: Boolean(purchaseOrderId),
    })
    const order = result.data
    const sourceLines = order?.currentContent.lines
    const { names, nameForUnit } = useProductUnitNames(
        sourceLines?.map((line) => line.skuId),
        Boolean(order),
    )
    const data = useMemo(() => {
        if (!order) return order
        const lines = order.currentContent.lines.map((line) => ({
            ...line,
            unitName: line.unitName ?? nameForUnit(line.unit, line.skuId),
        }))
        const linesById = new Map(lines.map((line) => [line.lineId, line]))
        const source = order.sourceSalesOrder
        return {
            ...order,
            currentContent: { ...order.currentContent, lines },
            sourceSalesOrder: source && {
                ...source,
                lines: source.lines.map((line) => ({
                    ...line,
                    unitName: names.get(line.unit.trim()),
                })),
            },
            fulfillmentQuantities: order.fulfillmentQuantities?.map((line) => ({
                ...line,
                unitName:
                    names.get(line.unit?.trim() ?? "") ??
                    linesById.get(line.lineId)?.unitName,
            })),
        }
    }, [order, names, nameForUnit])
    return { ...result, data }
}

export function useCreationBasesQuery(
    query: CreationBasesQuery = {},
    options?: { enabled?: boolean },
) {
    const result = useQuery({
        queryKey: purchaseOrderKeys.bases(query),
        queryFn: () => fetchCreationBases(query),
        enabled: options?.enabled ?? true,
    })
    const bases = result.data
    const { names } = useProductUnitNames([], Boolean(bases?.length))
    const data = useMemo(
        () =>
            bases?.map((basis) => ({
                ...basis,
                lines: basis.lines.map((line) => ({
                    ...line,
                    unitName: names.get(line.unit.trim()),
                })),
            })),
        [bases, names],
    )
    return { ...result, data }
}

export function useAcquireDraftTokenMutation() {
    return useMutation({
        mutationFn: acquireDraftEditToken,
    })
}

export function useSavePurchaseOrderDraftMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: savePurchaseOrderDraft,
        onSuccess: async (result, variables) => {
            if (result.status !== "succeeded") return
            await invalidatePurchaseOrderApprovalCaches(queryClient)
            void variables.purchaseOrderId
        },
    })
}

/**
 * 撤回尚未最终通过的采购单审批。成功后刷新单据、审批与任务缓存。
 */
export function useCancelPurchaseOrderApprovalMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: cancelPurchaseOrderApproval,
        onSuccess: async () => {
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 登记维持原采购。成功后刷新采购、任务、工作台与销售单缓存。
 */
export function useConfirmDirectReturnMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: confirmDirectReturn,
        retry: false,
        onSuccess: async () => {
            await invalidatePurchaseOrderApprovalCaches(queryClient)
            await queryClient.invalidateQueries({
                queryKey: ["purchase-return-orders"],
            })
            await queryClient.invalidateQueries({
                queryKey: ["sales-return-cases"],
            })
        },
    })
}

export function useMaintainPurchaseSourceMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: maintainPurchaseSource,
        onSuccess: async () => {
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/** 标记供应商不收运费；成功后刷新采购与销售单缓存。 */
export function useWaivePurchaseFreightMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: waivePurchaseFreight,
        onSuccess: async () => {
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 作废采购草稿。成功后刷新采购覆盖、采购任务、工作台与销售单缓存。
 */
export function useVoidPurchaseOrderMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: voidPurchaseOrderDraft,
        onSuccess: async (result) => {
            if (result.status !== "succeeded") return
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 提交采购单并启动统一审批。成功后失效单据、审批与任务缓存。
 */
export function useSubmitPurchaseOrderMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: submitPurchaseOrderForReview,
        onSuccess: async (result) => {
            if (result.status !== "succeeded") return
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 发起采购变更工作副本。成功后失效单据与审批缓存。
 */
export function useStartPurchaseChangeMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: startPurchaseChange,
        onSuccess: async (result) => {
            if (result.status !== "succeeded") return
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 提交采购变更并启动统一审批。成功后失效单据、审批与任务缓存。
 */
export function useSubmitPurchaseChangeMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: submitPurchaseChange,
        onSuccess: (result) => {
            if (result.status !== "succeeded") return
            void invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 作废采购改单草稿。成功后失效单据、审批与任务缓存。
 */
export function useVoidPurchaseChangeMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: voidPurchaseChange,
        onSuccess: async () => {
            await invalidatePurchaseOrderApprovalCaches(queryClient)
        },
    })
}

/**
 * 按选源结果一次创建多张采购单并提交审批。成功后失效列表、审批绑定与任务缓存。
 */
export function useCreateFromSourcingMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: createPurchaseOrdersFromSourcing,
        onSuccess: async (result) => {
            if (result.status !== "succeeded") return
            await Promise.all([
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.lists(),
                }),
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.creationBases(),
                    refetchType: "none",
                }),
                queryClient.invalidateQueries({ queryKey: approvalKeys.all }),
                queryClient.invalidateQueries({ queryKey: workItemKeys.all }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.workspaceHome,
                }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.salesOrders,
                }),
            ])
        },
    })
}

/** 从销售单追加费用采购单并提交审批；成功后刷新采购列表、审批、待办与销售单。 */
export function useCreateExpensePurchaseMutation(salesOrderId: string) {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: (input: CreateExpensePurchaseInput) =>
            createExpensePurchase(salesOrderId, input),
        onSuccess: async () => {
            await Promise.all([
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.lists(),
                }),
                queryClient.invalidateQueries({ queryKey: approvalKeys.all }),
                queryClient.invalidateQueries({ queryKey: workItemKeys.all }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.salesOrders,
                }),
                queryClient.invalidateQueries({
                    queryKey: inquiryExpenseCandidatesKey(salesOrderId),
                }),
            ])
        },
    })
}

/** 确认费用行已发生；成功后刷新采购详情与销售单附加费用。 */
export function useConfirmExpenseOccurrenceMutation(purchaseOrderId: string) {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: (input: {
            expenseLineId: string
            value: ConfirmExpenseOccurrenceInput
        }) =>
            confirmExpenseOccurrence(
                purchaseOrderId,
                input.expenseLineId,
                input.value,
            ),
        onSuccess: async () => {
            await Promise.all([
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.detail(purchaseOrderId),
                }),
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.lists(),
                }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.salesOrders,
                }),
            ])
        },
    })
}

export function useSyncReturnFinanceMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: syncReturnFinance,
        onSuccess: async () => {
            await Promise.all([
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.workspaceHome,
                }),
                queryClient.invalidateQueries({
                    queryKey: purchaseOrderKeys.all,
                }),
                queryClient.invalidateQueries({ queryKey: workItemKeys.all }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.salesOrders,
                }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.salesReturnCases,
                }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.purchaseReturnOrders,
                }),
                queryClient.invalidateQueries({
                    queryKey: queryKeyRoots.supplierPayables,
                }),
                queryClient.invalidateQueries({
                    queryKey: ["document-timeline"],
                }),
            ])
        },
    })
}

"use client"
import { isResourceAuthorizationPending } from "@/lib/resource-authorization"
import {
    useQuery,
    useQueries,
    useMutation,
    useQueryClient,
} from "@tanstack/react-query"
import { useAccountProfileQuery } from "@/features/auth/hooks/queries"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { hasPermission } from "@/lib/permissions"
import {
    listRequests,
    getRequest,
    getRequestSaveState,
    getRequestAmounts,
    getSalesOrderInvoiceLines,
    submitRequest,
    updateRequest,
    cancelRequest,
    closeRequest,
    normalizeInvoiceRequest,
    type RequestQuery,
} from "../api"
import {
    rememberSubmittedInvoiceRequest,
    submittedInvoiceRequest,
} from "../pending-detail"
export const requestKeys = { all: queryKeyRoots.invoiceRequests }
/** 当前账号的申请与查询能力，服务端仍执行最终授权。 */
export function useInvoiceRequestPermissions() {
    const profile = useAccountProfileQuery()
    return {
        isPending: profile.isPending,
        userId: profile.data?.userid,
        canRead: hasPermission(
            profile.data?.permissions,
            "sales_invoice_request:list",
        ),
        canReadDetail: hasPermission(
            profile.data?.permissions,
            "sales_invoice_request:detail",
        ),
        canSubmit: hasPermission(
            profile.data?.permissions,
            "sales_invoice_request:submit",
        ),
        canCancel: hasPermission(
            profile.data?.permissions,
            "sales_invoice_request:cancel",
        ),
        canReadSalesOrder: hasPermission(
            profile.data?.permissions,
            "sales_order:detail",
        ),
    }
}
/** 分页查询；隐藏无权限内容时不发送请求。 */
export const useInvoiceRequests = (query: RequestQuery, enabled = true) =>
    useQuery({
        queryKey: [...requestKeys.all, "list", query],
        queryFn: () => listRequests(query),
        refetchInterval: (state) =>
            isResourceAuthorizationPending(state.state.error) ? 2000 : false,
        enabled,
    })
/** 详情查询支持从销售单、集中列表和工作台进入。 */
export const useInvoiceRequest = (id?: string) => {
    const seeded = id ? submittedInvoiceRequest(id) : undefined
    return useQuery({
        queryKey: [...requestKeys.all, "detail", id],
        queryFn: () => getRequest(id!),
        enabled: Boolean(id),
        ...(seeded ? { initialData: seeded, initialDataUpdatedAt: 0 } : {}),
    })
}
/** 保存结果未知时显式读取权威版本，不以缓存快照作为成功证据。 */
export const useInvoiceRequestSaveState = (id?: string) =>
    useQuery({
        queryKey: [...requestKeys.all, "save-state", id],
        queryFn: () => getRequestSaveState(id!),
        enabled: false,
        retry: false,
    })
/** 应收额度是服务端事实，禁止用列表合计替代。 */
export const useInvoiceRequestAmounts = (id?: string, enabled = true) =>
    useQuery({
        staleTime: 0,
        queryKey: [...requestKeys.all, "amounts", id],
        queryFn: () => getRequestAmounts(id!),
        enabled: Boolean(id) && enabled,
    })
/** 读取销售单生效版本商业明细，用于一键带入开票明细。 */
export const useSalesOrderInvoiceLines = (
    salesOrderId?: string,
    enabled = true,
) =>
    useQuery({
        queryKey: [...requestKeys.all, "sales-order-lines", salesOrderId],
        queryFn: () => getSalesOrderInvoiceLines(salesOrderId!),
        enabled: Boolean(salesOrderId) && enabled,
    })
/** 多结算主体逐笔核对准入；任一笔可申请才开放销售单入口。 */
export const useInvoiceRequestAvailability = (
    ids: string[],
    enabled: boolean,
) =>
    useQueries({
        queries: ids.map((id) => ({
            queryKey: [...requestKeys.all, "amounts", id],
            queryFn: () => getRequestAmounts(id),
            staleTime: 0,
            enabled,
        })),
    })
/** 审批与财务命令完成后刷新申请、票款、销售和任务。 */
export function useInvoiceRequestCommands() {
    const client = useQueryClient()
    const refresh = async () => {
        await Promise.all(
            [
                queryKeyRoots.invoiceRequests,
                queryKeyRoots.customerReceivables,
                queryKeyRoots.salesOrders,
                queryKeyRoots.workItems,
                queryKeyRoots.workspaceHome,
                queryKeyRoots.approvals,
            ].map((root) => client.invalidateQueries({ queryKey: root })),
        )
    }
    const submit = useMutation({
        mutationFn: submitRequest,
        onSuccess: async (payload) => {
            const request = normalizeInvoiceRequest(payload)
            if (request.id) rememberSubmittedInvoiceRequest(request)
            await refresh()
        },
    })
    const cancel = useMutation({
        mutationFn: cancelRequest,
        onSuccess: refresh,
    })
    const close = useMutation({
        mutationFn: closeRequest,
        onSuccess: async (payload) => {
            const request = normalizeInvoiceRequest(payload)
            if (request.id) rememberSubmittedInvoiceRequest(request)
            await refresh()
        },
    })
    const update = useMutation({
        mutationFn: updateRequest,
        onSuccess: async (payload) => {
            const request = normalizeInvoiceRequest(payload)
            if (request.id) rememberSubmittedInvoiceRequest(request)
            await refresh()
        },
    })
    return { submit, update, cancel, close, refresh }
}

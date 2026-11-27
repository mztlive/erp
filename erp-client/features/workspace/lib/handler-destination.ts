import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"

type HandlerFamily =
    | "approval"
    | "procurement"
    | "finance"
    | "fulfillment"
    | "exception"

type HandlerWorkspaceId =
    | "W01"
    | "W06"
    | "W05"
    | "W08"
    | "W10"
    | "W11"
    | "W12"
    | "W17"
    | "W18"
    | "W21"
    | "W26"
    | "W27"
    | "W29"

export type HandlerRegistration = Readonly<{
    workItemTypeLabel: string
    family: HandlerFamily
    destinationWorkspaceId: HandlerWorkspaceId
    baseHref: string
}>

/**
 * 客户端受控处理器注册表。
 *
 * 服务端只提供固定 handler key 与工作面编号；客户端从本表解析本地路由，
 * 不接受服务端下发的任意 URL。
 */
export const HANDLER_REGISTRY: Readonly<Record<string, HandlerRegistration>> = {
    sales_inquiry_processing: {
        workItemTypeLabel: "询价处理",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/procurement/inquiries",
    },
    fulfillment_operation: {
        workItemTypeLabel: "履约处理",
        family: "fulfillment",
        destinationWorkspaceId: "W01",
        baseHref: "/workspace",
    },
    customer_acceptance_registration: {
        workItemTypeLabel: "客户验收登记",
        family: "fulfillment",
        destinationWorkspaceId: "W06",
        baseHref: "/sales/orders",
    },
    procurement_order_creation: {
        workItemTypeLabel: "待安排采购",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/procurement/orders",
    },
    purchase_payment_arrangement: {
        workItemTypeLabel: "采购付款待安排",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/procurement/orders",
    },
    purchase_source_update: {
        workItemTypeLabel: "处理销售变更影响",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/procurement/orders",
    },
    purchase_direct_return: {
        workItemTypeLabel: "客户直退确认",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/workspace",
    },
    purchase_return_arrange: {
        workItemTypeLabel: "采购退货安排",
        family: "procurement",
        destinationWorkspaceId: "W08",
        baseHref: "/workspace",
    },
    sales_return_warehouse_inspection: {
        workItemTypeLabel: "退货入仓验收",
        family: "fulfillment",
        destinationWorkspaceId: "W01",
        baseHref: "/workspace",
    },
    sales_return_reship_execution: {
        workItemTypeLabel: "履约异常补发",
        family: "fulfillment",
        destinationWorkspaceId: "W01",
        baseHref: "/workspace",
    },
    sales_return_customer_refund: {
        workItemTypeLabel: "销售退货退款",
        family: "finance",
        destinationWorkspaceId: "W11",
        baseHref: "/workspace",
    },
    sales_return_red_invoice: {
        workItemTypeLabel: "销售退货红票",
        family: "finance",
        destinationWorkspaceId: "W11",
        baseHref: "/workspace",
    },
    purchase_return_outbound: {
        workItemTypeLabel: "采购退货出库",
        family: "fulfillment",
        destinationWorkspaceId: "W08",
        baseHref: "/workspace",
    },
    purchase_return_refund: {
        workItemTypeLabel: "退货款处理",
        family: "finance",
        destinationWorkspaceId: "W12",
        baseHref: "/workspace",
    },
    purchase_return_invoice: {
        workItemTypeLabel: "退货进项红票",
        family: "finance",
        destinationWorkspaceId: "W12",
        baseHref: "/workspace",
    },
    supplier_payment_execution: {
        workItemTypeLabel: "待执行采购付款",
        family: "finance",
        destinationWorkspaceId: "W12",
        baseHref: "/procurement/payment-requests",
    },
    sales_invoice_execution: {
        workItemTypeLabel: "销项开票处理",
        family: "finance",
        destinationWorkspaceId: "W11",
        baseHref: "/finance/customer-accounts",
    },
    supplier_settlement: {
        workItemTypeLabel: "供应商结算复核",
        family: "finance",
        destinationWorkspaceId: "W27",
        baseHref: "/supplier-api/settlements",
    },
    import_business_confirmation: {
        workItemTypeLabel: "导入业务确认",
        family: "exception",
        destinationWorkspaceId: "W18",
        baseHref: "/governance/imports",
    },
    supplier_fulfillment_investigation: {
        workItemTypeLabel: "供应商履约异常调查",
        family: "exception",
        destinationWorkspaceId: "W26",
        baseHref: "/supplier-api/orders",
    },
    supplier_supply_exception: {
        workItemTypeLabel: "供应商供给异常",
        family: "exception",
        destinationWorkspaceId: "W21",
        baseHref: "/procurement/supplier-offerings",
    },
    supplier_portal_review: {
        workItemTypeLabel: "供应商申请确认",
        family: "procurement",
        destinationWorkspaceId: "W21",
        baseHref: "/procurement/supplier-portal/applications",
    },
    integration_unknown: {
        workItemTypeLabel: "外部同步结果待确认",
        family: "exception",
        destinationWorkspaceId: "W29",
        baseHref: "/governance/integration-errors",
    },
    business_exception: {
        workItemTypeLabel: "业务异常",
        family: "exception",
        destinationWorkspaceId: "W29",
        baseHref: "/governance/integration-errors",
    },
}

/** 返回 handler 注册；未知 handler 不提供降级入口。 */
export function getHandlerRegistration(
    handlerKey: string,
): HandlerRegistration | undefined {
    return HANDLER_REGISTRY[handlerKey]
}

export type HandlerNavigationInput = Readonly<{
    handlerKey: string
    destinationWorkspaceId?: string
    businessObjectType?: string
    businessObjectId: string
    rootBusinessObjectId?: string
    workItemId: string
    approvalInstanceId?: string
    trackingOnly?: boolean
    queueContextId?: string
    routeContext?: Readonly<{
        confirmationScope?: string
        documentType?: string
    }>
}>

/**
 * 通用单据审批的打开单据地址。工作面由服务端 destination 决定，不走已废止的确认队列。
 *
 * @param item 工作台当前任务导航上下文。
 * @returns 受控单据路径；工作面未知或缺对象身份时关闭。
 */
function buildDocumentApprovalHref(
    item: HandlerNavigationInput,
): string | null {
    const businessObjectId = requiredValue(item.businessObjectId)
    const workItemId = requiredValue(item.workItemId)
    const approvalInstanceId = requiredValue(item.approvalInstanceId)
    if (
        !businessObjectId ||
        (item.trackingOnly ? !approvalInstanceId : !workItemId)
    ) {
        return null
    }

    const params = new URLSearchParams({ from: "workspace" })
    if (item.trackingOnly && approvalInstanceId) {
        params.set("approvalInstanceId", approvalInstanceId)
    } else if (workItemId) {
        params.set("workItemId", workItemId)
    }
    const queueContextId = requiredValue(item.queueContextId)
    if (!item.trackingOnly && queueContextId) {
        params.set("queueContextId", queueContextId)
    }

    switch (item.destinationWorkspaceId) {
        case "W05":
            if (item.businessObjectType === "sales_change_order") {
                const rootId = requiredValue(item.rootBusinessObjectId)
                if (!rootId || rootId === businessObjectId) return null
                params.set("section", "change-review")
                params.set("changeOrderId", businessObjectId)
                return withParams(
                    `/sales/orders/${encodeURIComponent(rootId)}`,
                    params,
                )
            }
            if (item.businessObjectType === "sales_return_case") {
                const rootId = requiredValue(item.rootBusinessObjectId)
                if (rootId && rootId !== businessObjectId) {
                    params.set("section", "returns")
                    params.set("returnCaseId", businessObjectId)
                    return withParams(
                        `/sales/orders/${encodeURIComponent(rootId)}`,
                        params,
                    )
                }
                params.set("previewId", businessObjectId)
                return withParams("/sales/returns", params)
            }
            params.set("section", "approval")
            return withParams(
                `/sales/orders/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        case "W08":
            if (item.businessObjectType === "purchase_change_order") {
                const rootId = requiredValue(item.rootBusinessObjectId)
                if (!rootId || rootId === businessObjectId) return null
                params.set("section", "changes")
                params.set("changeOrderId", businessObjectId)
                return withParams(
                    `/procurement/orders/${encodeURIComponent(rootId)}`,
                    params,
                )
            }
            if (item.businessObjectType === "purchase_return_order") {
                const rootId = requiredValue(item.rootBusinessObjectId)
                if (rootId && rootId !== businessObjectId) {
                    params.set("section", "returns")
                    params.set("returnOrderId", businessObjectId)
                    return withParams(
                        `/procurement/orders/${encodeURIComponent(rootId)}`,
                        params,
                    )
                }
                params.set("tab", "purchase")
                params.set("returnOrderId", businessObjectId)
                return withParams("/sales/returns", params)
            }
            params.set("section", "approval")
            return withParams(
                `/procurement/orders/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        case "W10":
            params.set("adjustmentId", businessObjectId)
            if (workItemId && !item.trackingOnly) {
                params.set("currentWorkItemId", workItemId)
            }
            return withParams("/inventory", params)
        case "W11":
            if (item.businessObjectType === "sales_invoice_request") {
                return withParams(
                    `/finance/customer-accounts/invoice-requests/${encodeURIComponent(businessObjectId)}`,
                    params,
                )
            }
            if (!customerApprovalPreviewKind(item.businessObjectType)) {
                return null
            }
            params.set("view", "receipt")
            params.set(
                "previewKind",
                customerApprovalPreviewKind(item.businessObjectType) ??
                    "receipt",
            )
            params.set("previewId", businessObjectId)
            if (workItemId && !item.trackingOnly) {
                params.set("currentWorkItemId", workItemId)
            }
            return withParams("/finance/customer-accounts", params)
        case "W12": {
            if (item.businessObjectType === "purchase_payment_request") {
                return withParams(
                    `/procurement/payment-requests/${encodeURIComponent(businessObjectId)}`,
                    params,
                )
            }
            const previewKind = supplierApprovalPreviewKind(
                item.businessObjectType,
            )
            if (!previewKind) return null
            params.set("view", "payable")
            params.set("previewKind", previewKind)
            params.set("detailId", businessObjectId)
            if (workItemId && !item.trackingOnly) {
                params.set("currentWorkItemId", workItemId)
            }
            return withParams("/finance/supplier-accounts", params)
        }
        default:
            return null
    }
}

/** 解析客户侧审批单据在 W11 使用的详情类型。 */
function customerApprovalPreviewKind(
    documentType?: string,
): "receipt" | "refund" | "reversal" | null {
    switch (documentType) {
        case "customer_receipt":
            return "receipt"
        case "customer_refund":
            return "refund"
        case "receipt_reversal":
            return "reversal"
        default:
            return null
    }
}

/** 解析供应商侧审批单据在 W12 使用的详情类型。 */
function supplierApprovalPreviewKind(
    documentType?: string,
): "refund" | "reversal" | null {
    switch (documentType) {
        case "supplier_refund":
            return "refund"
        case "payment_reversal":
            return "reversal"
        default:
            return null
    }
}

function requiredValue(value?: string): string | null {
    const normalized = value?.trim()
    return normalized ? normalized : null
}

function withParams(path: string, params: URLSearchParams): string {
    const [pathname, existingQuery] = path.split("?", 2)
    if (existingQuery) {
        const existing = new URLSearchParams(existingQuery)
        existing.forEach((value, key) => {
            if (!params.has(key)) params.set(key, value)
        })
    }
    return `${pathname}?${params.toString()}`
}

/**
 * 为工作台当前任务构造受控「打开单据」链接。
 *
 * 链接只携带稳定业务对象、任务和队列上下文；任务版本与允许动作必须由
 * 目标工作面重新查询。任一必需上下文缺失或 handler/工作面不匹配时失败关闭。
 */
export function buildHandlerHref(item: HandlerNavigationInput): string | null {
    if (item.handlerKey === "approval_rework") {
        const type = item.routeContext?.documentType ?? item.businessObjectType
        const destination = REWORK_WORKSPACES[type ?? ""]
        if (!destination) return null
        const href = buildDocumentApprovalHref({
            ...item,
            businessObjectType: type,
            destinationWorkspaceId: destination,
        })
        if (!href) return null
        const [path, query] = href.split("?", 2)
        const params = new URLSearchParams(query)
        params.delete("workItemId")
        params.delete("currentWorkItemId")
        params.delete("queueContextId")
        params.set(
            "returnTo",
            buildWorkspaceDetailHref("tasks", item.workItemId),
        )
        if (
            type === "sales_order" ||
            type === "voucher_sales_order" ||
            type === "purchase_order"
        )
            params.set("section", "overview")
        if (type === "purchase_order") params.set("mode", "edit")
        if (type === "sales_change_order")
            params.set("editChange", item.businessObjectId)
        if (type === "purchase_change_order") params.set("editChange", "1")
        return withParams(path, params)
    }
    if (item.handlerKey === "document_approval") {
        return buildDocumentApprovalHref(item)
    }

    const registration = getHandlerRegistration(item.handlerKey)
    if (
        !registration ||
        registration.destinationWorkspaceId !== item.destinationWorkspaceId
    ) {
        return null
    }

    const businessObjectId = requiredValue(item.businessObjectId)
    const workItemId = requiredValue(item.workItemId)
    if (!businessObjectId || !workItemId) return null

    if (item.handlerKey === "procurement_order_creation") {
        return withParams(
            registration.baseHref,
            new URLSearchParams({
                action: "create",
                salesOrderId: businessObjectId,
                workItemId,
            }),
        )
    }

    if (item.handlerKey === "sales_inquiry_processing") {
        if (item.businessObjectType !== "sales_inquiry") return null
        return withParams(
            `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
            new URLSearchParams({ from: "workspace", workItemId }),
        )
    }

    if (
        item.handlerKey === "purchase_source_update" ||
        item.handlerKey === "purchase_payment_arrangement"
    ) {
        return withParams(
            `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
            new URLSearchParams({ from: "workspace", workItemId }),
        )
    }

    if (item.handlerKey === "fulfillment_operation") {
        return buildWorkspaceDetailHref("tasks", workItemId)
    }

    if (item.handlerKey === "customer_acceptance_registration") {
        const params = new URLSearchParams({
            section: "acceptance",
            mode: "register",
            from: "W01",
            workItemId,
            returnTo: buildWorkspaceDetailHref("tasks", workItemId),
        })
        const queueContextId = requiredValue(item.queueContextId)
        if (queueContextId) params.set("queueContextId", queueContextId)
        return withParams(
            `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
            params,
        )
    }

    if (
        item.handlerKey === "purchase_direct_return" ||
        item.handlerKey === "purchase_return_arrange" ||
        item.handlerKey === "purchase_return_outbound" ||
        item.handlerKey === "sales_return_warehouse_inspection" ||
        item.handlerKey === "sales_return_reship_execution" ||
        item.handlerKey === "sales_return_customer_refund" ||
        item.handlerKey === "sales_return_red_invoice" ||
        item.handlerKey === "purchase_return_refund" ||
        item.handlerKey === "purchase_return_invoice"
    )
        return buildWorkspaceDetailHref("tasks", workItemId)

    const queueContextId = requiredValue(item.queueContextId)
    if (!queueContextId) return null

    const params = new URLSearchParams({
        from: "workspace",
        workItemId,
        queueContextId,
    })

    switch (item.handlerKey) {
        case "supplier_portal_review":
            return withParams(
                `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        case "supplier_payment_execution": {
            if (item.businessObjectType !== "purchase_payment_request")
                return null
            params.set("from", "W01")
            params.set("currentWorkItemId", workItemId)
            return withParams(
                `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        }
        case "sales_invoice_execution": {
            const salesOrderId = requiredValue(item.rootBusinessObjectId)
            if (!salesOrderId || salesOrderId === businessObjectId) {
                return null
            }
            params.set("from", "W01")
            params.set("view", "sales_invoice")
            params.set("register", "invoice")
            params.set("receivableAccountId", businessObjectId)
            params.set("salesOrderId", salesOrderId)
            params.set("previewKind", "receivable")
            params.set("previewId", businessObjectId)
            params.set("currentWorkItemId", workItemId)
            return withParams(registration.baseHref, params)
        }
        case "supplier_settlement":
            params.set("section", "review")
            return withParams(
                `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        case "supplier_fulfillment_investigation":
            return withParams(
                `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        case "supplier_supply_exception":
            return withParams(registration.baseHref, params)
        case "integration_unknown":
        case "business_exception":
            params.set("resolveWorkItemId", workItemId)
            return withParams(registration.baseHref, params)
        case "import_business_confirmation": {
            const confirmationScope = requiredValue(
                item.routeContext?.confirmationScope,
            )
            if (!confirmationScope) return null
            params.set("section", "confirm")
            params.set("confirmationScope", confirmationScope)
            return withParams(
                `${registration.baseHref}/${encodeURIComponent(businessObjectId)}`,
                params,
            )
        }
        default:
            params.set("currentWorkItemId", workItemId)
            return withParams(registration.baseHref, params)
    }
}

const REWORK_WORKSPACES: Readonly<Record<string, HandlerWorkspaceId>> = {
    sales_order: "W05",
    voucher_sales_order: "W05",
    sales_change_order: "W05",
    sales_return_case: "W05",
    purchase_order: "W08",
    purchase_change_order: "W08",
    purchase_return_order: "W08",
    stock_adjustment: "W10",
    sales_invoice_request: "W11",
    customer_receipt: "W11",
    customer_refund: "W11",
    receipt_reversal: "W11",
    purchase_payment_request: "W12",
    supplier_refund: "W12",
    payment_reversal: "W12",
}

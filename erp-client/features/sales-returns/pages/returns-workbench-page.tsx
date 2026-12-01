"use client"

import { useCallback, useMemo, useRef, useState } from "react"
import type { PaginationState } from "@tanstack/react-table"
import { PlusIcon } from "lucide-react"

import {
    BusinessEmptyState,
    ListDataTable,
    ListFilterSection,
    ListFilterSections,
    ListSearchField,
    ListWorkspaceFilterBar,
    ListWorkspaceFilterField,
    ListWorkspacePage,
    OptionCombobox,
    type ListWorkspaceFilterChip,
    type ListWorkspaceViewItem,
} from "@/components/business"
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import {
    CompletePurchaseReturnOrderDialog,
    OutboundPurchaseReturnOrderDialog,
    PurchaseReturnCancelApprovalDialog,
    PurchaseReturnDraftEditDialog,
    PurchaseReturnOrderPreviewSheet,
    PurchaseReturnSubmitDialog,
    VoidPurchaseReturnOrderDialog,
} from "@/features/purchase-orders/components/purchase-return-order-section"
import { usePurchaseReturnOrdersQueueQuery } from "@/features/purchase-orders/hooks/use-purchase-return-orders-query"
import type { PurchaseReturnOrderRow } from "@/features/purchase-orders/types"
import {
    SALES_RETURN_CASE_TYPE_LABEL,
    SALES_RETURN_RESOLUTION_MODE_LABEL,
    SALES_RETURN_ROUTE_LABEL,
    SALES_RETURN_STATUS_LABEL,
    type SalesReturnCaseRow,
    type SalesReturnCaseStatus,
    type SalesReturnCaseType,
    type SalesReturnResolutionMode,
    type SalesReturnRoute,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnCancelApprovalDialog,
    SalesReturnCompleteDialog,
    SalesReturnDraftEditDialog,
    SalesReturnReshipDialog,
    SalesReturnSubmitDialog,
    SalesReturnVoidDialog,
    SalesReturnWarehouseInspectDialog,
} from "@/features/sales-orders/components/sales-return-case-action-dialogs"
import {
    SalesReturnConfirmCreditDialog,
    SalesReturnKeepInWarehouseDialog,
    SalesReturnWaiveSupplierRecoveryDialog,
} from "@/features/sales-orders/components/sales-return-case-disposition-dialogs"
import { useRouter, useSearchParams } from "@/lib/navigation"
import { hasPermission } from "@/lib/permissions"
import { useSearchHotkey } from "@/lib/use-search-hotkey"
import {
    useSalesReturnsWorkbenchQuery,
    type SalesReturnWorkbenchRow,
} from "../api/sales-returns-workbench"
import {
    buildPurchaseReturnColumns,
    buildSalesReturnColumns,
} from "../components/returns-workbench-tables"
import { SalesReturnCasePreviewSheet } from "../components/sales-return-case-preview-sheet"
import { SalesReturnStartDialog } from "../components/sales-return-start-dialog"

export type ReturnsWorkbenchTab = "sales" | "purchase"

const START_SALES_RETURN_ID = "returns-workbench-create-sales-return"
const DEFAULT_PAGE_SIZE = 50
const ALLOWED_PAGE_SIZES = new Set([20, 50, 100])
const SALES_MORE_CHIP_KEYS = [
    "caseType",
    "resolutionMode",
    "returnRoute",
] as const

const SALES_STATUS_ORDER: readonly SalesReturnCaseStatus[] = [
    "draft",
    "in_approval",
    "rejected",
    "pending_warehouse_acceptance",
    "processing",
    "pending_procurement",
    "pending_finance",
    "completed",
    "voided",
]

const SALES_STATUS_OPTIONS = SALES_STATUS_ORDER.map((status) => ({
    value: status,
    label: SALES_RETURN_STATUS_LABEL[status],
}))

const SALES_CASE_TYPE_OPTIONS: ReadonlyArray<{
    value: SalesReturnCaseType
    label: string
}> = (["reject", "shortage", "return", "service_failed"] as const).map(
    (value) => ({
        value,
        label: SALES_RETURN_CASE_TYPE_LABEL[value],
    }),
)

const SALES_RESOLUTION_OPTIONS: ReadonlyArray<{
    value: SalesReturnResolutionMode
    label: string
}> = (["reship", "return_refund"] as const).map((value) => ({
    value,
    label: SALES_RETURN_RESOLUTION_MODE_LABEL[value],
}))

const SALES_ROUTE_OPTIONS: ReadonlyArray<{
    value: SalesReturnRoute
    label: string
}> = (
    ["company_warehouse", "direct_to_supplier", "no_physical_return"] as const
).map((value) => ({
    value,
    label: SALES_RETURN_ROUTE_LABEL[value],
}))

const PURCHASE_STATUS_OPTIONS: ReadonlyArray<{
    value: string
    label: string
}> = [
    { value: "draft", label: "草稿" },
    { value: "in_approval", label: "审批中" },
    { value: "rejected", label: "已驳回" },
    { value: "pending_execution", label: "待执行出库" },
    { value: "returned", label: "已退货" },
    { value: "completed", label: "已完成" },
    { value: "voided", label: "已作废" },
]

function parsePositiveInt(raw: string | null, fallback: number): number {
    if (!raw) return fallback
    const parsed = Number.parseInt(raw, 10)
    return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback
}

function parsePageSize(raw: string | null): number {
    const parsed = parsePositiveInt(raw, DEFAULT_PAGE_SIZE)
    return ALLOWED_PAGE_SIZES.has(parsed) ? parsed : DEFAULT_PAGE_SIZE
}

function parseSalesStatus(raw: string | null): SalesReturnCaseStatus | "" {
    if (!raw) return ""
    return SALES_STATUS_ORDER.includes(raw as SalesReturnCaseStatus)
        ? (raw as SalesReturnCaseStatus)
        : ""
}

function parseCaseType(raw: string | null): SalesReturnCaseType | "" {
    if (!raw) return ""
    return raw in SALES_RETURN_CASE_TYPE_LABEL
        ? (raw as SalesReturnCaseType)
        : ""
}

function parseResolutionMode(
    raw: string | null,
): SalesReturnResolutionMode | "" {
    if (!raw) return ""
    return raw in SALES_RETURN_RESOLUTION_MODE_LABEL
        ? (raw as SalesReturnResolutionMode)
        : ""
}

function parseReturnRoute(raw: string | null): SalesReturnRoute | "" {
    if (!raw) return ""
    return raw in SALES_RETURN_ROUTE_LABEL ? (raw as SalesReturnRoute) : ""
}

function parsePurchaseStatus(raw: string | null): string {
    if (!raw) return ""
    return PURCHASE_STATUS_OPTIONS.some((item) => item.value === raw) ? raw : ""
}

export function ReturnsWorkbenchPage({
    initialTab,
    initialQuery,
}: {
    initialTab?: ReturnsWorkbenchTab
    initialQuery?: string
}) {
    const router = useRouter()
    const searchParams = useSearchParams()
    const searchInputRef = useRef<HTMLInputElement>(null)
    useSearchHotkey(searchInputRef)

    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canSalesReturns = hasPermission(permissions, "sales_return_case:list")
    const canSalesInspect = hasPermission(
        permissions,
        "sales_return_case:inspect",
    )
    const canSalesReship = hasPermission(
        permissions,
        "sales_return_case:reship",
    )
    const canSalesComplete = hasPermission(
        permissions,
        "sales_return_case:complete",
    )
    const canKeepInWarehouse = hasPermission(
        permissions,
        "sales_return_case:keep_in_warehouse",
    )
    const canWaiveSupplierRecovery = hasPermission(
        permissions,
        "sales_return_case:waive_supplier_recovery",
    )
    const canViewReceivable = hasPermission(
        permissions,
        "receivable_account:list",
    )
    const canSalesVoid = hasPermission(permissions, "sales_return_case:void")
    const canSalesSubmit = hasPermission(
        permissions,
        "sales_return_case:submit",
    )
    const canSalesCancelApproval = hasPermission(
        permissions,
        "sales_return_case:cancel_approval",
    )
    const canPurchaseReturns = hasPermission(
        permissions,
        "purchase_return_order:list",
    )
    const canPurchaseDetail = hasPermission(
        permissions,
        "purchase_order:detail",
    )
    const canPurchaseSubmit = hasPermission(
        permissions,
        "purchase_return_order:submit",
    )
    const canPurchaseCancelApproval = hasPermission(
        permissions,
        "purchase_return_order:cancel_approval",
    )
    const canPurchaseOutbound = hasPermission(
        permissions,
        "purchase_return_order:outbound",
    )
    const canPurchaseComplete = hasPermission(
        permissions,
        "purchase_return_order:complete",
    )
    const canPurchaseVoid = hasPermission(
        permissions,
        "purchase_return_order:void",
    )

    const urlTabRaw = searchParams.get("tab")
    const requestedTab: ReturnsWorkbenchTab =
        urlTabRaw === "purchase"
            ? "purchase"
            : urlTabRaw === "sales"
              ? "sales"
              : (initialTab ?? "sales")

    const currentTab: ReturnsWorkbenchTab = useMemo(() => {
        if (requestedTab === "purchase" && canPurchaseReturns) return "purchase"
        if (requestedTab === "sales" && canSalesReturns) return "sales"
        if (canSalesReturns) return "sales"
        return "purchase"
    }, [canPurchaseReturns, canSalesReturns, requestedTab])

    const urlQuery = searchParams.get("q") ?? initialQuery ?? ""
    const urlPage = parsePositiveInt(searchParams.get("page"), 1)
    const urlPageSize = parsePageSize(searchParams.get("page_size"))

    const salesStatus =
        currentTab === "sales"
            ? parseSalesStatus(searchParams.get("status"))
            : ""
    const salesCaseType =
        currentTab === "sales"
            ? parseCaseType(searchParams.get("case_type"))
            : ""
    const salesResolution =
        currentTab === "sales"
            ? parseResolutionMode(searchParams.get("resolution_mode"))
            : ""
    const salesRoute =
        currentTab === "sales"
            ? parseReturnRoute(searchParams.get("return_route"))
            : ""
    const purchaseStatus =
        currentTab === "purchase"
            ? parsePurchaseStatus(searchParams.get("status"))
            : ""

    const searchSyncKey = `${currentTab}:${urlQuery}`
    const [searchEdit, setSearchEdit] = useState<{
        key: string
        value: string
    }>(() => ({ key: searchSyncKey, value: urlQuery }))
    const searchDraft =
        searchEdit.key === searchSyncKey ? searchEdit.value : urlQuery
    const setSearchDraft = useCallback(
        (value: string) => setSearchEdit({ key: searchSyncKey, value }),
        [searchSyncKey],
    )

    const [moreOpen, setMoreOpen] = useState(false)
    const salesFilterSyncKey = `${salesCaseType}|${salesResolution}|${salesRoute}`
    const [moreDraftEdit, setMoreDraftEdit] = useState<{
        key: string
        caseType: SalesReturnCaseType | ""
        resolutionMode: SalesReturnResolutionMode | ""
        returnRoute: SalesReturnRoute | ""
    }>(() => ({
        key: salesFilterSyncKey,
        caseType: salesCaseType,
        resolutionMode: salesResolution,
        returnRoute: salesRoute,
    }))
    const caseTypeDraft =
        moreDraftEdit.key === salesFilterSyncKey
            ? moreDraftEdit.caseType
            : salesCaseType
    const resolutionDraft =
        moreDraftEdit.key === salesFilterSyncKey
            ? moreDraftEdit.resolutionMode
            : salesResolution
    const routeDraft =
        moreDraftEdit.key === salesFilterSyncKey
            ? moreDraftEdit.returnRoute
            : salesRoute

    const updateMoreDraft = useCallback(
        (patch: {
            caseType?: SalesReturnCaseType | ""
            resolutionMode?: SalesReturnResolutionMode | ""
            returnRoute?: SalesReturnRoute | ""
        }) => {
            setMoreDraftEdit((prev) => {
                const base =
                    prev.key === salesFilterSyncKey
                        ? prev
                        : {
                              key: salesFilterSyncKey,
                              caseType: salesCaseType,
                              resolutionMode: salesResolution,
                              returnRoute: salesRoute,
                          }
                return { ...base, ...patch, key: salesFilterSyncKey }
            })
        },
        [salesCaseType, salesFilterSyncKey, salesResolution, salesRoute],
    )

    const replaceUrl = useCallback(
        (next: {
            tab?: ReturnsWorkbenchTab
            q?: string
            status?: string
            caseType?: SalesReturnCaseType | ""
            resolutionMode?: SalesReturnResolutionMode | ""
            returnRoute?: SalesReturnRoute | ""
            page?: number
            pageSize?: number
        }) => {
            const targetTab = next.tab ?? currentTab
            const switchingTab = targetTab !== currentTab
            const params = new URLSearchParams()
            params.set("tab", targetTab)

            const nextQ =
                next.q !== undefined
                    ? next.q.trim()
                    : switchingTab
                      ? ""
                      : urlQuery.trim()
            if (nextQ) params.set("q", nextQ)

            const nextStatus =
                next.status !== undefined
                    ? next.status
                    : switchingTab
                      ? ""
                      : targetTab === "sales"
                        ? salesStatus
                        : purchaseStatus
            if (nextStatus) params.set("status", nextStatus)

            if (targetTab === "sales") {
                const nextCaseType =
                    next.caseType !== undefined
                        ? next.caseType
                        : switchingTab
                          ? ""
                          : salesCaseType
                const nextResolution =
                    next.resolutionMode !== undefined
                        ? next.resolutionMode
                        : switchingTab
                          ? ""
                          : salesResolution
                const nextRoute =
                    next.returnRoute !== undefined
                        ? next.returnRoute
                        : switchingTab
                          ? ""
                          : salesRoute
                if (nextCaseType) params.set("case_type", nextCaseType)
                if (nextResolution)
                    params.set("resolution_mode", nextResolution)
                if (nextRoute) params.set("return_route", nextRoute)
            }

            const nextPage = next.page ?? (switchingTab ? 1 : urlPage)
            const nextSize = next.pageSize ?? urlPageSize
            if (nextPage > 1) params.set("page", String(nextPage))
            if (nextSize !== DEFAULT_PAGE_SIZE) {
                params.set("page_size", String(nextSize))
            }

            const qs = params.toString()
            router.replace(qs ? `/sales/returns?${qs}` : "/sales/returns", {
                scroll: false,
            })
        },
        [
            currentTab,
            purchaseStatus,
            router,
            salesCaseType,
            salesResolution,
            salesRoute,
            salesStatus,
            urlPage,
            urlPageSize,
            urlQuery,
        ],
    )

    const salesQuery = useSalesReturnsWorkbenchQuery(
        {
            status: salesStatus || undefined,
            returnNo: urlQuery.trim() || undefined,
            caseType: salesCaseType || undefined,
            resolutionMode: salesResolution || undefined,
            returnRoute: salesRoute || undefined,
            page: urlPage,
            pageSize: urlPageSize,
        },
        !profileQuery.isPending && canSalesReturns && currentTab === "sales",
    )

    const purchaseQuery = usePurchaseReturnOrdersQueueQuery(
        {
            status: purchaseStatus || undefined,
            purchaseReturnNo: urlQuery.trim() || undefined,
            page: urlPage,
            pageSize: urlPageSize,
        },
        !profileQuery.isPending &&
            canPurchaseReturns &&
            currentTab === "purchase",
    )

    const [startSalesReturnOpen, setStartSalesReturnOpen] = useState(false)
    const canStartSalesReturn =
        currentTab === "sales" &&
        !profileQuery.isError &&
        hasPermission(permissions, "sales_return_case:create") &&
        hasPermission(permissions, "sales_order:list") &&
        hasPermission(permissions, "sales_order:detail") &&
        hasPermission(permissions, "customer_acceptance:list")

    const [previewRowId, setPreviewRowId] = useState<string | null>(null)
    const [editSalesTarget, setEditSalesTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [submitSalesTarget, setSubmitSalesTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [cancelSalesTarget, setCancelSalesTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [inspectTarget, setInspectTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [reshipTarget, setReshipTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [completeSalesTarget, setCompleteSalesTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [confirmCreditTarget, setConfirmCreditTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [keepInWarehouseTarget, setKeepInWarehouseTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [waiveTarget, setWaiveTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [voidSalesTarget, setVoidSalesTarget] =
        useState<SalesReturnCaseRow | null>(null)

    const [previewPurchaseTarget, setPreviewPurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [editPurchaseTarget, setEditPurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [submitPurchaseTarget, setSubmitPurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [cancelPurchaseTarget, setCancelPurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [completePurchaseTarget, setCompletePurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [voidPurchaseTarget, setVoidPurchaseTarget] =
        useState<PurchaseReturnOrderRow | null>(null)

    const salesRows = useMemo(
        () => salesQuery.data?.rows ?? [],
        [salesQuery.data?.rows],
    )
    const salesTotal = salesQuery.data?.total ?? 0
    const purchaseRows = useMemo(
        () => purchaseQuery.data?.rows ?? [],
        [purchaseQuery.data?.rows],
    )
    const purchaseTotal = purchaseQuery.data?.total ?? 0

    const previewRow = useMemo<SalesReturnWorkbenchRow | null>(
        () =>
            previewRowId
                ? (salesRows.find((entry) => entry.id === previewRowId) ?? null)
                : null,
        [previewRowId, salesRows],
    )

    const viewItems = useMemo<ListWorkspaceViewItem[]>(() => {
        const list: ListWorkspaceViewItem[] = []
        if (canSalesReturns) {
            list.push({
                id: "returns-workbench-tab-sales",
                label: "销售售后",
                active: currentTab === "sales",
                onClick: () => {
                    setMoreOpen(false)
                    replaceUrl({ tab: "sales", page: 1 })
                },
            })
        }
        if (canPurchaseReturns) {
            list.push({
                id: "returns-workbench-tab-purchase",
                label: "采购退货",
                active: currentTab === "purchase",
                onClick: () => {
                    setMoreOpen(false)
                    replaceUrl({ tab: "purchase", page: 1 })
                },
            })
        }
        return list
    }, [canPurchaseReturns, canSalesReturns, currentTab, replaceUrl])

    // 仅将折叠在「更多筛选」里的条件计入已选 Chip（list-table-design-system §4.2.3 防重复计数）。
    const salesFoldedChips = useMemo<ListWorkspaceFilterChip[]>(() => {
        const chips: ListWorkspaceFilterChip[] = []
        if (salesCaseType) {
            chips.push({
                key: "caseType",
                label: `异常类型：${SALES_RETURN_CASE_TYPE_LABEL[salesCaseType]}`,
                onClear: () => replaceUrl({ caseType: "", page: 1 }),
            })
        }
        if (salesResolution) {
            chips.push({
                key: "resolutionMode",
                label: `处置方式：${SALES_RETURN_RESOLUTION_MODE_LABEL[salesResolution]}`,
                onClear: () => replaceUrl({ resolutionMode: "", page: 1 }),
            })
        }
        if (salesRoute) {
            chips.push({
                key: "returnRoute",
                label: `退货路径：${SALES_RETURN_ROUTE_LABEL[salesRoute]}`,
                onClear: () => replaceUrl({ returnRoute: "", page: 1 }),
            })
        }
        return chips
    }, [replaceUrl, salesCaseType, salesResolution, salesRoute])

    const salesColumns = useMemo(
        () =>
            buildSalesReturnColumns({
                canInspect: canSalesInspect,
                canReship: canSalesReship,
                canComplete: canSalesComplete,
                canVoid: canSalesVoid,
                canSubmit: canSalesSubmit,
                canCancelApproval: canSalesCancelApproval,
                canViewPurchaseOrder: canPurchaseDetail,
                onPreview: (row) => setPreviewRowId(row.id),
                onEditDraft: setEditSalesTarget,
                onSubmitApproval: setSubmitSalesTarget,
                onCancelApproval: setCancelSalesTarget,
                onInspect: setInspectTarget,
                onReship: setReshipTarget,
                onComplete: setCompleteSalesTarget,
                onVoid: setVoidSalesTarget,
            }),
        [
            canPurchaseDetail,
            canSalesCancelApproval,
            canSalesComplete,
            canSalesInspect,
            canSalesReship,
            canSalesSubmit,
            canSalesVoid,
        ],
    )

    const purchaseColumns = useMemo(
        () =>
            buildPurchaseReturnColumns({
                canViewPurchaseOrder: canPurchaseDetail,
                canSalesReturns,
                canOutbound: canPurchaseOutbound,
                canComplete: canPurchaseComplete,
                canVoid: canPurchaseVoid,
                canSubmit: canPurchaseSubmit,
                canCancelApproval: canPurchaseCancelApproval,
                onPreview: setPreviewPurchaseTarget,
                onEditDraft: setEditPurchaseTarget,
                onSubmitApproval: setSubmitPurchaseTarget,
                onCancelApproval: setCancelPurchaseTarget,
                onOutbound: setOutboundTarget,
                onComplete: setCompletePurchaseTarget,
                onVoid: setVoidPurchaseTarget,
            }),
        [
            canPurchaseCancelApproval,
            canPurchaseComplete,
            canPurchaseDetail,
            canPurchaseOutbound,
            canPurchaseSubmit,
            canPurchaseVoid,
            canSalesReturns,
        ],
    )

    const pagination = useMemo<PaginationState>(
        () => ({
            pageIndex: Math.max(0, urlPage - 1),
            pageSize: urlPageSize,
        }),
        [urlPage, urlPageSize],
    )

    const handlePaginationChange = useCallback(
        (
            updater:
                | PaginationState
                | ((prev: PaginationState) => PaginationState),
        ) => {
            const next =
                typeof updater === "function" ? updater(pagination) : updater
            replaceUrl({
                page: next.pageIndex + 1,
                pageSize: next.pageSize,
            })
        },
        [pagination, replaceUrl],
    )

    const hasSalesPendingChanges =
        searchDraft.trim() !== urlQuery.trim() ||
        caseTypeDraft !== salesCaseType ||
        resolutionDraft !== salesResolution ||
        routeDraft !== salesRoute

    const hasPurchasePendingChanges = searchDraft.trim() !== urlQuery.trim()

    const applySalesFilters = useCallback(() => {
        setMoreOpen(false)
        replaceUrl({
            q: searchDraft,
            caseType: caseTypeDraft,
            resolutionMode: resolutionDraft,
            returnRoute: routeDraft,
            page: 1,
        })
    }, [caseTypeDraft, replaceUrl, resolutionDraft, routeDraft, searchDraft])

    const applyPurchaseFilters = useCallback(() => {
        replaceUrl({ q: searchDraft, page: 1 })
    }, [replaceUrl, searchDraft])

    const clearAllSalesFilters = useCallback(() => {
        setMoreOpen(false)
        setSearchDraft("")
        updateMoreDraft({
            caseType: "",
            resolutionMode: "",
            returnRoute: "",
        })
        replaceUrl({
            q: "",
            status: "",
            caseType: "",
            resolutionMode: "",
            returnRoute: "",
            page: 1,
        })
    }, [replaceUrl, setSearchDraft, updateMoreDraft])

    const clearAllPurchaseFilters = useCallback(() => {
        setSearchDraft("")
        replaceUrl({ q: "", status: "", page: 1 })
    }, [replaceUrl, setSearchDraft])

    if (profileQuery.isPending) {
        return <ListWorkspacePage eyebrow="" title="售后与异常" loading />
    }

    if (!canSalesReturns && !canPurchaseReturns) {
        return (
            <ListWorkspacePage eyebrow="" title="售后与异常">
                <div className="px-(--scaffold-px) py-10">
                    <BusinessEmptyState
                        kind="no-data"
                        title="无权访问售后与退货队列"
                        description="当前账号没有查看销售售后处理单或采购退货单的权限。"
                    />
                </div>
            </ListWorkspacePage>
        )
    }

    const salesHasActiveFilters = Boolean(
        urlQuery.trim() ||
        salesStatus ||
        salesCaseType ||
        salesResolution ||
        salesRoute,
    )
    const purchaseHasActiveFilters = Boolean(urlQuery.trim() || purchaseStatus)

    return (
        <ListWorkspacePage
            eyebrow=""
            title="售后与异常"
            views={
                viewItems.length >= 2
                    ? {
                          ariaLabel: "售后与退货视图",
                          items: viewItems,
                      }
                    : undefined
            }
            viewsPlacement="inline"
            actions={
                canStartSalesReturn
                    ? [
                          {
                              actionKey: "create-sales-return",
                              id: START_SALES_RETURN_ID,
                              label: "发起售后",
                              icon: PlusIcon,
                              tier: "primary",
                              onClick: () => setStartSalesReturnOpen(true),
                          },
                      ]
                    : undefined
            }
            resultsLabel={
                currentTab === "sales"
                    ? `销售售后处理单 · ${salesTotal} 条结果`
                    : `采购退货单 · ${purchaseTotal} 条结果`
            }
            surface={
                currentTab === "sales"
                    ? {
                          ariaLabel: "销售售后处理单列表",
                          toolbar: (
                              <ListWorkspaceFilterBar
                                  idPrefix="returns-workbench-sales"
                                  idConvention="standard"
                                  formAriaLabel="筛选销售售后处理单"
                                  onSubmit={applySalesFilters}
                                  search={
                                      <ListSearchField
                                          id="returns-workbench-sales-search"
                                          searchInputRef={searchInputRef}
                                          aria-label="按售后处理单号筛选"
                                          value={searchDraft}
                                          placeholder="搜索售后处理单号…"
                                          onChange={(next) => {
                                              setSearchDraft(next)
                                              if (next === "" && urlQuery) {
                                                  replaceUrl({
                                                      q: "",
                                                      page: 1,
                                                  })
                                              }
                                          }}
                                      />
                                  }
                                  primaryFilters={
                                      <OptionCombobox
                                          id="returns-workbench-sales-status"
                                          aria-label="按售后单状态筛选"
                                          filterLabel="状态"
                                          placeholder="全部"
                                          allowClear
                                          className="w-40 max-w-full min-w-0"
                                          value={salesStatus || null}
                                          options={SALES_STATUS_OPTIONS}
                                          onValueChange={(next) =>
                                              replaceUrl({
                                                  status: next ?? "",
                                                  page: 1,
                                              })
                                          }
                                      />
                                  }
                                  moreOpen={moreOpen}
                                  onToggleMore={() => {
                                      setMoreOpen((open) => {
                                          if (open) {
                                              updateMoreDraft({
                                                  caseType: salesCaseType,
                                                  resolutionMode:
                                                      salesResolution,
                                                  returnRoute: salesRoute,
                                              })
                                          }
                                          return !open
                                      })
                                  }}
                                  onResetMore={() => {
                                      updateMoreDraft({
                                          caseType: "",
                                          resolutionMode: "",
                                          returnRoute: "",
                                      })
                                  }}
                                  morePanel={
                                      <ListFilterSections>
                                          <ListFilterSection legend="业务属性">
                                              <ListWorkspaceFilterField
                                                  htmlFor="returns-workbench-sales-case-type"
                                                  label="异常类型"
                                              >
                                                  <OptionCombobox
                                                      id="returns-workbench-sales-case-type"
                                                      className="w-full min-w-0"
                                                      value={
                                                          caseTypeDraft || null
                                                      }
                                                      options={
                                                          SALES_CASE_TYPE_OPTIONS
                                                      }
                                                      placeholder="全部类型"
                                                      allowClear
                                                      onValueChange={(next) =>
                                                          updateMoreDraft({
                                                              caseType: (next ??
                                                                  "") as
                                                                  | SalesReturnCaseType
                                                                  | "",
                                                          })
                                                      }
                                                  />
                                              </ListWorkspaceFilterField>
                                              <ListWorkspaceFilterField
                                                  htmlFor="returns-workbench-sales-resolution"
                                                  label="处置方式"
                                              >
                                                  <OptionCombobox
                                                      id="returns-workbench-sales-resolution"
                                                      className="w-full min-w-0"
                                                      value={
                                                          resolutionDraft ||
                                                          null
                                                      }
                                                      options={
                                                          SALES_RESOLUTION_OPTIONS
                                                      }
                                                      placeholder="全部方式"
                                                      allowClear
                                                      onValueChange={(next) =>
                                                          updateMoreDraft({
                                                              resolutionMode:
                                                                  (next ??
                                                                      "") as
                                                                      | SalesReturnResolutionMode
                                                                      | "",
                                                          })
                                                      }
                                                  />
                                              </ListWorkspaceFilterField>
                                              <ListWorkspaceFilterField
                                                  htmlFor="returns-workbench-sales-route"
                                                  label="退货路径"
                                              >
                                                  <OptionCombobox
                                                      id="returns-workbench-sales-route"
                                                      className="w-full min-w-0"
                                                      value={routeDraft || null}
                                                      options={
                                                          SALES_ROUTE_OPTIONS
                                                      }
                                                      placeholder="全部路径"
                                                      allowClear
                                                      onValueChange={(next) =>
                                                          updateMoreDraft({
                                                              returnRoute:
                                                                  (next ??
                                                                      "") as
                                                                      | SalesReturnRoute
                                                                      | "",
                                                          })
                                                      }
                                                  />
                                              </ListWorkspaceFilterField>
                                          </ListFilterSection>
                                      </ListFilterSections>
                                  }
                                  chips={salesFoldedChips}
                                  foldedChipKeys={SALES_MORE_CHIP_KEYS}
                                  onClearAll={clearAllSalesFilters}
                                  hasPendingChanges={hasSalesPendingChanges}
                                  resultStatus={
                                      salesQuery.isFetching
                                          ? "查询中…"
                                          : salesQuery.isError
                                            ? "查询未完成"
                                            : null
                                  }
                              />
                          ),
                          table: (
                              <ListDataTable
                                  id="returns-workbench-sales-table"
                                  actionIdPrefix="returns-workbench-sales"
                                  entityName="销售售后处理单"
                                  data={salesRows}
                                  columns={salesColumns}
                                  defaultColumnPinning={{
                                      left: ["returnNo"],
                                      right: ["actions"],
                                  }}
                                  getRowId={(row) => row.id}
                                  rowLabel={(row) =>
                                      `${row.returnNo}（${row.caseTypeLabel} · ${row.statusLabel}）`
                                  }
                                  rowCount={salesTotal}
                                  pagination={pagination}
                                  onPaginationChange={handlePaginationChange}
                                  pageSizeOptions={[20, 50, 100]}
                                  loading={salesQuery.isFetching}
                                  isError={salesQuery.isError}
                                  error={salesQuery.error}
                                  onRetry={() => void salesQuery.refetch()}
                                  hasActiveFilters={salesHasActiveFilters}
                                  onClearFilters={clearAllSalesFilters}
                                  onRowPreview={(row) =>
                                      setPreviewRowId(row.id)
                                  }
                                  emptyCopy={{
                                      emptyTitle: "暂无销售售后处理单",
                                      emptyDescription:
                                          "登记拒收、短少、退货或服务不通过处理单后会汇总在此。",
                                  }}
                              />
                          ),
                      }
                    : {
                          ariaLabel: "采购退货单列表",
                          toolbar: (
                              <ListWorkspaceFilterBar
                                  idPrefix="returns-workbench-purchase"
                                  idConvention="standard"
                                  formAriaLabel="筛选采购退货单"
                                  onSubmit={applyPurchaseFilters}
                                  search={
                                      <ListSearchField
                                          id="returns-workbench-purchase-search"
                                          searchInputRef={searchInputRef}
                                          aria-label="按采购退货单号筛选"
                                          value={searchDraft}
                                          placeholder="搜索采购退货单号…"
                                          onChange={(next) => {
                                              setSearchDraft(next)
                                              if (next === "" && urlQuery) {
                                                  replaceUrl({
                                                      q: "",
                                                      page: 1,
                                                  })
                                              }
                                          }}
                                      />
                                  }
                                  primaryFilters={
                                      <OptionCombobox
                                          id="returns-workbench-purchase-status"
                                          aria-label="按采购退货状态筛选"
                                          filterLabel="状态"
                                          placeholder="全部"
                                          allowClear
                                          className="w-40 max-w-full min-w-0"
                                          value={purchaseStatus || null}
                                          options={PURCHASE_STATUS_OPTIONS}
                                          onValueChange={(next) =>
                                              replaceUrl({
                                                  status: next ?? "",
                                                  page: 1,
                                              })
                                          }
                                      />
                                  }
                                  chips={[]}
                                  onClearAll={clearAllPurchaseFilters}
                                  hasPendingChanges={hasPurchasePendingChanges}
                                  resultStatus={
                                      purchaseQuery.isFetching
                                          ? "查询中…"
                                          : purchaseQuery.isError
                                            ? "查询未完成"
                                            : null
                                  }
                              />
                          ),
                          table: (
                              <ListDataTable
                                  id="returns-workbench-purchase-table"
                                  actionIdPrefix="returns-workbench-purchase"
                                  entityName="采购退货单"
                                  data={purchaseRows}
                                  columns={purchaseColumns}
                                  defaultColumnPinning={{
                                      left: ["purchaseReturnNo"],
                                      right: ["actions"],
                                  }}
                                  getRowId={(row) => row.purchaseReturnOrderId}
                                  rowLabel={(row) =>
                                      `${row.purchaseReturnNo}（${row.statusLabel}）`
                                  }
                                  rowCount={purchaseTotal}
                                  pagination={pagination}
                                  onPaginationChange={handlePaginationChange}
                                  pageSizeOptions={[20, 50, 100]}
                                  loading={purchaseQuery.isFetching}
                                  isError={purchaseQuery.isError}
                                  error={purchaseQuery.error}
                                  onRetry={() => void purchaseQuery.refetch()}
                                  hasActiveFilters={purchaseHasActiveFilters}
                                  onClearFilters={clearAllPurchaseFilters}
                                  emptyCopy={{
                                      emptyTitle: "暂无采购退货单",
                                      emptyDescription:
                                          "公司仓退供应商或客户直退供应商记录会汇总在此。",
                                  }}
                              />
                          ),
                      }
            }
        >
            <SalesReturnCasePreviewSheet
                row={previewRow}
                rowId={previewRowId}
                open={previewRowId !== null}
                onOpenChange={(nextOpen) => {
                    if (!nextOpen) setPreviewRowId(null)
                }}
                canInspect={canSalesInspect}
                canReship={canSalesReship}
                canComplete={canSalesComplete}
                canKeepInWarehouse={canKeepInWarehouse}
                canViewReceivable={canViewReceivable}
                canVoid={canSalesVoid}
                canSubmit={canSalesSubmit}
                canCancelApproval={canSalesCancelApproval}
                canViewPurchaseOrder={canPurchaseDetail}
                canWaiveSupplierRecovery={canWaiveSupplierRecovery}
                onEditDraft={(target) => {
                    setPreviewRowId(null)
                    setEditSalesTarget(target)
                }}
                onSubmitApproval={(target) => {
                    setPreviewRowId(null)
                    setSubmitSalesTarget(target)
                }}
                onCancelApproval={(target) => {
                    setPreviewRowId(null)
                    setCancelSalesTarget(target)
                }}
                onInspect={(target) => {
                    setPreviewRowId(null)
                    setInspectTarget(target)
                }}
                onReship={(target) => {
                    setPreviewRowId(null)
                    setReshipTarget(target)
                }}
                onComplete={(target) => {
                    setPreviewRowId(null)
                    setCompleteSalesTarget(target)
                }}
                onConfirmCredit={(target) => {
                    setPreviewRowId(null)
                    setConfirmCreditTarget(target)
                }}
                onKeepInWarehouse={(target) => {
                    setPreviewRowId(null)
                    setKeepInWarehouseTarget(target)
                }}
                onWaiveSupplierRecovery={(target) => {
                    setPreviewRowId(null)
                    setWaiveTarget(target)
                }}
                onSelectSiblingCase={(siblingId) => {
                    setPreviewRowId(siblingId)
                }}
                onVoid={(target) => {
                    setPreviewRowId(null)
                    setVoidSalesTarget(target)
                }}
            />

            {canStartSalesReturn ? (
                <SalesReturnStartDialog
                    open={startSalesReturnOpen}
                    onOpenChange={setStartSalesReturnOpen}
                    triggerId={START_SALES_RETURN_ID}
                    canSubmit={canSalesSubmit}
                />
            ) : null}

            <SalesReturnDraftEditDialog
                target={editSalesTarget}
                onClose={() => setEditSalesTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "售后草稿已更新",
                        description: `${row.returnNo} 草稿修改已保存。`,
                    })
                }
            />

            <SalesReturnSubmitDialog
                target={submitSalesTarget}
                onClose={() => setSubmitSalesTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已提交审批",
                        description: `${row.returnNo} 已进入审批流程。`,
                    })
                }
            />

            <SalesReturnCancelApprovalDialog
                target={cancelSalesTarget}
                onClose={() => setCancelSalesTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "售后审批已撤回",
                        description: `${row.returnNo} 已退回草稿状态。`,
                    })
                }
            />

            <PurchaseReturnOrderPreviewSheet
                row={previewPurchaseTarget}
                open={previewPurchaseTarget !== null}
                onOpenChange={(nextOpen) => {
                    if (!nextOpen) setPreviewPurchaseTarget(null)
                }}
                canSubmit={canPurchaseSubmit}
                canCancelApproval={canPurchaseCancelApproval}
                canOutbound={canPurchaseOutbound}
                canComplete={canPurchaseComplete}
                canVoid={canPurchaseVoid}
                onEditDraft={(target) => {
                    setPreviewPurchaseTarget(null)
                    setEditPurchaseTarget(target)
                }}
                onSubmitApproval={(target) => {
                    setPreviewPurchaseTarget(null)
                    setSubmitPurchaseTarget(target)
                }}
                onCancelApproval={(target) => {
                    setPreviewPurchaseTarget(null)
                    setCancelPurchaseTarget(target)
                }}
                onOutbound={(target) => {
                    setPreviewPurchaseTarget(null)
                    setOutboundTarget(target)
                }}
                onComplete={(target) => {
                    setPreviewPurchaseTarget(null)
                    setCompletePurchaseTarget(target)
                }}
                onVoid={(target) => {
                    setPreviewPurchaseTarget(null)
                    setVoidPurchaseTarget(target)
                }}
            />

            <PurchaseReturnDraftEditDialog
                target={editPurchaseTarget}
                onClose={() => setEditPurchaseTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货草稿已更新",
                        description: `${row.purchaseReturnNo} 草稿修改已保存。`,
                    })
                }
            />

            <PurchaseReturnSubmitDialog
                target={submitPurchaseTarget}
                onClose={() => setSubmitPurchaseTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已提交审批",
                        description: `${row.purchaseReturnNo} 已进入审批流程。`,
                    })
                }
            />

            <PurchaseReturnCancelApprovalDialog
                target={cancelPurchaseTarget}
                onClose={() => setCancelPurchaseTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货审批已撤回",
                        description: `${row.purchaseReturnNo} 已退回草稿。`,
                    })
                }
            />

            <SalesReturnWarehouseInspectDialog
                target={inspectTarget}
                onClose={() => setInspectTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "仓储退货验收已完成",
                        description: `${row.returnNo} 合格数量已计入仓库可用库存。`,
                    })
                }
            />

            <SalesReturnReshipDialog
                target={reshipTarget}
                onClose={() => setReshipTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "补发 / 重做已执行",
                        description: `${row.returnNo} 已登记补发并唤醒客户验收。`,
                    })
                }
            />

            <SalesReturnCompleteDialog
                target={completeSalesTarget}
                onClose={() => setCompleteSalesTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已结案",
                        description: `${row.returnNo} 已完成闭环。`,
                    })
                }
            />

            <SalesReturnConfirmCreditDialog
                idPrefix="returns-workbench-confirm-credit"
                target={confirmCreditTarget}
                onClose={() => setConfirmCreditTarget(null)}
            />

            <SalesReturnKeepInWarehouseDialog
                idPrefix="returns-workbench-keep-in-warehouse"
                target={keepInWarehouseTarget}
                onClose={() => setKeepInWarehouseTarget(null)}
            />

            <SalesReturnWaiveSupplierRecoveryDialog
                idPrefix="returns-workbench-waive-supplier-recovery"
                target={waiveTarget}
                onClose={() => setWaiveTarget(null)}
            />

            <SalesReturnVoidDialog
                target={voidSalesTarget}
                onClose={() => setVoidSalesTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已作废",
                        description: `${row.returnNo} 已作废并恢复原验收状态。`,
                    })
                }
            />

            <OutboundPurchaseReturnOrderDialog
                target={outboundTarget}
                onClose={() => setOutboundTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "退货出库已完成",
                        description: `${row.purchaseReturnNo} 已扣减仓库可用库存。`,
                    })
                }
            />

            <CompletePurchaseReturnOrderDialog
                target={completePurchaseTarget}
                onClose={() => setCompletePurchaseTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已完成",
                        description: `${row.purchaseReturnNo} 已办结。`,
                    })
                }
            />

            <VoidPurchaseReturnOrderDialog
                target={voidPurchaseTarget}
                onClose={() => setVoidPurchaseTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已作废",
                        description: `${row.purchaseReturnNo} 已作废。`,
                    })
                }
            />
        </ListWorkspacePage>
    )
}

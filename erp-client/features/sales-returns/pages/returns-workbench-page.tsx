"use client"

import { useMemo, useState } from "react"

import {
    BusinessEmptyState,
    ListSearchField,
    ListWorkspaceFilterBar,
    ListWorkspacePage,
    OptionCombobox,
    type ListWorkspaceFilterChip,
    type ListWorkspaceViewItem,
} from "@/components/business"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { PurchaseReturnOrdersQueueSection } from "@/features/purchase-orders/components/purchase-return-order-section"
import {
    SALES_RETURN_STATUS_LABEL,
    type SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import { SalesReturnCasesSection } from "@/features/sales-orders/components/sales-return-cases-section"
import { hasPermission } from "@/lib/permissions"

export type ReturnsWorkbenchTab = "sales" | "purchase"

const SALES_STATUS_ORDER: readonly SalesReturnCaseStatus[] = [
    "pending_warehouse_acceptance",
    "processing",
    "pending_procurement",
    "pending_finance",
    "completed",
    "voided",
]

const SALES_STATUS_OPTIONS: ReadonlyArray<{
    value: SalesReturnCaseStatus
    label: string
}> = SALES_STATUS_ORDER.map((status) => ({
    value: status,
    label: SALES_RETURN_STATUS_LABEL[status],
}))

const PURCHASE_STATUS_OPTIONS: ReadonlyArray<{
    value: string
    label: string
}> = [
    { value: "pending_execution", label: "待执行出库" },
    { value: "returned", label: "已退货" },
    { value: "completed", label: "已完成" },
    { value: "voided", label: "已作废" },
]

export function ReturnsWorkbenchPage({
    initialTab,
    initialQuery,
}: {
    initialTab?: ReturnsWorkbenchTab
    initialQuery?: string
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canSalesReturns = hasPermission(permissions, "sales_return_case:list")
    const canPurchaseReturns = hasPermission(
        permissions,
        "purchase_return_order:list",
    )

    const [selectedTab, setSelectedTab] = useState<ReturnsWorkbenchTab | null>(
        null,
    )
    const currentTab: ReturnsWorkbenchTab = useMemo(() => {
        const candidate = selectedTab ?? initialTab ?? "sales"
        if (candidate === "purchase" && canPurchaseReturns) return "purchase"
        if (candidate === "sales" && canSalesReturns) return "sales"
        if (canSalesReturns) return "sales"
        return "purchase"
    }, [canPurchaseReturns, canSalesReturns, initialTab, selectedTab])

    const [salesStatus, setSalesStatus] = useState<SalesReturnCaseStatus | "">(
        "",
    )
    const [salesSearch, setSalesSearch] = useState(() =>
        initialTab !== "purchase" ? (initialQuery ?? "") : "",
    )
    const [salesPage, setSalesPage] = useState(1)
    const [salesPageSize, setSalesPageSize] = useState(20)

    const [purchaseStatus, setPurchaseStatus] = useState<string>("")
    const [purchaseSearch, setPurchaseSearch] = useState(() =>
        initialTab === "purchase" ? (initialQuery ?? "") : "",
    )

    const viewItems = useMemo<ListWorkspaceViewItem[]>(() => {
        const list: ListWorkspaceViewItem[] = []
        if (canSalesReturns) {
            list.push({
                id: "returns-workbench-tab-sales",
                label: "销售售后",
                active: currentTab === "sales",
                onClick: () => setSelectedTab("sales"),
            })
        }
        if (canPurchaseReturns) {
            list.push({
                id: "returns-workbench-tab-purchase",
                label: "采购退货",
                active: currentTab === "purchase",
                onClick: () => setSelectedTab("purchase"),
            })
        }
        return list
    }, [canPurchaseReturns, canSalesReturns, currentTab])

    const salesChips = useMemo<ListWorkspaceFilterChip[]>(() => {
        const chips: ListWorkspaceFilterChip[] = []
        if (salesStatus) {
            chips.push({
                key: "status",
                label: `状态：${SALES_RETURN_STATUS_LABEL[salesStatus]}`,
                onClear: () => {
                    setSalesStatus("")
                    setSalesPage(1)
                },
            })
        }
        if (salesSearch.trim()) {
            chips.push({
                key: "search",
                label: `单号：${salesSearch.trim()}`,
                onClear: () => {
                    setSalesSearch("")
                    setSalesPage(1)
                },
            })
        }
        return chips
    }, [salesSearch, salesStatus])

    const purchaseChips = useMemo<ListWorkspaceFilterChip[]>(() => {
        const chips: ListWorkspaceFilterChip[] = []
        if (purchaseStatus) {
            const label =
                PURCHASE_STATUS_OPTIONS.find(
                    (item) => item.value === purchaseStatus,
                )?.label ?? purchaseStatus
            chips.push({
                key: "status",
                label: `状态：${label}`,
                onClear: () => setPurchaseStatus(""),
            })
        }
        if (purchaseSearch.trim()) {
            chips.push({
                key: "search",
                label: `单号：${purchaseSearch.trim()}`,
                onClear: () => setPurchaseSearch(""),
            })
        }
        return chips
    }, [purchaseSearch, purchaseStatus])

    if (profileQuery.isPending) {
        return (
            <ListWorkspacePage
                title="售后与异常"
                description="跟进销售短少、拒收、退货与服务不通过处理单，以及采购退货出库任务。"
                loading
            />
        )
    }

    if (!canSalesReturns && !canPurchaseReturns) {
        return (
            <ListWorkspacePage
                title="售后与异常"
                description="跟进销售短少、拒收、退货与服务不通过处理单，以及采购退货出库任务。"
            >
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

    return (
        <ListWorkspacePage
            title="售后与异常"
            description="跟进销售短少、拒收、退货与服务不通过处理单，以及采购退货出库任务。"
            views={
                viewItems.length >= 2
                    ? {
                          ariaLabel: "售后与退货视图",
                          items: viewItems,
                      }
                    : undefined
            }
            viewsPlacement="inline"
        >
            <div className="flex min-h-0 flex-1 flex-col bg-card">
                {currentTab === "sales" ? (
                    <>
                        <div className="border-b border-border/60 px-(--scaffold-px) py-3">
                            <ListWorkspaceFilterBar
                                reactive
                                idPrefix="returns-workbench-sales"
                                formAriaLabel="筛选销售售后处理单"
                                onSubmit={() => setSalesPage(1)}
                                search={
                                    <ListSearchField
                                        id="returns-workbench-sales-search"
                                        aria-label="按售后处理单号筛选"
                                        value={salesSearch}
                                        placeholder="搜索售后处理单号…"
                                        onChange={(next) => {
                                            setSalesSearch(next)
                                            setSalesPage(1)
                                        }}
                                    />
                                }
                                primaryFilters={
                                    <OptionCombobox
                                        id="returns-workbench-sales-status"
                                        aria-label="按售后单状态筛选"
                                        filterLabel="状态"
                                        placeholder="全部"
                                        size="sm"
                                        allowClear
                                        className="w-40"
                                        value={salesStatus || null}
                                        options={SALES_STATUS_OPTIONS}
                                        onValueChange={(next) => {
                                            setSalesStatus(
                                                (next ?? "") as
                                                    | SalesReturnCaseStatus
                                                    | "",
                                            )
                                            setSalesPage(1)
                                        }}
                                    />
                                }
                                chips={salesChips}
                                onClearAll={() => {
                                    setSalesStatus("")
                                    setSalesSearch("")
                                    setSalesPage(1)
                                }}
                            />
                        </div>
                        <div className="min-w-0 flex-1 overflow-y-auto px-(--scaffold-px) py-2">
                            <SalesReturnCasesSection
                                embedded
                                showOrderLink
                                statusFilter={salesStatus}
                                returnNoSearch={salesSearch.trim() || undefined}
                                page={salesPage}
                                pageSize={salesPageSize}
                                onPageChange={setSalesPage}
                                onPageSizeChange={(nextSize) => {
                                    setSalesPageSize(nextSize)
                                    setSalesPage(1)
                                }}
                            />
                        </div>
                    </>
                ) : (
                    <>
                        <div className="border-b border-border/60 px-(--scaffold-px) py-3">
                            <ListWorkspaceFilterBar
                                reactive
                                idPrefix="returns-workbench-purchase"
                                formAriaLabel="筛选采购退货单"
                                onSubmit={() => undefined}
                                search={
                                    <ListSearchField
                                        id="returns-workbench-purchase-search"
                                        aria-label="按采购退货单号筛选"
                                        value={purchaseSearch}
                                        placeholder="搜索采购退货单号…"
                                        onChange={setPurchaseSearch}
                                    />
                                }
                                primaryFilters={
                                    <OptionCombobox
                                        id="returns-workbench-purchase-status"
                                        aria-label="按采购退货状态筛选"
                                        filterLabel="状态"
                                        placeholder="全部"
                                        size="sm"
                                        allowClear
                                        className="w-40"
                                        value={purchaseStatus || null}
                                        options={PURCHASE_STATUS_OPTIONS}
                                        onValueChange={(next) =>
                                            setPurchaseStatus(next ?? "")
                                        }
                                    />
                                }
                                chips={purchaseChips}
                                onClearAll={() => {
                                    setPurchaseStatus("")
                                    setPurchaseSearch("")
                                }}
                            />
                        </div>
                        <div className="min-w-0 flex-1 overflow-y-auto px-(--scaffold-px) py-2">
                            <PurchaseReturnOrdersQueueSection
                                statusFilter={purchaseStatus || undefined}
                                purchaseReturnNoSearch={
                                    purchaseSearch.trim() || undefined
                                }
                            />
                        </div>
                    </>
                )}
            </div>
        </ListWorkspacePage>
    )
}

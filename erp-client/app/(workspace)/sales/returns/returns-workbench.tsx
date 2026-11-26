"use client"

import { useState } from "react"

import { PageScaffold } from "@/components/business/page"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { PurchaseReturnOrdersQueueSection } from "@/features/purchase-orders/components/purchase-return-order-section"
import type { SalesReturnCaseStatus } from "@/features/sales-orders/api/sales-return-cases"
import { SalesReturnCasesSection } from "@/features/sales-orders/components/sales-return-cases-section"
import { hasPermission } from "@/lib/permissions"

type WorkbenchTab = "sales" | "purchase"

const SALES_STATUS_FILTERS: ReadonlyArray<{
    value: SalesReturnCaseStatus | ""
    label: string
}> = [
    { value: "", label: "全部状态" },
    { value: "pending_warehouse_acceptance", label: "待仓储验收" },
    { value: "processing", label: "处理中（待补发）" },
    { value: "pending_procurement", label: "待采购处理" },
    { value: "pending_finance", label: "待财务处理" },
    { value: "completed", label: "已完成" },
    { value: "voided", label: "已作废" },
]

const PURCHASE_STATUS_FILTERS: ReadonlyArray<{
    value: string
    label: string
}> = [
    { value: "", label: "全部状态" },
    { value: "pending_execution", label: "待执行出库" },
    { value: "returned", label: "已退货" },
    { value: "completed", label: "已完成" },
    { value: "voided", label: "已作废" },
]

export function ReturnsWorkbench({
    initialTab,
}: {
    initialTab?: WorkbenchTab
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canSalesReturns = hasPermission(permissions, "sales_return_case:list")
    const canPurchaseReturns = hasPermission(
        permissions,
        "purchase_return_order:list",
    )

    const resolvedDefaultTab: WorkbenchTab =
        initialTab === "purchase" && canPurchaseReturns
            ? "purchase"
            : canSalesReturns
              ? "sales"
              : "purchase"
    const [activeTab, setActiveTab] = useState<WorkbenchTab | null>(null)
    const currentTab: WorkbenchTab = activeTab ?? resolvedDefaultTab

    const [salesStatus, setSalesStatus] = useState<SalesReturnCaseStatus | "">(
        "",
    )
    const [salesSearch, setSalesSearch] = useState("")
    const [purchaseStatus, setPurchaseStatus] = useState<string>("")
    const [purchaseSearch, setPurchaseSearch] = useState("")

    return (
        <PageScaffold>
            <header className="space-y-1.5">
                <h1 className="text-page-title font-semibold tracking-tight text-foreground">
                    售后与异常
                </h1>
                <p className="text-body-compact text-muted-foreground">
                    集中跟进短少、拒收、退货与服务不通过处理单（补发 /
                    退货入库验收），以及公司仓退供应商的退货出库任务。
                </p>
            </header>

            {canSalesReturns && canPurchaseReturns ? (
                <div
                    role="tablist"
                    aria-label="售后与退货分区"
                    className="flex flex-wrap items-center gap-2 border-b border-border/80 pb-3"
                >
                    <Button
                        id="returns-workbench-tab-sales"
                        type="button"
                        role="tab"
                        aria-selected={currentTab === "sales"}
                        size="sm"
                        variant={currentTab === "sales" ? "default" : "outline"}
                        onClick={() => setActiveTab("sales")}
                    >
                        销售异常与售后处理
                    </Button>
                    <Button
                        id="returns-workbench-tab-purchase"
                        type="button"
                        role="tab"
                        aria-selected={currentTab === "purchase"}
                        size="sm"
                        variant={
                            currentTab === "purchase" ? "default" : "outline"
                        }
                        onClick={() => setActiveTab("purchase")}
                    >
                        采购退货出库队列
                    </Button>
                </div>
            ) : null}

            {currentTab === "sales" ? (
                <div className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex flex-wrap items-center gap-1.5">
                            {SALES_STATUS_FILTERS.map((option) => (
                                <Button
                                    key={option.value || "all"}
                                    id={`returns-workbench-sales-status-${option.value || "all"}`}
                                    type="button"
                                    size="sm"
                                    variant={
                                        salesStatus === option.value
                                            ? "default"
                                            : "outline"
                                    }
                                    onClick={() => setSalesStatus(option.value)}
                                >
                                    {option.label}
                                </Button>
                            ))}
                        </div>
                        <div className="w-full sm:w-64">
                            <Input
                                id="returns-workbench-sales-search"
                                aria-label="按售后处理单号筛选"
                                value={salesSearch}
                                placeholder="搜索处理单号…"
                                onChange={(event) =>
                                    setSalesSearch(event.target.value)
                                }
                            />
                        </div>
                    </div>

                    <SalesReturnCasesSection
                        statusFilter={salesStatus}
                        returnNoSearch={salesSearch.trim() || undefined}
                        showOrderLink
                    />
                </div>
            ) : (
                <div className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex flex-wrap items-center gap-1.5">
                            {PURCHASE_STATUS_FILTERS.map((option) => (
                                <Button
                                    key={option.value || "all"}
                                    id={`returns-workbench-purchase-status-${option.value || "all"}`}
                                    type="button"
                                    size="sm"
                                    variant={
                                        purchaseStatus === option.value
                                            ? "default"
                                            : "outline"
                                    }
                                    onClick={() =>
                                        setPurchaseStatus(option.value)
                                    }
                                >
                                    {option.label}
                                </Button>
                            ))}
                        </div>
                        <div className="w-full sm:w-64">
                            <Input
                                id="returns-workbench-purchase-search"
                                aria-label="按采购退货单号筛选"
                                value={purchaseSearch}
                                placeholder="搜索采购退货单号…"
                                onChange={(event) =>
                                    setPurchaseSearch(event.target.value)
                                }
                            />
                        </div>
                    </div>

                    <PurchaseReturnOrdersQueueSection
                        statusFilter={purchaseStatus || undefined}
                        purchaseReturnNoSearch={
                            purchaseSearch.trim() || undefined
                        }
                    />
                </div>
            )}
        </PageScaffold>
    )
}

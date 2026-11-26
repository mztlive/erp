"use client"

import { useState } from "react"

import {
    DetailWorkspaceSection,
    DetailWorkspaceSubTabs,
    DetailWorkspaceTabs,
} from "@/components/business"
import { useAccountProfileQuery } from "@/features/auth/queries"
import type { SalesArrangementState } from "@/features/delivery-arrangements/hooks/use-sales-arrangement"
import { SalesTimeline } from "@/features/document-timeline/components/sales-timeline"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"
import type { SalesOrderDetailView } from "../api/sales-orders"
import type { AcceptanceEligibleFact } from "../lib/acceptance-types"
import { getProcurementAttention } from "../lib/procurement-attention"
import {
    isSalesOrderApprovalInProgress,
    isWorkSection,
    type NavSectionId,
    type SalesOrderDetailActionResult,
    type WorkSectionId,
} from "../lib/sales-order-detail-model"
import {
    SALES_ORDER_SECTION_GROUPS,
    salesOrderSectionGroup,
} from "../lib/sales-order-detail-navigation"
import { AcceptanceWorkspace } from "./acceptance-workspace"
import type { DeliveryProgressQuery } from "./sales-order-delivery-overview"
import {
    AcceptancePanel,
    CollaborationPanel,
    OverviewPanel,
    PurchasePanel,
    VersionsPanel,
} from "./sales-order-detail-panels"
import { SalesOrderCustomerFinancePanel } from "./sales-order-detail-receivable-panel"
import { SalesOrderDocumentsPanel } from "./sales-order-documents-panel"
import { ExtraCostPanel } from "./sales-order-extra-cost-panel"
import { SalesOrderProcessPanel } from "./sales-order-process-panel"
import { SalesReturnCaseCreateDialog } from "./sales-return-case-create-dialog"
import { SalesReturnCasesSection } from "./sales-return-cases-section"
import { useSalesReturnCasesQuery } from "../hooks/use-sales-return-cases"

export type SalesOrderVisibleNavItem = {
    id: NavSectionId
    label: string
    hint: string
    show: boolean
}

/** 置于 DetailWorkspaceChrome 底部的一体化通栏分区导航。 */
export function SalesOrderDetailSectionTabs({
    order,
    section,
    navSection,
    visibleNav,
    canAccept,
    arrangement,
    onSelectSection,
}: {
    order: SalesOrderDetailView
    section?: string
    navSection: NavSectionId
    visibleNav: SalesOrderVisibleNavItem[]
    canAccept: boolean
    arrangement?: SalesArrangementState
    onSelectSection: (
        next: NavSectionId | WorkSectionId,
        extras?: { mode?: "register" },
    ) => void
}) {
    const profileQuery = useAccountProfileQuery()
    const canReadReturns = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:list",
    )
    const group = salesOrderSectionGroup(navSection)
    const isCard = order.nature === "card_voucher"
    const returnCasesQuery = useSalesReturnCasesQuery(
        { salesOrderId: order.id, page: 1, pageSize: 50 },
        canReadReturns && !isCard && order.currentRevisionNo != null,
    )
    const openReturnCount = (returnCasesQuery.data?.items ?? []).filter(
        (item) => item.status !== "completed" && item.status !== "voided",
    ).length
    const purchaseNeedsAttention =
        !isCard &&
        order.currentRevisionNo != null &&
        order.primaryStatus.code !== "voided" &&
        getProcurementAttention(order.related.procurementProgress)
            .needsAttention

    const gatedNav = visibleNav.filter(
        (nav) => nav.id !== "returns" || canReadReturns,
    )

    const items = SALES_ORDER_SECTION_GROUPS.filter((item) =>
        gatedNav.some((nav) => salesOrderSectionGroup(nav.id) === item.id),
    ).map((item) => {
        const warning = item.id === "fulfillment" && purchaseNeedsAttention
        const changing =
            item.id === "versions" && Boolean(order.activeChangeOrder)
        const hasOpenReturns = item.id === "versions" && openReturnCount > 0
        const arrangementNeedsCheck =
            item.id === "fulfillment" &&
            !isCard &&
            Boolean(arrangement?.sourceChanged)
        const arrangementPending =
            item.id === "fulfillment" &&
            !isCard &&
            Boolean(arrangement?.hasPending)
        const warningLabel = warning
            ? "异常"
            : changing
              ? "改单中"
              : hasOpenReturns
                ? `售后 ${openReturnCount}`
                : arrangementNeedsCheck
                  ? "待核对"
                  : arrangementPending
                    ? "待补地址"
                    : undefined
        const pending = item.id === "fulfillment" && canAccept
        const approving =
            item.id === "timeline" && isSalesOrderApprovalInProgress(order)
        return {
            ...item,
            label:
                isCard && item.id === "fulfillment"
                    ? "履约"
                    : isCard && item.id === "versions"
                      ? "历史版本"
                      : item.label,
            badge: warningLabel ? (
                <span className="num rounded-sm bg-warning-soft px-1.5 py-0.5 text-tiny font-medium text-warning-soft-foreground">
                    {warningLabel}
                </span>
            ) : pending || approving ? (
                <span className="rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground">
                    {pending ? "待验收" : "审批中"}
                </span>
            ) : undefined,
        }
    })

    return (
        <DetailWorkspaceTabs
            value={group}
            onValueChange={(value) => {
                const next = value as NavSectionId
                if (next !== group || isWorkSection(section))
                    onSelectSection(next)
            }}
            items={items}
            ariaLabel="销售单分区"
            tabIdPrefix={`sales-orders-detail-tabs-${toAutomationIdSegment(order.id)}-tab`}
        />
    )
}

/** 销售单分区正文：二级柔底分段切换 + 无框水平细线分区内容。 */
export function SalesOrderDetailSectionContent({
    order,
    section,
    navSection,
    visibleNav,
    canAccept,
    canOperateAcceptance,
    canReadDelivery,
    canViewExtraCost,
    canAddExpensePurchase,
    deliveryQuery,
    arrangement,
    onSelectSection,
    onApprovalResult,
}: {
    order: SalesOrderDetailView
    section?: string
    navSection: NavSectionId
    visibleNav: SalesOrderVisibleNavItem[]
    canAccept: boolean
    canOperateAcceptance: boolean
    canReadDelivery: boolean
    canViewExtraCost: boolean
    canAddExpensePurchase: boolean
    deliveryQuery: DeliveryProgressQuery
    arrangement?: SalesArrangementState
    onSelectSection: (
        next: NavSectionId | WorkSectionId,
        extras?: { mode?: "register" },
    ) => void
    onApprovalResult: (result: SalesOrderDetailActionResult) => void
}) {
    const profileQuery = useAccountProfileQuery()
    const canReadReturns = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:list",
    )
    const canCreateReturnCase = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:create",
    )
    const [exceptionDialogOpen, setExceptionDialogOpen] = useState(false)
    const [exceptionInitialFact, setExceptionInitialFact] =
        useState<AcceptanceEligibleFact | null>(null)

    const group = salesOrderSectionGroup(navSection)
    const isCard = order.nature === "card_voucher"
    const returnCasesQuery = useSalesReturnCasesQuery(
        { salesOrderId: order.id, page: 1, pageSize: 50 },
        canReadReturns && !isCard && order.currentRevisionNo != null,
    )
    const openReturnCount = (returnCasesQuery.data?.items ?? []).filter(
        (item) => item.status !== "completed" && item.status !== "voided",
    ).length
    const subitems = visibleNav.filter(
        (item) =>
            salesOrderSectionGroup(item.id) === group &&
            !(isCard && item.id === "collaboration") &&
            !(item.id === "returns" && !canReadReturns),
    )
    const prefix = toAutomationIdSegment(order.id)
    const pendingAcceptanceCount =
        canReadDelivery && !deliveryQuery.isError
            ? (deliveryQuery.data?.pendingFactCount ?? 0)
            : 0
    const pendingFreightCount = canAddExpensePurchase
        ? (order.related.freightFollowUps?.length ?? 0)
        : 0

    return (
        <>
            {group !== "timeline" && subitems.length > 1 ? (
                <DetailWorkspaceSubTabs
                    value={navSection}
                    onValueChange={(next) =>
                        onSelectSection(next as NavSectionId)
                    }
                    ariaLabel="当前分区内容"
                    idPrefix="sales-order-section"
                    items={subitems.map((item) => ({
                        id: item.id,
                        title: item.hint,
                        label:
                            item.id === "fulfillment"
                                ? "销售明细与交付"
                                : item.id === "acceptance"
                                  ? "客户验收"
                                  : item.label,
                        badge:
                            item.id === "acceptance" &&
                            pendingAcceptanceCount > 0 ? (
                                <span
                                    className={
                                        canAccept
                                            ? "num rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground"
                                            : "num rounded-sm bg-muted px-1.5 py-0.5 text-tiny font-medium text-muted-foreground"
                                    }
                                >
                                    待验 {pendingAcceptanceCount}
                                </span>
                            ) : item.id === "extra-cost" &&
                              pendingFreightCount > 0 ? (
                                <span className="rounded-sm bg-warning-soft px-1.5 py-0.5 text-tiny font-medium text-warning-soft-foreground">
                                    运费待补
                                </span>
                            ) : item.id === "returns" && openReturnCount > 0 ? (
                                <span className="num rounded-sm bg-warning-soft px-1.5 py-0.5 text-tiny font-medium text-warning-soft-foreground">
                                    待处理 {openReturnCount}
                                </span>
                            ) : undefined,
                    }))}
                />
            ) : null}

            {navSection === "overview" ? (
                <OverviewPanel
                    order={order}
                    arrangement={arrangement}
                    onOpenFulfillment={() => onSelectSection("fulfillment")}
                    related={
                        <DetailWorkspaceSection width="form">
                            <SalesTimeline
                                salesOrderId={order.id}
                                idPrefix={`sales-overview-timeline-${prefix}`}
                                compact
                                onOpenFull={() => onSelectSection("timeline")}
                                currentDocument={{
                                    type: "sales_order",
                                    id: order.id,
                                }}
                            />
                        </DetailWorkspaceSection>
                    }
                />
            ) : null}

            {group === "timeline" ? (
                <SalesOrderProcessPanel
                    deliveryQuery={deliveryQuery}
                    canReadDelivery={canReadDelivery}
                    visibleSections={visibleNav
                        .filter((item) => item.show)
                        .map((item) => item.id)}
                    key={order.id}
                    order={order}
                    section={navSection}
                    onSelectSection={onSelectSection}
                />
            ) : null}

            {navSection === "fulfillment" ? (
                isCard ? (
                    <CollaborationPanel order={order} />
                ) : (
                    <PurchasePanel
                        order={order}
                        deliveryQuery={deliveryQuery}
                        arrangement={arrangement}
                        canReadDelivery={canReadDelivery}
                        canAccept={canAccept}
                        onStartAcceptance={() =>
                            onSelectSection("acceptance", { mode: "register" })
                        }
                        onOpenExtraCost={
                            canViewExtraCost || canAddExpensePurchase
                                ? () => onSelectSection("extra-cost")
                                : undefined
                        }
                    />
                )
            ) : null}

            {navSection === "collaboration" ? (
                <CollaborationPanel order={order} />
            ) : null}

            {navSection === "extra-cost" ? (
                <ExtraCostPanel
                    order={order}
                    canViewExtraCost={canViewExtraCost}
                    canAddExpensePurchase={canAddExpensePurchase}
                />
            ) : null}

            {navSection === "acceptance" ? (
                canReadDelivery ? (
                    canOperateAcceptance &&
                    order.allowedActions.includes("REGISTER_ACCEPTANCE") ? (
                        <AcceptanceWorkspace
                            key={order.id}
                            salesOrderId={order.id}
                            ownerUserId={order.ownerUserId}
                            ownerName={order.ownerName}
                            onReportException={
                                canCreateReturnCase
                                    ? (fact) => {
                                          setExceptionInitialFact(fact ?? null)
                                          setExceptionDialogOpen(true)
                                      }
                                    : undefined
                            }
                            onPosted={({
                                acceptanceNo,
                                remainingEligibleCount,
                            }) =>
                                onApprovalResult({
                                    status: "succeeded",
                                    title: "客户验收已登记",
                                    description:
                                        remainingEligibleCount > 0
                                            ? `还有 ${remainingEligibleCount} 批交付待验收。`
                                            : "当前交付批次已全部验收，交付进度已更新。",
                                    reference: acceptanceNo,
                                })
                            }
                        />
                    ) : (
                        <AcceptancePanel order={order} />
                    )
                ) : (
                    <DetailWorkspaceSection width="form">
                        <p className="text-xs text-muted-foreground">
                            当前无法读取客户验收资料，请核对账号权限。
                        </p>
                    </DetailWorkspaceSection>
                )
            ) : null}

            {navSection === "receivable" ||
            navSection === "receipt" ||
            navSection === "invoice" ? (
                <SalesOrderCustomerFinancePanel
                    key={order.id}
                    order={order}
                    section={navSection}
                />
            ) : null}

            {navSection === "documents" ? (
                <SalesOrderDocumentsPanel order={order} />
            ) : null}

            {navSection === "versions" ? (
                <VersionsPanel
                    showActiveChange={section !== "change-review"}
                    order={order}
                    onApprovalResult={onApprovalResult}
                />
            ) : null}

            {navSection === "returns" ? (
                canReadReturns ? (
                    <>
                        <SalesReturnCasesSection
                            order={order}
                            hasHeaderPrimaryAction={
                                canAccept || Boolean(order.activeChangeOrder)
                            }
                            onNavigateSection={(next) => onSelectSection(next)}
                        />
                        <DetailWorkspaceSection width="form">
                            <SalesTimeline
                                key={`returns-${order.id}`}
                                salesOrderId={order.id}
                                idPrefix={`sales-returns-timeline-${prefix}`}
                                fixedCategory="returns"
                                currentDocument={{
                                    type: "sales_order",
                                    id: order.id,
                                }}
                            />
                        </DetailWorkspaceSection>
                    </>
                ) : (
                    <DetailWorkspaceSection width="form">
                        <p className="text-xs text-muted-foreground">
                            当前账号没有查看售后处理记录的权限。
                        </p>
                    </DetailWorkspaceSection>
                )
            ) : null}

            {canCreateReturnCase ? (
                <SalesReturnCaseCreateDialog
                    open={exceptionDialogOpen}
                    onOpenChange={(next) => {
                        setExceptionDialogOpen(next)
                        if (!next) setExceptionInitialFact(null)
                    }}
                    order={order}
                    initialFact={exceptionInitialFact}
                    onCreated={(created) => {
                        onApprovalResult({
                            status: "succeeded",
                            title: "已登记履约异常 / 售后处理单",
                            description: `已生成处理单 ${created.returnNo}（${created.resolutionModeLabel}），可在「变更与售后 → 售后记录」中跟进补发、退货入库或结案。`,
                            reference: created.returnNo,
                        })
                    }}
                />
            ) : null}
        </>
    )
}

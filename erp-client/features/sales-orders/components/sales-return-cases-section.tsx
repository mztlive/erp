"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import {
    ArrowUpRightIcon,
    BanIcon,
    CheckIcon,
    CircleCheckIcon,
    CopyIcon,
    PlusIcon,
    RefreshCwIcon,
    RotateCcwIcon,
} from "lucide-react"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailHint,
    DetailInlineTable,
    DetailWorkspaceSection,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import type {
    SalesReturnCaseRow,
    SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnCompleteDialog,
    SalesReturnReshipDialog,
    SalesReturnVoidDialog,
    SalesReturnWarehouseInspectDialog,
} from "@/features/sales-orders/components/sales-return-case-action-dialogs"
import { SalesReturnCaseCreateDialog } from "@/features/sales-orders/components/sales-return-case-create-dialog"
import { useSalesReturnCasesQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatOccurredAt,
    isPositiveQty,
    qtyWithUnit,
} from "@/features/sales-orders/lib/acceptance-model"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"
import { cn } from "@/lib/utils"

type SalesOrderLineMeta = {
    name: string
    spec?: string
    unitName?: string
}

function getCaseMarker(row: SalesReturnCaseRow) {
    if (row.status === "voided") {
        return {
            icon: BanIcon,
            className: "bg-neutral-soft text-muted-foreground",
        }
    }
    if (row.status === "completed") {
        return {
            icon: CircleCheckIcon,
            className: "bg-success-soft text-success-soft-foreground",
        }
    }
    if (row.resolutionMode === "reship") {
        return {
            icon: RefreshCwIcon,
            className: "bg-info-soft text-info-soft-foreground",
        }
    }
    return {
        icon: RotateCcwIcon,
        className: "bg-warning-soft text-warning-soft-foreground",
    }
}

function CopyReturnNoButton({
    id,
    returnNo,
}: {
    id: string
    returnNo: string
}) {
    const [copied, setCopied] = useState(false)
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

    useEffect(() => {
        return () => {
            if (timerRef.current) clearTimeout(timerRef.current)
        }
    }, [])

    const handleCopy = async () => {
        try {
            await navigator.clipboard.writeText(returnNo)
            setCopied(true)
            if (timerRef.current) clearTimeout(timerRef.current)
            timerRef.current = setTimeout(() => setCopied(false), 1500)
        } catch {
            toast.add({
                type: "error",
                title: "复制失败",
                description: "当前浏览器环境不允许写入剪贴板。",
            })
        }
    }

    return (
        <Button
            id={id}
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label={copied ? "已复制售后处理单号" : "复制售后处理单号"}
            title={copied ? "已复制" : "复制单号"}
            className="size-5 text-muted-foreground/75 hover:text-foreground"
            onClick={() => void handleCopy()}
        >
            {copied ? (
                <CheckIcon aria-hidden="true" className="size-3 text-success" />
            ) : (
                <CopyIcon aria-hidden="true" className="size-3" />
            )}
        </Button>
    )
}

function SalesReturnCaseItem({
    row,
    lineMeta,
    showOrderLink,
    canReship,
    canInspect,
    canComplete,
    canVoid,
    onInspect,
    onReship,
    onComplete,
    onVoid,
}: {
    row: SalesReturnCaseRow
    lineMeta: ReadonlyMap<string, SalesOrderLineMeta>
    showOrderLink: boolean
    canReship: boolean
    canInspect: boolean
    canComplete: boolean
    canVoid: boolean
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onVoid: (row: SalesReturnCaseRow) => void
}) {
    const seg = toAutomationIdSegment(row.id)
    const isVoided = row.status === "voided"
    const isTerminal = row.status === "completed" || isVoided
    const isReship = row.resolutionMode === "reship"
    const hasRemainingReship = row.lines.some((line) =>
        isPositiveQty(line.remainingReshipQuantity),
    )
    const hasUninspected = row.lines.some(
        (line) => line.receivedQuantity == null,
    )
    const hasAnyExecution = row.lines.some(
        (line) =>
            line.receivedQuantity != null ||
            isPositiveQty(line.reshippedQuantity),
    )
    const showReship =
        canReship && !isTerminal && isReship && hasRemainingReship
    const showInspect =
        canInspect &&
        !isTerminal &&
        row.returnRoute === "company_warehouse" &&
        hasUninspected
    const showComplete =
        canComplete && !isTerminal && row.returnRoute !== "direct_to_supplier"
    const showVoid = canVoid && !isTerminal && !hasAnyExecution
    const hasPrimaryOperation = showInspect || showReship
    const hasActions = showInspect || showReship || showComplete || showVoid
    const showWarehouseColumns =
        row.returnRoute === "company_warehouse" ||
        row.lines.some((line) => line.receivedQuantity != null)

    const marker = getCaseMarker(row)
    const CaseIcon = marker.icon

    return (
        <li
            id={`sales-return-case-${seg}`}
            className={cn(
                "space-y-4 py-5 first:pt-4 last:pb-4",
                isVoided && "opacity-70",
            )}
        >
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2.5">
                <div className="flex min-w-0 flex-1 items-start gap-3">
                    <span
                        aria-hidden="true"
                        className={cn(
                            "mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg",
                            marker.className,
                        )}
                    >
                        <CaseIcon className="size-4" />
                    </span>

                    <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                            <h3 className="text-body-compact font-semibold text-foreground">
                                {row.caseTypeLabel}
                                <span
                                    aria-hidden="true"
                                    className="mx-1.5 font-normal text-muted-foreground/60"
                                >
                                    ·
                                </span>
                                {row.resolutionModeLabel}
                            </h3>
                            <BusinessStatusBadge
                                context="list"
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                        </div>

                        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
                            <span className="inline-flex min-w-0 items-center gap-1">
                                <span>单号</span>
                                <span className="num break-all font-mono text-foreground/75">
                                    {row.returnNo}
                                </span>
                                <CopyReturnNoButton
                                    id={`sales-return-case-${seg}-copy-no`}
                                    returnNo={row.returnNo}
                                />
                            </span>
                            <span aria-hidden="true" className="text-border">
                                ·
                            </span>
                            <span className="num">
                                发现于{" "}
                                {formatOccurredAt(
                                    new Date(
                                        row.discoveredAt * 1000,
                                    ).toISOString(),
                                )}
                            </span>
                            {row.evidenceAttachmentIds.length > 0 ? (
                                <>
                                    <span
                                        aria-hidden="true"
                                        className="text-border"
                                    >
                                        ·
                                    </span>
                                    <span className="num">
                                        凭证 {row.evidenceAttachmentIds.length}{" "}
                                        份
                                    </span>
                                </>
                            ) : null}
                            {showOrderLink ? (
                                <>
                                    <span
                                        aria-hidden="true"
                                        className="text-border"
                                    >
                                        ·
                                    </span>
                                    <Link
                                        href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=returns`}
                                        className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                                    >
                                        查看原销售单
                                        <ArrowUpRightIcon
                                            aria-hidden="true"
                                            className="size-3"
                                        />
                                    </Link>
                                </>
                            ) : null}
                        </div>
                    </div>
                </div>

                {hasActions ? (
                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                        {showInspect ? (
                            <Button
                                id={`sales-return-case-${seg}-inspect`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onInspect(row)}
                            >
                                仓储退货验收
                            </Button>
                        ) : null}
                        {showReship ? (
                            <Button
                                id={`sales-return-case-${seg}-reship`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onReship(row)}
                            >
                                执行补发 / 重做
                            </Button>
                        ) : null}
                        {showComplete ? (
                            <Button
                                id={`sales-return-case-${seg}-complete`}
                                type="button"
                                size="sm"
                                variant={
                                    hasPrimaryOperation ? "ghost" : "outline"
                                }
                                className={
                                    hasPrimaryOperation
                                        ? detailWorkspaceStyles.subtleButton
                                        : undefined
                                }
                                onClick={() => onComplete(row)}
                            >
                                确认结案
                            </Button>
                        ) : null}
                        {showVoid ? (
                            <Button
                                id={`sales-return-case-${seg}-void`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={
                                    detailWorkspaceStyles.quietDangerButton
                                }
                                onClick={() => onVoid(row)}
                            >
                                作废
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </div>

            <dl className="grid gap-x-6 gap-y-2.5 sm:grid-cols-12">
                <div className="min-w-0 space-y-0.5 sm:col-span-3">
                    <dt className="text-xs font-medium text-muted-foreground">
                        退货路径
                    </dt>
                    <dd className="text-body-compact text-foreground">
                        {row.returnRouteLabel}
                    </dd>
                </div>
                <div className="min-w-0 space-y-0.5 sm:col-span-9">
                    <dt className="text-xs font-medium text-muted-foreground">
                        异常说明
                    </dt>
                    <dd className="whitespace-pre-wrap break-words text-body-compact text-foreground">
                        {row.reason.trim() || "—"}
                    </dd>
                </div>
            </dl>

            {row.returnRoute === "direct_to_supplier" &&
            row.status === "pending_procurement" &&
            row.lines.some((line) => !line.sourceDeliveryId) ? (
                <p className="text-body-compact text-muted-foreground">
                    该处理单缺少原发货批次。请核对商品，作废后从正确批次重新登记。
                </p>
            ) : null}

            {row.returnRoute === "direct_to_supplier" &&
            row.status === "pending_finance" ? (
                <p className="text-body-compact text-muted-foreground">
                    供应商已收货。请从原销售单办理减量，按原采购单继续处理退款或红票及采购改单。
                </p>
            ) : null}

            {row.lines.length > 0 ? (
                <DetailInlineTable
                    frame="none"
                    className="border-t border-border/50"
                >
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>商品明细</TableHead>
                                <TableHead data-align="end">申请数量</TableHead>
                                {isReship ? (
                                    <>
                                        <TableHead data-align="end">
                                            已补发
                                        </TableHead>
                                        <TableHead data-align="end">
                                            待补发
                                        </TableHead>
                                    </>
                                ) : null}
                                {showWarehouseColumns ? (
                                    <>
                                        <TableHead data-align="end">
                                            仓储实收
                                        </TableHead>
                                        <TableHead data-align="end">
                                            质检与入库
                                        </TableHead>
                                    </>
                                ) : null}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {row.lines.map((line, index) => {
                                const meta = lineMeta.get(line.salesOrderLineId)
                                const itemName =
                                    meta?.name ||
                                    (row.lines.length > 1
                                        ? `销售明细 #${index + 1}`
                                        : "销售明细")
                                const hasRemaining = isPositiveQty(
                                    line.remainingReshipQuantity,
                                )

                                return (
                                    <TableRow key={line.id}>
                                        <TableCell className="whitespace-normal">
                                            <div className="font-medium text-foreground">
                                                {itemName}
                                            </div>
                                            {meta?.spec &&
                                            meta.spec !== "无规格" ? (
                                                <div className="num mt-0.5 text-xs text-muted-foreground">
                                                    {meta.spec}
                                                </div>
                                            ) : null}
                                        </TableCell>
                                        <TableCell
                                            data-align="end"
                                            className="num font-medium text-foreground"
                                        >
                                            {qtyWithUnit(
                                                line.requestedQuantity,
                                                meta?.unitName,
                                            )}
                                        </TableCell>
                                        {isReship ? (
                                            <>
                                                <TableCell
                                                    data-align="end"
                                                    className="num text-muted-foreground"
                                                >
                                                    {qtyWithUnit(
                                                        line.reshippedQuantity,
                                                        meta?.unitName,
                                                    )}
                                                </TableCell>
                                                <TableCell
                                                    data-align="end"
                                                    className={cn(
                                                        "num",
                                                        hasRemaining
                                                            ? "font-medium text-warning-soft-foreground"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {qtyWithUnit(
                                                        line.remainingReshipQuantity,
                                                        meta?.unitName,
                                                    )}
                                                </TableCell>
                                            </>
                                        ) : null}
                                        {showWarehouseColumns ? (
                                            <>
                                                <TableCell
                                                    data-align="end"
                                                    className={cn(
                                                        "num",
                                                        line.receivedQuantity !=
                                                            null
                                                            ? "text-foreground"
                                                            : "text-muted-foreground",
                                                    )}
                                                >
                                                    {line.receivedQuantity !=
                                                    null
                                                        ? qtyWithUnit(
                                                              line.receivedQuantity,
                                                              meta?.unitName,
                                                          )
                                                        : "待验收"}
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    {line.qualityResult ? (
                                                        <span className="inline-flex items-center justify-end gap-2">
                                                            <StatusBadge
                                                                appearance="quiet"
                                                                tone={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "success"
                                                                        : "destructive"
                                                                }
                                                                label={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "合格"
                                                                        : "不合格"
                                                                }
                                                            />
                                                            <span className="num text-xs text-muted-foreground">
                                                                入库{" "}
                                                                {qtyWithUnit(
                                                                    line.restockableQuantity ??
                                                                        "0",
                                                                    meta?.unitName,
                                                                )}
                                                            </span>
                                                        </span>
                                                    ) : (
                                                        <span className="text-xs text-muted-foreground">
                                                            —
                                                        </span>
                                                    )}
                                                </TableCell>
                                            </>
                                        ) : null}
                                    </TableRow>
                                )
                            })}
                        </TableBody>
                    </Table>
                </DetailInlineTable>
            ) : null}
        </li>
    )
}

export function SalesReturnCasesSection({
    order,
    statusFilter,
    returnNoSearch,
    showOrderLink = false,
}: {
    /** 传入销售单详情时按本单过滤并展示「登记履约异常 / 售后」入口；不传时用于全局售后处理列表。 */
    order?: SalesOrderDetailView
    statusFilter?: SalesReturnCaseStatus | ""
    returnNoSearch?: string
    showOrderLink?: boolean
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "sales_return_case:list")
    const canCreate = hasPermission(permissions, "sales_return_case:create")
    const canReship = hasPermission(permissions, "sales_return_case:reship")
    const canInspect = hasPermission(permissions, "sales_return_case:inspect")
    const canComplete = hasPermission(permissions, "sales_return_case:complete")
    const canVoid = hasPermission(permissions, "sales_return_case:void")

    const query = useSalesReturnCasesQuery(
        {
            salesOrderId: order?.id,
            status: statusFilter,
            returnNo: returnNoSearch,
        },
        canList,
    )

    const [createOpen, setCreateOpen] = useState(false)
    const [reshipTarget, setReshipTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [inspectTarget, setInspectTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )

    const { lineLabels, lineMeta } = useMemo(() => {
        const labels = new Map<string, string>()
        const meta = new Map<string, SalesOrderLineMeta>()
        if (order) {
            for (const line of order.lineItems) {
                labels.set(line.id, line.name)
                meta.set(line.id, {
                    name: line.name,
                    spec: line.sku,
                    unitName: line.unitName,
                })
            }
        }
        return { lineLabels: labels, lineMeta: meta }
    }, [order])

    if (!canList) {
        return (
            <DetailWorkspaceSection width="form" title="履约异常与售后处理">
                <p className="text-xs text-muted-foreground">
                    当前账号没有查看售后处理单的权限。
                </p>
            </DetailWorkspaceSection>
        )
    }

    const items = query.data?.items ?? []
    const totalCount = query.data?.total ?? items.length

    return (
        <DetailWorkspaceSection
            width={order ? "form" : "full"}
            title="履约异常与售后处理"
            badge={
                <div className="inline-flex items-center gap-1">
                    {items.length > 0 ? (
                        <span className="num rounded-md bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                            {totalCount}
                        </span>
                    ) : null}
                    <DetailHint
                        id="sales-return-cases-rule-hint"
                        label="履约异常与售后处理规则"
                    >
                        短少、拒收、退货与服务不通过独立建单；补发完成后自动唤醒客户验收，退回公司仓由仓储验收合格后重新入库。
                    </DetailHint>
                </div>
            }
            actions={
                order && canCreate && order.nature === "physical_service" ? (
                    <Button
                        id="sales-return-cases-open-create"
                        type="button"
                        size="sm"
                        onClick={() => setCreateOpen(true)}
                    >
                        <PlusIcon data-icon="inline-start" aria-hidden="true" />
                        登记履约异常 / 售后
                    </Button>
                ) : undefined
            }
        >
            {query.isPending ? (
                <p className="text-xs text-muted-foreground">
                    正在加载售后处理单…
                </p>
            ) : query.isError ? (
                <BusinessFailureState
                    title="售后处理单加载失败"
                    error={query.error}
                    action={
                        <Button
                            id="sales-return-cases-retry"
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => void query.refetch()}
                        >
                            重试
                        </Button>
                    }
                />
            ) : items.length === 0 ? (
                <BusinessEmptyState
                    kind="no-data"
                    title="暂无履约异常或售后处理单"
                    description={
                        order
                            ? "如客户反馈短少、拒收、破损退货或服务不通过，可在此登记处理单。"
                            : "当前筛选条件下没有待处理或历史售后单。"
                    }
                />
            ) : (
                <ul className="divide-y divide-border/75 border-y border-border/75">
                    {items.map((row) => (
                        <SalesReturnCaseItem
                            key={row.id}
                            row={row}
                            lineMeta={lineMeta}
                            showOrderLink={showOrderLink}
                            canReship={canReship}
                            canInspect={canInspect}
                            canComplete={canComplete}
                            canVoid={canVoid}
                            onInspect={setInspectTarget}
                            onReship={setReshipTarget}
                            onComplete={setCompleteTarget}
                            onVoid={setVoidTarget}
                        />
                    ))}
                </ul>
            )}

            {order ? (
                <SalesReturnCaseCreateDialog
                    open={createOpen}
                    onOpenChange={setCreateOpen}
                    order={order}
                    onCreated={(created) =>
                        toast.add({
                            type: "success",
                            title: "已登记售后处理单",
                            description: `单号 ${created.returnNo}`,
                        })
                    }
                />
            ) : null}

            <SalesReturnReshipDialog
                target={reshipTarget}
                lineLabels={lineLabels}
                onClose={() => setReshipTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "补发 / 重做已登记",
                        description: `${updated.returnNo} 已唤醒销售客户验收待办。`,
                    })
                }
            />

            <SalesReturnWarehouseInspectDialog
                target={inspectTarget}
                lineLabels={lineLabels}
                onClose={() => setInspectTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "仓储退货验收已完成",
                        description: `${updated.returnNo} 已完成退货验收与入库登记。`,
                    })
                }
            />

            <SalesReturnCompleteDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已结案",
                        description: `单号 ${updated.returnNo}`,
                    })
                }
            />

            <SalesReturnVoidDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已作废",
                        description: updated.returnNo,
                    })
                }
            />
        </DetailWorkspaceSection>
    )
}

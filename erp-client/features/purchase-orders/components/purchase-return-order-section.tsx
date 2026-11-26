"use client"

import { useEffect, useMemo, useState, type FormEvent } from "react"
import Link from "next/link"
import { useQuery } from "@tanstack/react-query"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailWorkspaceSection,
    detailWorkspaceStyles,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { RequiredMark } from "@/components/ui/required-mark"
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import {
    useCreatePurchaseReturnOrderMutation,
    useOutboundPurchaseReturnOrderMutation,
    usePurchaseReturnOrdersQuery,
    usePurchaseReturnOrdersQueueQuery,
} from "@/features/purchase-orders/hooks/use-purchase-return-orders-query"
import type {
    PurchaseOrderCenterView,
    PurchaseReturnOrderRow,
} from "@/features/purchase-orders/types"
import { listWorkItems } from "@/features/work-items/api"
import { workItemKeys } from "@/features/work-items/queries"
import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import {
    compactFixed,
    compareDecimal,
    parseDecimal,
    sumFixed,
} from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { PurchaseOrderDetailSection as DetailRecordSection } from "./purchase-order-detail-section"

function summarizeReturnQuantity(row: PurchaseReturnOrderRow): string {
    if (row.lines.length === 0) return "0"
    try {
        return compactFixed(
            sumFixed(
                row.lines.map((line) => line.returnQuantity),
                { maxScale: 6, outputScale: 6 },
            ),
        )
    } catch {
        return String(row.lines.length)
    }
}

function canExecuteOutbound(row: PurchaseReturnOrderRow): boolean {
    return (
        row.returnMode === "company_warehouse_to_supplier" &&
        (row.status === "pending_execution" || row.status === "draft")
    )
}

function CreatePurchaseReturnOrderDialog({
    open,
    order,
    onClose,
    onSucceeded,
}: {
    open: boolean
    order: PurchaseOrderCenterView
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useCreatePurchaseReturnOrderMutation()
    const eligibleLines = useMemo(
        () =>
            order.currentContent.lines.filter(
                (line) =>
                    line.lineType === "ITEM_SERVICE" &&
                    Boolean(line.skuId) &&
                    Boolean(line.quantity),
            ),
        [order.currentContent.lines],
    )

    const [warehouseId, setWarehouseId] = useState(
        order.header.targetWarehouseId ?? "",
    )
    const [salesReturnCaseId, setSalesReturnCaseId] = useState("")
    const [quantities, setQuantities] = useState<Record<string, string>>({})
    const [errorMessage, setErrorMessage] = useState<string | null>(null)

    useEffect(() => {
        if (!open) return
        setWarehouseId(order.header.targetWarehouseId ?? "")
        setSalesReturnCaseId("")
        const initial: Record<string, string> = {}
        for (const line of eligibleLines) {
            initial[line.lineId] = ""
        }
        setQuantities(initial)
        setErrorMessage(null)
    }, [open, order.header.targetWarehouseId, eligibleLines])

    const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault()
        setErrorMessage(null)

        if (!warehouseId.trim()) {
            setErrorMessage("请选择退货出库的公司仓库。")
            return
        }

        const linesToSubmit: Array<{
            purchaseOrderRevisionLineId: string
            returnQuantity: string
            warehouseId: string
        }> = []

        for (const line of eligibleLines) {
            const raw = (quantities[line.lineId] ?? "").trim()
            if (!raw) continue
            try {
                parseDecimal(raw, { maxScale: 6 })
            } catch {
                setErrorMessage(`「${line.itemName}」的退货数量格式不正确。`)
                return
            }
            if (compareDecimal(raw, "0", 6) <= 0) {
                setErrorMessage(`「${line.itemName}」的退货数量必须大于 0。`)
                return
            }
            if (line.quantity && compareDecimal(raw, line.quantity, 6) > 0) {
                setErrorMessage(
                    `「${line.itemName}」的退货数量不能超过原采购数量（${compactFixed(line.quantity)}）。`,
                )
                return
            }
            linesToSubmit.push({
                purchaseOrderRevisionLineId: line.lineId,
                returnQuantity: raw,
                warehouseId: warehouseId.trim(),
            })
        }

        if (linesToSubmit.length === 0) {
            setErrorMessage("请至少为一条商品明细填写大于 0 的退货数量。")
            return
        }

        try {
            const created = await mutation.mutateAsync({
                purchaseOrderId: order.identity.purchaseOrderId,
                salesReturnCaseId: salesReturnCaseId.trim() || undefined,
                returnMode: "company_warehouse_to_supplier",
                lines: linesToSubmit,
            })
            onSucceeded?.(created)
            onClose()
        } catch (error) {
            setErrorMessage(getErrorMessage(error))
        }
    }

    const busy = mutation.isPending

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (!next && !busy) onClose()
            }}
        >
            <DialogContent size="lg" scroll="body">
                <DialogHeader>
                    <DialogTitle>新建公司仓退供应商单</DialogTitle>
                    <DialogDescription>
                        采购单 {order.identity.purchaseNo ?? "当前采购单"} ·
                        提交后自动进入「待执行」，由仓储执行退货出库并扣减仓库可用库存。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-return-create-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <Field>
                            <FieldLabel htmlFor="purchase-return-create-warehouse">
                                退货出库仓库
                                <RequiredMark />
                            </FieldLabel>
                            <WarehouseSearchCombobox
                                id="purchase-return-create-warehouse"
                                value={warehouseId}
                                onValueChange={(next) =>
                                    setWarehouseId(next ?? "")
                                }
                                disabled={busy}
                                placeholder="搜索并选择退货出库仓库"
                            />
                            <FieldDescription>
                                仓储执行退货出库时将从此仓库扣减对应商品可用库存。
                            </FieldDescription>
                        </Field>

                        <div className="space-y-2.5">
                            <p className="text-xs font-medium text-foreground">
                                退货商品明细（留空表示本行不退）
                            </p>
                            {eligibleLines.map((line) => {
                                const seg = toAutomationIdSegment(line.lineId)
                                const unitLabel =
                                    line.unitName || line.unit || ""
                                return (
                                    <div
                                        key={line.lineId}
                                        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-card p-3"
                                    >
                                        <div className="min-w-0 flex-1 space-y-0.5">
                                            <p className="truncate text-body-compact font-medium text-foreground">
                                                {line.itemName}
                                            </p>
                                            <p className="num text-xs text-muted-foreground">
                                                采购数量{" "}
                                                {line.quantity
                                                    ? compactFixed(
                                                          line.quantity,
                                                      )
                                                    : "—"}
                                                {unitLabel
                                                    ? ` ${unitLabel}`
                                                    : ""}
                                                {line.itemSku
                                                    ? ` · ${line.itemSku}`
                                                    : ""}
                                            </p>
                                        </div>
                                        <div className="w-36 shrink-0">
                                            <Input
                                                id={`purchase-return-create-qty-${seg}`}
                                                aria-label={`${line.itemName}退货数量`}
                                                value={
                                                    quantities[line.lineId] ??
                                                    ""
                                                }
                                                disabled={busy}
                                                placeholder="退货数量"
                                                inputMode="decimal"
                                                onChange={(event) =>
                                                    setQuantities((prev) => ({
                                                        ...prev,
                                                        [line.lineId]:
                                                            event.target.value,
                                                    }))
                                                }
                                            />
                                        </div>
                                    </div>
                                )
                            })}
                        </div>

                        <Field>
                            <FieldLabel htmlFor="purchase-return-create-sales-case">
                                关联销售售后单编号（选填）
                            </FieldLabel>
                            <Input
                                id="purchase-return-create-sales-case"
                                value={salesReturnCaseId}
                                disabled={busy}
                                placeholder="如由客户退货引发，可填入关联销售售后单 ID"
                                onChange={(event) =>
                                    setSalesReturnCaseId(event.target.value)
                                }
                            />
                        </Field>

                        {errorMessage ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>创建失败</AlertTitle>
                                <AlertDescription>
                                    {errorMessage}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="purchase-return-create-cancel"
                            type="button"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="purchase-return-create-submit"
                            type="submit"
                            loading={busy}
                        >
                            确认创建
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

function OutboundPurchaseReturnOrderDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useOutboundPurchaseReturnOrderMutation()
    const [note, setNote] = useState("")
    const [errorMessage, setErrorMessage] = useState<string | null>(null)

    useEffect(() => {
        if (!target) return
        setNote("")
        setErrorMessage(null)
    }, [target])

    const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault()
        if (!target) return
        setErrorMessage(null)
        try {
            const updated = await mutation.mutateAsync({
                id: target.purchaseReturnOrderId,
                expectedVersion: target.version,
                note: note.trim() || undefined,
            })
            onSucceeded?.(updated)
            onClose()
        } catch (error) {
            setErrorMessage(getErrorMessage(error))
        }
    }

    const busy = mutation.isPending

    return (
        <Dialog
            open={target !== null}
            onOpenChange={(next) => {
                if (!next && !busy) onClose()
            }}
        >
            <DialogContent size="sm" scroll="body">
                <DialogHeader>
                    <DialogTitle>确认执行采购退货出库</DialogTitle>
                    <DialogDescription>
                        退货单 {target?.purchaseReturnNo ?? ""} · 共{" "}
                        {target?.lines.length ?? 0} 行，退货总数{" "}
                        {target ? summarizeReturnQuantity(target) : "0"}
                        。确认后将立即扣减仓库可用库存并写入采购退货出库流水，若仓库可用库存不足将拦截出库。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-return-outbound-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <Field>
                            <FieldLabel htmlFor="purchase-return-outbound-note">
                                出库备注（选填）
                            </FieldLabel>
                            <Input
                                id="purchase-return-outbound-note"
                                value={note}
                                disabled={busy}
                                placeholder="如：物流单号、供应商自提经办人等"
                                onChange={(event) =>
                                    setNote(event.target.value)
                                }
                            />
                        </Field>

                        {errorMessage ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>退货出库失败</AlertTitle>
                                <AlertDescription>
                                    {errorMessage}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="purchase-return-outbound-cancel"
                            type="button"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="purchase-return-outbound-submit"
                            type="submit"
                            loading={busy}
                        >
                            确认退货出库
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

/**
 * 采购退货列表。PurchaseReturnOrder 为 NO_APPROVAL，
 * 只展示退货事实、执行分工态与仓储退货出库动作，不接入通用审批区。
 * PENDING_EXECUTION 渲染为「待执行」，不得当作审批复核。
 */
export function PurchaseReturnOrderSection({
    returns,
    canOutbound = false,
    showPurchaseOrderLink = false,
    onOutbound,
}: {
    returns: readonly PurchaseReturnOrderRow[]
    canOutbound?: boolean
    showPurchaseOrderLink?: boolean
    onOutbound?: (row: PurchaseReturnOrderRow) => void
}) {
    if (returns.length === 0) {
        return (
            <BusinessEmptyState
                kind="no-data"
                title="暂无采购退货单"
                description="公司仓退供应商或客户直退供应商记录会汇总在此。"
            />
        )
    }

    return (
        <ul className="divide-y divide-border/60 border-y border-border/60">
            {returns.map((row) => {
                const seg = toAutomationIdSegment(row.purchaseReturnOrderId)
                const totalQty = summarizeReturnQuantity(row)
                const showOutbound = canOutbound && canExecuteOutbound(row)
                return (
                    <li
                        key={row.purchaseReturnOrderId}
                        className="flex flex-wrap items-center justify-between gap-3 py-3 text-body-compact"
                    >
                        <div className="min-w-0 space-y-0.5">
                            <div className="flex flex-wrap items-center gap-2">
                                <span className="num font-medium text-foreground">
                                    {row.purchaseReturnNo}
                                </span>
                                {row.returnModeLabel ? (
                                    <span className="text-xs text-muted-foreground">
                                        · {row.returnModeLabel}
                                    </span>
                                ) : null}
                                {showPurchaseOrderLink ? (
                                    <Link
                                        id={`purchase-return-order-link-${seg}`}
                                        href={`/procurement/orders/${row.purchaseOrderId}`}
                                        className="text-xs text-primary underline-offset-2 hover:underline"
                                    >
                                        查看原采购单
                                    </Link>
                                ) : null}
                            </div>
                            <p className="num text-xs text-muted-foreground">
                                共 {row.lines.length} 条明细 · 退货数量{" "}
                                {totalQty}
                                {row.createdAt
                                    ? ` · 创建于 ${formatDateTime(row.createdAt, "default")}`
                                    : ""}
                            </p>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <BusinessStatusBadge
                                context="list"
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                            {showOutbound ? (
                                <Button
                                    id={`purchase-return-outbound-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => onOutbound?.(row)}
                                >
                                    执行退货出库
                                </Button>
                            ) : null}
                        </div>
                    </li>
                )
            })}
        </ul>
    )
}

/**
 * 采购单详情的关联采购退货。按原采购单查询，
 * 支持发起公司仓退供应商单与仓储执行退货出库；不嵌入通用审批区。
 */
export function PurchaseReturnOrderRelatedSection({
    purchaseOrderId,
    order,
}: {
    purchaseOrderId: string
    order?: PurchaseOrderCenterView
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "purchase_return_order:list")
    const canCreate = hasPermission(permissions, "purchase_return_order:create")
    const canOutbound = hasPermission(
        permissions,
        "purchase_return_order:outbound",
    )

    const directReturnParams = {
        scope: "mine",
        purchaseOrderIds: purchaseOrderId,
        workItemType: "PURCHASE_DIRECT_RETURN",
        timezone: "Asia/Shanghai",
        pageSize: 10,
    } as const
    const directTasks = useQuery({
        queryKey: workItemKeys.list(directReturnParams),
        queryFn: () => listWorkItems(directReturnParams),
        enabled:
            Boolean(order?.pendingDirectReturnNumbers?.length) &&
            hasPermission(permissions, "work_item:list"),
    })
    const query = usePurchaseReturnOrdersQuery(purchaseOrderId, canList)
    const [createOpen, setCreateOpen] = useState(false)
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)

    const canCreateForOrder = Boolean(
        order &&
        canCreate &&
        order.currentContent.source === "REVISION" &&
        (order.identity.status === "EFFECTIVE" ||
            order.identity.status === "PARTIAL" ||
            order.identity.status === "COMPLETED") &&
        order.currentContent.lines.some(
            (line) =>
                line.lineType === "ITEM_SERVICE" &&
                Boolean(line.skuId) &&
                Boolean(line.quantity),
        ),
    )

    return (
        <DetailRecordSection
            width="form"
            title="采购退货"
            count={canList ? query.data?.length : undefined}
            description="公司仓退供应商单由采购建立并进入待执行，仓储执行出库后扣减可用库存。"
            action={
                canCreateForOrder ? (
                    <Button
                        id="purchase-return-create-open"
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setCreateOpen(true)}
                    >
                        新建公司仓退供应商单
                    </Button>
                ) : undefined
            }
        >
            {order?.pendingDirectReturnNumbers?.length ? (
                <div className="space-y-2 border-y border-border/60 py-2">
                    <BusinessStatusBadge
                        context="list"
                        label="待核实供应商收货"
                        tone="warning"
                    />
                    <ul className="space-y-1">
                        {order.pendingDirectReturnNumbers.map((number) => (
                            <li key={number} className="num text-body-compact">
                                {number}
                            </li>
                        ))}
                    </ul>
                    {directTasks.data?.items.length ? (
                        <div className="flex flex-wrap gap-2">
                            {directTasks.data.items.map((task) => (
                                <Button
                                    key={task.id}
                                    id={`purchase-direct-return-task-${toAutomationIdSegment(task.id)}`}
                                    size="sm"
                                    variant="outline"
                                    render={
                                        <Link
                                            href={buildWorkspaceDetailHref(
                                                "tasks",
                                                task.id,
                                            )}
                                        />
                                    }
                                >
                                    {task.impact_summary || "核实供应商收货"}
                                </Button>
                            ))}
                        </div>
                    ) : null}
                </div>
            ) : null}
            {canList && query.isPending ? (
                <p className="text-xs text-muted-foreground">
                    正在加载采购退货…
                </p>
            ) : null}
            {canList && query.isError ? (
                <BusinessFailureState
                    title="采购退货暂无法加载"
                    error={query.error}
                    action={
                        <Button
                            id="procurement-orders-detail-returns-retry"
                            type="button"
                            variant="ghost"
                            size="sm"
                            className={detailWorkspaceStyles.subtleButton}
                            onClick={() => void query.refetch()}
                        >
                            重新加载
                        </Button>
                    }
                />
            ) : null}
            {canList && query.isSuccess ? (
                <PurchaseReturnOrderSection
                    returns={query.data}
                    canOutbound={canOutbound}
                    onOutbound={setOutboundTarget}
                />
            ) : null}

            {order ? (
                <CreatePurchaseReturnOrderDialog
                    open={createOpen}
                    order={order}
                    onClose={() => setCreateOpen(false)}
                    onSucceeded={(row) =>
                        toast.add({
                            type: "success",
                            title: "已创建采购退货单",
                            description: `${row.purchaseReturnNo}（${row.statusLabel}）`,
                        })
                    }
                />
            ) : null}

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
        </DetailRecordSection>
    )
}

/** 全局采购退货出库队列（用于售后与异常工作台）。 */
export function PurchaseReturnOrdersQueueSection({
    statusFilter,
    purchaseReturnNoSearch,
}: {
    statusFilter?: string
    purchaseReturnNoSearch?: string
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "purchase_return_order:list")
    const canOutbound = hasPermission(
        permissions,
        "purchase_return_order:outbound",
    )

    const query = usePurchaseReturnOrdersQueueQuery(
        {
            status: statusFilter || undefined,
            purchaseReturnNo: purchaseReturnNoSearch || undefined,
        },
        canList,
    )
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)

    if (!canList) {
        return (
            <DetailWorkspaceSection width="full" title="采购退货出库队列">
                <p className="text-xs text-muted-foreground">
                    当前账号没有查看采购退货单的权限。
                </p>
            </DetailWorkspaceSection>
        )
    }

    const rows = query.data?.rows ?? []

    return (
        <DetailWorkspaceSection
            width="full"
            title="采购退货出库队列"
            badge={
                rows.length > 0 ? (
                    <span className="num text-xs text-muted-foreground">
                        共 {query.data?.total ?? rows.length} 单
                    </span>
                ) : undefined
            }
            subtitle="集中查看待执行的公司仓退供应商单；仓储确认出库后实时扣减仓库可用库存并登记退货出库流水。"
        >
            {query.isPending ? (
                <p className="text-xs text-muted-foreground">
                    正在加载采购退货队列…
                </p>
            ) : null}
            {query.isError ? (
                <BusinessFailureState
                    title="采购退货队列暂无法加载"
                    error={query.error}
                    action={
                        <Button
                            id="purchase-return-queue-retry"
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => void query.refetch()}
                        >
                            重新加载
                        </Button>
                    }
                />
            ) : null}
            {query.isSuccess ? (
                <PurchaseReturnOrderSection
                    returns={rows}
                    canOutbound={canOutbound}
                    showPurchaseOrderLink
                    onOutbound={setOutboundTarget}
                />
            ) : null}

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
        </DetailWorkspaceSection>
    )
}

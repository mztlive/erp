"use client"

import { useState } from "react"
import Link from "next/link"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"

import { DetailInlineTable } from "@/components/business"
import { MoneyValue, QuantityValue } from "@/components/business/values"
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
import { useAccountProfileQuery } from "@/features/auth/queries"
import { compareDecimal } from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { cn } from "@/lib/utils"
import type { PurchaseOrderCenterView } from "../types"
import { sourceReturnProgress } from "../lib/source-return-progress"
import { purchaseOrderSectionHref } from "../pages/purchase-order-detail-helpers"
import { PurchaseDirectReturnDialog } from "./purchase-direct-return-dialog"
import { ReturnSettlementDialog } from "./return-settlement-dialog"

/** 只展示当前采购动作或阻碍；后续步骤不提前占用作业面。 */
export function PurchaseSourceReturnPanel({
    order,
    disabled = false,
    showAction = true,
    embedded = false,
}: {
    order: PurchaseOrderCenterView
    disabled?: boolean
    showAction?: boolean
    embedded?: boolean
}) {
    const progress = sourceReturnProgress(order)
    const { plan, physicalPending, refundPending, invoicePending } = progress
    const { names } = useProductUnitNames(
        [],
        Boolean(plan && progress.blocksChange),
    )
    if (!plan || !progress.blocksChange) return null
    const units = new Map(
        order.currentContent.lines.map((line) => [line.lineId, line.unitName]),
    )
    const lines = plan.lines.filter(
        (line) => compareDecimal(line.required_return, "0", 6) > 0,
    )
    const canRegister = lines.some(
        (line) => compareDecimal(line.max_direct_return, "0", 6) > 0,
    )

    return (
        <section
            className={cn(
                "space-y-3 bg-card",
                !embedded && "border-b border-border/60 pb-5",
            )}
            aria-label="当前处理事项"
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-body-compact font-semibold text-foreground">
                    {physicalPending
                        ? "当前需要你处理：核实退货收货结果"
                        : !progress.decisionCurrent
                          ? "确认退货款处理方式"
                          : "财务处理中"}
                </h3>
                <StatusBadge
                    label={
                        physicalPending
                            ? "待核实收货"
                            : !progress.decisionCurrent
                              ? "待定款项方案"
                              : "财务办理中"
                    }
                    tone={
                        physicalPending || !progress.decisionCurrent
                            ? "warning"
                            : "info"
                    }
                />
            </div>
            {physicalPending ? (
                <>
                    <p className="text-body-compact text-muted-foreground">
                        {canRegister
                            ? "请与销售及供应商核实客户退回商品的接收结果，再登记供应商实际收到的数量和收货凭据。"
                            : "请核对商品原发货来源，并按对应退货流程办理。当前没有可在此登记的供应商直发数量。"}
                    </p>
                    <DetailInlineTable frame="scroll">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>商品</TableHead>
                                    <TableHead data-align="end">
                                        本采购当前数量
                                    </TableHead>
                                    <TableHead data-align="end">
                                        调整后目标数量
                                    </TableHead>
                                    <TableHead data-align="end">
                                        已登记退回
                                    </TableHead>
                                    <TableHead data-align="end">
                                        尚待确认退回
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {lines.map((line) => {
                                    const unit =
                                        units.get(line.purchase_line_id) ??
                                        names.get(line.unit.trim())
                                    return (
                                        <TableRow key={line.purchase_line_id}>
                                            <TableCell className="text-body-compact font-medium">
                                                {line.item_name}
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-body-compact"
                                            >
                                                <QuantityValue
                                                    value={
                                                        line.purchased_quantity
                                                    }
                                                    unit={unit}
                                                />
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-body-compact"
                                            >
                                                <QuantityValue
                                                    value={line.target_quantity}
                                                    unit={unit}
                                                />
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-body-compact text-muted-foreground"
                                            >
                                                <QuantityValue
                                                    value={
                                                        line.returned_quantity
                                                    }
                                                    unit={unit}
                                                />
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-body-compact font-medium text-warning-soft-foreground"
                                            >
                                                <QuantityValue
                                                    value={line.required_return}
                                                    unit={unit}
                                                />
                                            </TableCell>
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </DetailInlineTable>
                    {canRegister ? (
                        <div className="space-y-1 text-xs text-muted-foreground">
                            <p>
                                供应商尚未收到退货时，暂不登记，本待办继续保留。支持分批登记，按本次实际收到的数量填写。
                            </p>
                            <p>
                                本次登记仅记录退货收货结果，不会直接修改采购数量或结束待办。登记后请按更新后的当前事项继续处理。
                            </p>
                        </div>
                    ) : null}
                    {showAction ? (
                        <div className="pt-1">
                            <PurchaseSourceReturnAction
                                order={order}
                                disabled={disabled}
                            />
                        </div>
                    ) : null}
                </>
            ) : (
                <>
                    {!order.currentContent.costMasked ? (
                        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-body-compact">
                            {refundPending ? (
                                <>
                                    <dt className="text-muted-foreground">
                                        待处理款项差额
                                    </dt>
                                    <dd className="num">
                                        <MoneyValue value={progress.refund} />
                                    </dd>
                                </>
                            ) : null}
                            {invoicePending ? (
                                <>
                                    <dt className="text-muted-foreground">
                                        预计需冲减进项票额
                                    </dt>
                                    <dd className="num">
                                        <MoneyValue
                                            value={progress.redInvoice}
                                        />
                                    </dd>
                                </>
                            ) : null}
                        </dl>
                    ) : null}
                    {progress.decisionCurrent ? (
                        <div className="space-y-3 text-body-compact">
                            {(plan.finance_tasks ?? []).length > 0 ? (
                                <ul className="divide-y divide-border/60 border-y border-border/60">
                                    {(plan.finance_tasks ?? []).map((task) => (
                                        <li
                                            key={task.work_item_id}
                                            className="flex flex-wrap items-center justify-between gap-2 py-2"
                                        >
                                            <span>
                                                {task.kind ===
                                                "PURCHASE_RETURN_REFUND"
                                                    ? "退货款处理"
                                                    : "进项红票"}
                                            </span>
                                            <span className="flex items-center gap-2 text-xs text-muted-foreground">
                                                <span>{task.owner_name}</span>
                                                <StatusBadge
                                                    label="办理中"
                                                    tone="info"
                                                />
                                            </span>
                                        </li>
                                    ))}
                                </ul>
                            ) : null}
                            {(plan.settlements ?? []).length > 0 ? (
                                <DetailInlineTable frame="scroll">
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>处理方式</TableHead>
                                                <TableHead data-align="end">
                                                    金额
                                                </TableHead>
                                                <TableHead data-align="end">
                                                    状态
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {(plan.settlements ?? []).map(
                                                (record) => (
                                                    <TableRow key={record.id}>
                                                        <TableCell className="text-body-compact">
                                                            {record.method ===
                                                            "SUPPLIER_CREDIT"
                                                                ? "留抵"
                                                                : "退款"}
                                                        </TableCell>
                                                        <TableCell
                                                            data-align="end"
                                                            className="num text-body-compact"
                                                        >
                                                            <MoneyValue
                                                                value={
                                                                    record.amount
                                                                }
                                                            />
                                                        </TableCell>
                                                        <TableCell data-align="end">
                                                            <StatusBadge
                                                                label={
                                                                    record.status ===
                                                                    "posted"
                                                                        ? "已入账"
                                                                        : "审批中"
                                                                }
                                                                tone={
                                                                    record.status ===
                                                                    "posted"
                                                                        ? "success"
                                                                        : "info"
                                                                }
                                                            />
                                                        </TableCell>
                                                    </TableRow>
                                                ),
                                            )}
                                        </TableBody>
                                    </Table>
                                </DetailInlineTable>
                            ) : null}
                        </div>
                    ) : (
                        <p className="text-xs text-muted-foreground">
                            请先与供应商确定退款或留抵及金额，再交给财务。
                        </p>
                    )}
                    {showAction ? (
                        <div className="pt-1">
                            <PurchaseSourceReturnAction
                                order={order}
                                disabled={disabled}
                            />
                        </div>
                    ) : null}
                </>
            )}
        </section>
    )
}

/** 工作台动作放入固定底栏；详情页复用同一登记入口。 */
export function PurchaseSourceReturnAction({
    order,
    disabled = false,
}: {
    order: PurchaseOrderCenterView
    disabled?: boolean
}) {
    const [open, setOpen] = useState(false)
    const profile = useAccountProfileQuery()
    const { plan, physicalPending, refund, blocksChange } =
        sourceReturnProgress(order)
    if (!plan || !blocksChange) return null
    const awaitingApproval =
        plan.settlements?.some((record) => record.status === "in_approval") ??
        false
    if (!physicalPending && awaitingApproval)
        return (
            <span className="text-xs text-muted-foreground">
                款项审批中；如需变更方案，请先联系财务经办人撤回。
            </span>
        )
    const canRegister = plan.lines.some(
        (line) => compareDecimal(line.max_direct_return, "0", 6) > 0,
    )
    if (physicalPending && !canRegister) return null
    const canReturn = hasPermission(
        profile.data?.permissions,
        "purchase_return_order:create",
    )
    if (profile.isPending) return null
    if (!canReturn)
        return (
            <span className="text-xs text-muted-foreground">
                由具备采购退货权限的经办人登记。
            </span>
        )
    if (physicalPending && order.pendingDirectReturnNumbers?.length) {
        return (
            <Button
                id="purchase-source-open-return-work"
                size="sm"
                render={
                    <Link
                        href={purchaseOrderSectionHref(
                            order.identity.purchaseOrderId,
                            "returns",
                        )}
                    />
                }
            >
                查看采购退货待办
            </Button>
        )
    }
    return (
        <>
            <Button
                id="purchase-source-register-return"
                size="sm"
                disabled={disabled}
                onClick={() => setOpen(true)}
            >
                {physicalPending
                    ? "登记供应商收到的退货"
                    : plan.settlement_decision
                      ? "调整剩余款项方案"
                      : "确认款项处理方式"}
            </Button>
            {open && !physicalPending ? (
                <ReturnSettlementDialog
                    purchaseOrderId={order.identity.purchaseOrderId}
                    plan={plan}
                    excess={refund}
                    onClose={() => setOpen(false)}
                />
            ) : open ? (
                <PurchaseDirectReturnDialog
                    purchaseOrderId={order.identity.purchaseOrderId}
                    version={order.identity.lockVersion}
                    plan={plan}
                    unitNamesByLine={
                        new Map(
                            order.currentContent.lines.map((line) => [
                                line.lineId,
                                line.unitName,
                            ]),
                        )
                    }
                    onClose={() => setOpen(false)}
                />
            ) : null}
        </>
    )
}

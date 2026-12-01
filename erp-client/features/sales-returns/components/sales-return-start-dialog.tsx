"use client"

import { useRef, useState } from "react"

import { BusinessFailureState } from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { LoadingButton } from "@/components/ui/loading-button"
import { toast } from "@/components/ui/toast"
import { SalesOrderSearchCombobox } from "@/features/entity-selectors/components/sales-order-search-combobox"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import { SalesReturnCaseCreateDialog } from "@/features/sales-orders/components/sales-return-case-create-dialog"
import { useSalesReturnSourceOrderQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { canCreateSalesReturnForOrder } from "@/features/sales-orders/lib/sales-order-detail-permissions"

const ORDER_PICKER_ID = "returns-workbench-create-order"

export function SalesReturnStartDialog({
    open,
    onOpenChange,
    triggerId,
    canSubmit,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    triggerId: string
    canSubmit: boolean
}) {
    const pendingOrder = useRef<SalesOrderDetailView | null>(null)
    const [create, setCreate] = useState<{
        order: SalesOrderDetailView
        open: boolean
    } | null>(null)
    const returnFocus = () => document.getElementById(triggerId)

    return (
        <>
            <Dialog
                open={open}
                onOpenChange={onOpenChange}
                onOpenChangeComplete={(nextOpen) => {
                    if (nextOpen || !pendingOrder.current) return
                    setCreate({ order: pendingOrder.current, open: true })
                    pendingOrder.current = null
                }}
            >
                <DialogContent
                    closeButtonId="returns-workbench-create-select-close"
                    finalFocus={returnFocus}
                >
                    <SelectSalesOrder
                        onCancel={() => onOpenChange(false)}
                        onContinue={(order) => {
                            pendingOrder.current = order
                            onOpenChange(false)
                        }}
                    />
                </DialogContent>
            </Dialog>
            {create ? (
                <SalesReturnCaseCreateDialog
                    key={create.order.id}
                    open={create.open}
                    onOpenChange={(nextOpen) =>
                        setCreate({ order: create.order, open: nextOpen })
                    }
                    order={create.order}
                    canSubmit={canSubmit}
                    showSalesOrder
                    finalFocus={returnFocus}
                    onCreated={(row) =>
                        toast.add({
                            type: "success",
                            title: "已登记履约异常 / 售后处理单",
                            description: `处理单号 ${row.returnNo}（${row.resolutionModeLabel}）。`,
                        })
                    }
                    // SalesReturnCaseCreateDialog 内部已弹出拆单汇总 toast 并切入多单结果视图，这里不再重复弹 toast
                    onBatchCreated={() => undefined}
                />
            ) : null}
        </>
    )
}

function SelectSalesOrder({
    onCancel,
    onContinue,
}: {
    onCancel: () => void
    onContinue: (order: SalesOrderDetailView) => void
}) {
    const [orderId, setOrderId] = useState("")
    const orderQuery = useSalesReturnSourceOrderQuery(orderId)
    const order = orderQuery.data
    const eligible = order && canCreateSalesReturnForOrder(order)
    const loading = Boolean(orderId && orderQuery.isFetching)

    return (
        <>
            <DialogHeader>
                <DialogTitle>选择售后的销售单</DialogTitle>
                <DialogDescription>
                    请选择已生效的实物与服务销售单，再选择原交付批次并填写售后信息。
                </DialogDescription>
            </DialogHeader>
            <Field>
                <FieldLabel htmlFor={ORDER_PICKER_ID}>销售单</FieldLabel>
                <SalesOrderSearchCombobox
                    id={ORDER_PICKER_ID}
                    effectiveGoodsServiceOnly
                    value={orderId}
                    onValueChange={(id) => setOrderId(id ?? "")}
                    emptyLabel="没有符合条件的已生效销售单"
                />
                {!loading && !orderQuery.isError && orderId && !eligible ? (
                    <FieldDescription>
                        该销售单当前无法发起售后，请选择其他销售单。
                    </FieldDescription>
                ) : null}
            </Field>
            {orderQuery.isError ? (
                <BusinessFailureState
                    idPrefix="returns-workbench-create-order-detail"
                    title="销售单详情读取失败"
                    error={orderQuery.error}
                    onRetry={() => void orderQuery.refetch()}
                />
            ) : null}
            <DialogFooter>
                <Button
                    id="returns-workbench-create-select-cancel"
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={onCancel}
                >
                    取消
                </Button>
                <LoadingButton
                    id="returns-workbench-create-select-continue"
                    type="button"
                    size="sm"
                    loading={loading}
                    disabled={!eligible || orderQuery.isError}
                    onClick={() => {
                        if (order && eligible) onContinue(order)
                    }}
                >
                    继续
                </LoadingButton>
            </DialogFooter>
        </>
    )
}

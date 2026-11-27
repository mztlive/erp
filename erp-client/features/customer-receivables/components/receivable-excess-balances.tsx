"use client"

import Link from "next/link"

import { MoneyValue } from "@/components/business"
import {
    PreviewFact,
    PreviewSection,
} from "@/components/business/financial-preview"
import { Button } from "@/components/ui/button"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { compareDecimal } from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { scopeText } from "@/lib/ui-text"

export function ReceivableExcessBalances({
    idPrefix,
    salesOrderId,
    overSettledTotal,
    overInvoicedTotal,
    permissionLimited = false,
}: {
    idPrefix: string
    salesOrderId: string
    overSettledTotal: string | null
    overInvoicedTotal: string | null
    permissionLimited?: boolean
}) {
    const profile = useAccountProfileQuery()
    const granted = profile.isSuccess ? profile.data.permissions : undefined
    const canOpenTasks = hasPermission(granted, "work_item:list")
    const canFilterByOrder = hasPermission(granted, "sales_order:list")
    const taskHref = (type: string) => {
        const params = new URLSearchParams({ type })
        if (canFilterByOrder) params.set("salesOrderIds", salesOrderId)
        return `/workspace/tasks?${params}`
    }

    const unavailableReason = permissionLimited
        ? scopeText.wholeRestricted
        : undefined
    const showRefundTask =
        canOpenTasks &&
        hasPermission(granted, "customer_receipt:list") &&
        hasPermission(granted, "customer_refund:submit") &&
        !permissionLimited &&
        overSettledTotal != null &&
        compareDecimal(overSettledTotal, "0", 2) > 0
    const showRedInvoiceTask =
        canOpenTasks &&
        hasPermission(granted, "invoice:list") &&
        hasPermission(granted, "invoice:reverse") &&
        !permissionLimited &&
        overInvoicedTotal != null &&
        compareDecimal(overInvoicedTotal, "0", 2) > 0

    return (
        <PreviewSection title="待处理款票">
            <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
                <PreviewFact label="超收待退（含税）">
                    <MoneyValue
                        value={overSettledTotal}
                        unavailableReason={unavailableReason}
                    />
                </PreviewFact>
                <PreviewFact label="超开待红票（含税）">
                    <MoneyValue
                        value={overInvoicedTotal}
                        unavailableReason={unavailableReason}
                    />
                </PreviewFact>
            </dl>
            {showRefundTask || showRedInvoiceTask ? (
                <div className="flex flex-wrap gap-2">
                    {showRefundTask ? (
                        <Button
                            id={`${idPrefix}-refund-task`}
                            size="sm"
                            variant="outline"
                            render={
                                <Link
                                    href={taskHref(
                                        "SALES_RETURN_CUSTOMER_REFUND",
                                    )}
                                />
                            }
                        >
                            办理退款待办
                        </Button>
                    ) : null}
                    {showRedInvoiceTask ? (
                        <Button
                            id={`${idPrefix}-red-invoice-task`}
                            size="sm"
                            variant="outline"
                            render={
                                <Link
                                    href={taskHref("SALES_RETURN_RED_INVOICE")}
                                />
                            }
                        >
                            办理红票待办
                        </Button>
                    ) : null}
                </div>
            ) : null}
        </PreviewSection>
    )
}

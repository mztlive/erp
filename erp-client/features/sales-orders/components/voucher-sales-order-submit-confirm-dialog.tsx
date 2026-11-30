"use client"

import type { DocumentApprovalView } from "@/features/approval-workflow/types"
import { SalesOrderSubmitConfirmDialog } from "@/features/sales-orders/components/sales-order-submit-confirm-dialog"
import type { SalesOrderSubmitSnapshot } from "@/features/sales-orders/components/sales-order-submit-confirm-summary"

/**
 * 卡券销售单提交确认：与实物单共用纸质预览与审批路线确认，说明文案按卡券审批路径。
 */
export function VoucherSalesOrderSubmitConfirmDialog({
    open,
    pending,
    snapshot,
    approval,
    resubmitting,
    onOpenChange,
    onConfirm,
}: {
    open: boolean
    pending: boolean
    snapshot: SalesOrderSubmitSnapshot
    approval?: DocumentApprovalView
    resubmitting?: boolean
    onOpenChange: (open: boolean) => void
    onConfirm: (resubmissionReason?: string) => void | Promise<void>
}) {
    return (
        <SalesOrderSubmitConfirmDialog
            open={open}
            pending={pending}
            snapshot={snapshot}
            approval={approval}
            documentType="voucher_sales_order"
            resubmitting={resubmitting}
            onOpenChange={onOpenChange}
            onConfirm={onConfirm}
        />
    )
}

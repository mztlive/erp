"use client"

import * as React from "react"
import { useQuery } from "@tanstack/react-query"

import { OptionCombobox, type ComboboxOption } from "@/components/business"
import { FinancialRequestDialog } from "@/components/business/financial-request-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import type { DocumentApprovalView } from "@/features/approval-workflow/types"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { CustomerRefundApprovalArea } from "@/features/customer-receivables/components/customer-refund-approval-area"
import { apiGet, type Page } from "@/lib/api"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"

type SalesReturnCaseOptionDto = {
    id: string
    return_no: string
    sales_order_id: string
    sales_order_no?: string | null
    customer_id?: string | null
    customer_name?: string | null
    status: string
}

/** Collect partial or full refund amount, optional linked sales return case, and reason. */
export function CustomerRefundRequestDialog({
    approval,
    customerId,
    salesOrderId,
    defaultSalesReturnCaseId,
    onSubmit,
    ...props
}: {
    open: boolean
    pending: boolean
    sourceLabel?: string
    amount?: string
    customerId?: string
    salesOrderId?: string
    defaultSalesReturnCaseId?: string
    approval?: DocumentApprovalView
    onOpenChange: (open: boolean) => void
    onSubmit: (
        reason: string,
        amount?: string,
        salesReturnCaseId?: string,
    ) => void | Promise<void>
}) {
    const profileQuery = useAccountProfileQuery()
    const canListReturnCases = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:list",
    )
    const [salesReturnCaseId, setSalesReturnCaseId] = React.useState(
        defaultSalesReturnCaseId ?? "",
    )
    const wasOpenRef = React.useRef(false)
    React.useEffect(() => {
        const opening = props.open && !wasOpenRef.current
        wasOpenRef.current = props.open
        if (opening) {
            setSalesReturnCaseId(defaultSalesReturnCaseId ?? "")
        }
    }, [props.open, defaultSalesReturnCaseId])

    const returnCasesQuery = useQuery({
        queryKey: [
            ...queryKeyRoots.salesReturnCases,
            "customer-refund-selector",
            salesOrderId ?? "",
            customerId ?? "",
        ],
        queryFn: () =>
            apiGet<Page<SalesReturnCaseOptionDto>>(
                "/admin/sales-return-cases",
                {
                    sales_order_id: salesOrderId || undefined,
                    page: 1,
                    page_size: 50,
                    sort_by: "created_at",
                    sort_dir: "desc",
                },
            ),
        enabled: props.open && canListReturnCases,
        staleTime: 30_000,
    })

    const returnCaseOptions = React.useMemo<ComboboxOption[]>(() => {
        const items = returnCasesQuery.data?.items ?? []
        return items
            .filter(
                (item) =>
                    item.status !== "voided" &&
                    (!customerId ||
                        !item.customer_id ||
                        item.customer_id === customerId),
            )
            .map((item) => {
                const detailParts = [
                    item.sales_order_no,
                    item.customer_name,
                ].filter(Boolean)
                return {
                    value: item.id,
                    label: detailParts.length
                        ? `${item.return_no} · ${detailParts.join(" · ")}`
                        : item.return_no,
                    keywords: [
                        item.return_no,
                        item.sales_order_no ?? "",
                        item.customer_name ?? "",
                    ]
                        .filter(Boolean)
                        .join(" "),
                }
            })
    }, [returnCasesQuery.data?.items, customerId])

    const extraContent =
        canListReturnCases || approval ? (
            <div className="space-y-4">
                {canListReturnCases ? (
                    <Field>
                        <FieldLabel htmlFor="customer-receivables-refund-request-sales-return-case">
                            关联销售售后单（选填）
                        </FieldLabel>
                        <OptionCombobox
                            id="customer-receivables-refund-request-sales-return-case"
                            options={returnCaseOptions}
                            value={salesReturnCaseId || null}
                            onValueChange={(next) =>
                                setSalesReturnCaseId(next ?? "")
                            }
                            disabled={props.pending}
                            loading={returnCasesQuery.isPending}
                            allowClear
                            placeholder="如由售后退货引发，可按售后单号选择"
                            emptyLabel="暂无可关联的销售售后单"
                        />
                        <FieldDescription>
                            关联销售售后单后，退款审批通过将同步回写该售后单的客户退款进度。
                        </FieldDescription>
                    </Field>
                ) : null}
                {approval ? (
                    <CustomerRefundApprovalArea
                        phase="draft"
                        approval={approval}
                    />
                ) : null}
            </div>
        ) : undefined

    return (
        <FinancialRequestDialog
            {...props}
            id="customer-receivables-refund-request"
            title="客户退款"
            description="按本次实际退款金额提交审批，支持部分退款；审批通过后原回款记录保留。"
            editableAmount
            amountLabel="本次退款金额"
            amountDescription="默认按原单可退金额上限填入，可修改为部分退款金额。"
            amountError="请填写大于零且不超过可退金额的数值，最多两位小数"
            submitLabel="提交退款审批"
            approvalContent={extraContent}
            onSubmit={(reason, submittedAmount) =>
                onSubmit(
                    reason,
                    submittedAmount,
                    salesReturnCaseId.trim() || undefined,
                )
            }
        />
    )
}

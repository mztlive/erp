"use client"

import { useRef, useState } from "react"
import Link from "next/link"
import { useMutation, useQueryClient } from "@tanstack/react-query"
import { z } from "zod"

import {
    BusinessFailureState,
    DetailWorkspaceSection,
    WorkspaceProcessingPane,
} from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import {
    confirmSalesDirectReturn,
    type ConfirmSalesDirectReturnInput,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { usePurchaseOrderCenterQuery } from "@/features/purchase-orders/hooks/queries"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { qtyWithUnit } from "@/features/sales-orders/lib/acceptance-model"
import { commandFailureDisposition } from "@/lib/api/command-recovery"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { queryKeyRoots } from "@/lib/query-key-roots"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

export function WorkspacePurchaseDirectReturnTask({
    item,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    onTaskCompleted?: (id: string) => void
}) {
    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(caseId)
    const purchase = usePurchaseOrderCenterQuery(item.businessObjectId)
    const client = useQueryClient()
    const mutation = useMutation({
        mutationFn: confirmSalesDirectReturn,
        meta: { suppressErrorToast: true },
    })
    const attempt = useRef<ConfirmSalesDirectReturnInput | null>(null)
    const submitting = useRef(false)
    const [error, setError] = useState<string>()
    const [unknown, setUnknown] = useState(false)
    const [confirmed, setConfirmed] = useState(false)
    const prefix = `workspace-direct-return-${toAutomationIdSegment(item.workItemId)}`
    const row = salesReturn.data
    const ready = Boolean(
        purchase.data &&
        row?.status === "pending_procurement" &&
        item.allowedActions.includes("PROCESS"),
    )
    const form = useAppForm({
        defaultValues: { receipt: "" },
        validators: {
            onChange: z.object({
                receipt: z
                    .string()
                    .trim()
                    .min(1, "请填写供应商收货凭据")
                    .max(500),
            }),
        },
        onSubmit: async ({ value }) => {
            if (submitting.current || confirmed || (!ready && !attempt.current))
                return
            submitting.current = true
            setError(undefined)
            const input = attempt.current ?? {
                taskId: item.workItemId,
                expectedTaskVersion: item.taskVersion,
                receiptReference: value.receipt.trim(),
                idempotencyKey: crypto.randomUUID(),
            }
            attempt.current = input
            try {
                await mutation.mutateAsync(input)
                attempt.current = null
                setUnknown(false)
                setConfirmed(true)
                toast.add({ type: "success", title: "已登记供应商收货" })
                await Promise.all(
                    [
                        queryKeyRoots.salesReturnCases,
                        queryKeyRoots.purchaseReturnOrders,
                        queryKeyRoots.purchaseOrders,
                        queryKeyRoots.salesOrders,
                        queryKeyRoots.workItems,
                        queryKeyRoots.workspaceHome,
                    ].map((queryKey) => client.invalidateQueries({ queryKey })),
                )
                onTaskCompleted?.(item.workItemId)
            } catch (failure) {
                const unresolved =
                    commandFailureDisposition(failure) === "unknown"
                setUnknown(unresolved)
                if (!unresolved) attempt.current = null
                setError(
                    getErrorMessage(
                        failure,
                        unresolved
                            ? "请按原凭据核对提交结果。"
                            : "请刷新后重新核对这笔退货。",
                    ),
                )
            } finally {
                submitting.current = false
            }
        },
    })

    return (
        <WorkspaceProcessingPane
            archetype="action"
            header={
                <WorkspaceTaskIdentityHeader item={item} title="客户直退确认" />
            }
            aria-label="客户直退确认"
        >
            {!caseId || salesReturn.isError || purchase.isError ? (
                <BusinessFailureState
                    title="退货资料读取失败"
                    error={salesReturn.error ?? purchase.error}
                />
            ) : !row || !purchase.data ? (
                <p
                    className="text-body-compact text-muted-foreground"
                    role="status"
                >
                    正在读取退货资料…
                </p>
            ) : (
                <div className="space-y-4">
                    <DetailWorkspaceSection
                        width="form"
                        title={row.returnNo}
                        badge={
                            <StatusBadge
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                        }
                        actions={
                            <Button
                                id={`${prefix}-purchase`}
                                size="sm"
                                variant="outline"
                                render={
                                    <Link
                                        href={`/procurement/orders/${encodeURIComponent(item.businessObjectId)}`}
                                    />
                                }
                            >
                                查看原采购单
                            </Button>
                        }
                    >
                        <div className="space-y-2 text-body-compact">
                            <p>
                                {purchase.data.header.supplierSnapshot} ·{" "}
                                {purchase.data.identity.purchaseNo}
                            </p>
                            <p className="text-muted-foreground">
                                {row.caseTypeLabel} · {row.reason}
                            </p>
                            <ul className="divide-y divide-border/60 border-y border-border/60">
                                {row.lines.map((line) => {
                                    const sourceLine =
                                        purchase.data?.currentContent.lines.find(
                                            (source) =>
                                                source.salesOrderLineId ===
                                                line.salesOrderLineId,
                                        )
                                    return (
                                        <li
                                            key={line.id}
                                            className="flex items-baseline justify-between gap-3 py-2"
                                        >
                                            <span>
                                                {sourceLine?.itemName ??
                                                    "销售明细"}
                                            </span>
                                            <span className="num">
                                                {qtyWithUnit(
                                                    line.requestedQuantity,
                                                    sourceLine?.unitName,
                                                )}
                                            </span>
                                        </li>
                                    )
                                })}
                            </ul>
                        </div>
                    </DetailWorkspaceSection>
                    {(ready || unknown) && !confirmed ? (
                        <DetailWorkspaceSection width="form" title="供应商收货">
                            <form
                                id={`${prefix}-form`}
                                className="space-y-3"
                                onSubmit={(event) => {
                                    event.preventDefault()
                                    void form.handleSubmit()
                                }}
                            >
                                <p className="text-body-compact text-muted-foreground">
                                    请在供应商已收到上列全部商品后提交。
                                </p>
                                <form.AppField
                                    name="receipt"
                                    children={(field) => (
                                        <field.TextareaField
                                            id={`${prefix}-receipt`}
                                            label="供应商收货凭据或核实说明"
                                            required
                                            disabled={
                                                mutation.isPending || unknown
                                            }
                                            placeholder="填写签收单号，或供应商签收日期及确认人"
                                        />
                                    )}
                                />
                                {error ? (
                                    <Alert
                                        variant={
                                            unknown ? "warning" : "destructive"
                                        }
                                        role="alert"
                                    >
                                        <AlertTitle>
                                            {unknown
                                                ? "提交结果待确认"
                                                : "退货登记失败"}
                                        </AlertTitle>
                                        <AlertDescription>
                                            {error}
                                        </AlertDescription>
                                    </Alert>
                                ) : null}
                                <LoadingButton
                                    id={`${prefix}-submit`}
                                    type="submit"
                                    size="sm"
                                    loading={mutation.isPending}
                                >
                                    {unknown
                                        ? "核对提交结果"
                                        : "确认供应商已收货"}
                                </LoadingButton>
                            </form>
                        </DetailWorkspaceSection>
                    ) : null}
                </div>
            )}
        </WorkspaceProcessingPane>
    )
}

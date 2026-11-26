"use client"

import * as React from "react"
import { Undo2Icon } from "lucide-react"

import { detailWorkspaceStyles } from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    documentIsEditableDraft,
    type CancelDocumentApprovalParams,
} from "@/features/approval-workflow/api/document-cancel"
import { ApprovalWithdrawDialog } from "@/features/approval-workflow/components/approval-withdraw-dialog"
import { displayReadableName } from "@/features/approval-workflow/display"
import { createApprovalIdempotencyKey } from "@/features/approval-workflow/idempotency"
import { useCancelApprovalMutation } from "@/features/approval-workflow/queries"
import type { PurchaseOrderDetailResult } from "@/features/purchase-orders/hooks/use-purchase-order-detail-command-state"
import { PURCHASE_CHANGE_ORDER_DOCUMENT_TYPE } from "@/features/purchase-orders/lib/purchase-change-order-approval"
import type { PurchaseChangeOrderSummary } from "@/features/purchase-orders/types"

/**
 * 采购单详情页头「撤回改单审批」：审批中改单须先撤回回到草稿，再继续编辑或作废改单。
 *
 * 复用全站统一的 `ApprovalWithdrawDialog`（强制 destructive + BPM 512B 校验 + 幂等恢复）。
 */
export function PurchaseChangeOrderCancelApprovalButton({
    changeOrder,
    onResult,
    triggerVariant = "ghost",
    triggerClassName = detailWorkspaceStyles.quietDangerButton,
}: {
    changeOrder: PurchaseChangeOrderSummary
    onResult?: (result: PurchaseOrderDetailResult) => void
    triggerVariant?: React.ComponentProps<typeof Button>["variant"]
    triggerClassName?: string
}) {
    const [open, setOpen] = React.useState(false)
    const cancelMutation = useCancelApprovalMutation()
    const frozenRequest = React.useRef<CancelDocumentApprovalParams | null>(
        null,
    )

    React.useEffect(() => {
        setOpen(false)
        frozenRequest.current = null
    }, [changeOrder.id])

    const instance = changeOrder.approval?.instance
    const nodeLabel = displayReadableName(
        instance?.currentNodeName,
        instance?.currentNode,
    )
    const description = nodeLabel
        ? `当前节点：${nodeLabel}。撤回后改单将回到草稿，可继续编辑或直接作废改单。`
        : "请确认撤回影响并填写撤回原因，撤回后改单将回到草稿，可继续编辑或直接作废改单。"

    const notifySucceeded = () => {
        onResult?.({
            status: "succeeded",
            title: "改单审批已撤回",
            description: "改单已回到草稿，可继续编辑重提或直接作废改单。",
            reference: changeOrder.id,
        })
    }

    return (
        <>
            <Button
                id="procurement-orders-detail-cancel-change-approval-trigger"
                type="button"
                size="sm"
                variant={triggerVariant}
                className={triggerClassName}
                disabled={cancelMutation.isPending}
                onClick={() => {
                    frozenRequest.current = null
                    setOpen(true)
                }}
            >
                <Undo2Icon data-icon="inline-start" aria-hidden="true" />
                撤回改单审批
            </Button>
            <ApprovalWithdrawDialog
                open={open}
                onOpenChange={(next) => {
                    if (!next) frozenRequest.current = null
                    setOpen(next)
                }}
                idPrefix="procurement-orders-detail-cancel-change-approval"
                title="撤回改单审批"
                description={description}
                actionLabel="撤回改单审批"
                confirmLabel="确认撤回"
                unknownConfirmLabel="核对撤回结果"
                cancelLabel="取消"
                fromStatus={{ label: "审批中", tone: "info" }}
                toStatus={{ label: "草稿", tone: "neutral" }}
                effects={[
                    "撤回后，本次改单将回到草稿，可继续编辑重提或直接作废改单。",
                    "生效前供应商仍按当前生效版本执行。",
                ]}
                reasonLabel="撤回原因"
                reasonPlaceholder="请输入撤回原因"
                pending={cancelMutation.isPending}
                createIdempotencyKey={() =>
                    createApprovalIdempotencyKey(
                        "cancel",
                        instance?.id || changeOrder.id,
                    )
                }
                checkUnknownResolved={async () => {
                    const resolved = await documentIsEditableDraft(
                        PURCHASE_CHANGE_ORDER_DOCUMENT_TYPE,
                        changeOrder.id,
                    )
                    if (resolved) {
                        frozenRequest.current = null
                        notifySucceeded()
                    }
                    return resolved
                }}
                onSubmitWithdraw={async ({ reason, idempotencyKey }) => {
                    const command = frozenRequest.current ?? {
                        documentType: PURCHASE_CHANGE_ORDER_DOCUMENT_TYPE,
                        documentId: changeOrder.id,
                        documentVersion: changeOrder.version,
                        instanceId: instance?.id ?? "",
                        currentRoundNo: instance?.currentRoundNo ?? 1,
                        request: {
                            reason,
                            expected_instance_version:
                                instance?.instanceVersion ?? "",
                            expected_execution_version:
                                instance?.executionVersion ?? "",
                            expected_task_version: null,
                            idempotency_key: idempotencyKey,
                        },
                    }
                    frozenRequest.current = command
                    await cancelMutation.mutateAsync(command)
                    frozenRequest.current = null
                    notifySucceeded()
                }}
                onSubmitError={(_error, isUnknown) => {
                    if (!isUnknown) {
                        frozenRequest.current = null
                    }
                }}
            />
        </>
    )
}

"use client"

import { DeliveryPackingDetails } from "../../components/delivery-packing-details"

import Link from "next/link"
import { ArrowRightIcon, RotateCcwIcon } from "lucide-react"

import { FormalActionResult } from "@/components/business"
import type { ResultState as SharedResultState } from "@/components/business/feedback"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { buildPostedFacts } from "@/features/fulfillment-operations/lib/validation"
import type { FulfillmentFormalOutcome } from "@/features/fulfillment-operations/types"
import { NOT_ACCEPTANCE_NOTICE } from "@/features/fulfillment-operations/types"
import { acceptanceHref } from "@/features/fulfillment-operations/pages/lib/gate-copy"
import { hasAnyPermission } from "@/lib/permissions"

type ResultState = SharedResultState<FulfillmentFormalOutcome>

export type FulfillmentResultPanelProps = {
    lastResult: ResultState
    currentUrl: string
    resolvePending: boolean
    onResolveUnknown: () => void
    onRetryUnknown?: () => void
    retryPending?: boolean
    onNext: () => void
    /** 入库完成后切到同一销售单的待仓发。 */
    onContinueWarehouseShip?: (salesOrderId: string) => void
    /** 嵌入销售单详情时原地展开客户验收。 */
    onOpenAcceptance?: () => void
    showNext?: boolean
    showUnknownActions?: boolean
}

/**
 * 确认/查询之后的结果面板：结果、记录要点与后续动作。
 * PurchaseReceipt 为 NO_APPROVAL，入库创建结果不展示绑定卡、决定或审批历史。
 * Delivery 为 NO_APPROVAL，仓发/直发创建结果不展示绑定卡、待办或审批入口。
 * ElectronicDelivery 为 NO_APPROVAL，电子交付创建结果不展示绑定卡、决定或审批历史。
 * ServiceFulfillment 为 NO_APPROVAL，服务履约创建结果不展示绑定卡、决定或审批历史。
 * CustomerAcceptance 为 NO_APPROVAL，履约结果交接客户验收时不展示绑定卡、决定或审批历史。
 */
export function FulfillmentResultPanel({
    lastResult,
    currentUrl,
    resolvePending,
    onResolveUnknown,
    onRetryUnknown,
    retryPending = false,
    onNext,
    onContinueWarehouseShip,
    onOpenAcceptance,
    showNext = true,
    showUnknownActions = true,
}: FulfillmentResultPanelProps) {
    const profileQuery = useAccountProfileQuery()
    const canAccessReturns = hasAnyPermission(profileQuery.data?.permissions, [
        "sales_return_case:create",
        "sales_return_case:list",
    ])
    if (!lastResult) return null

    return (
        <>
            <FormalActionResult
                status={
                    lastResult.status === "failed"
                        ? "blocked"
                        : lastResult.status
                }
                title={lastResult.title}
                description={
                    lastResult.outcome?.kind === "POSTED" &&
                    lastResult.outcome.acceptanceRequired ? (
                        <span className="block space-y-1">
                            <span className="block">
                                {lastResult.description}
                            </span>
                            <span className="block text-muted-foreground">
                                {NOT_ACCEPTANCE_NOTICE}
                            </span>
                        </span>
                    ) : (
                        lastResult.description
                    )
                }
                reference={lastResult.reference}
                facts={
                    lastResult.outcome
                        ? buildPostedFacts(lastResult.outcome)
                        : undefined
                }
                actions={
                    <div className="flex flex-wrap gap-2">
                        {showUnknownActions &&
                        lastResult.status === "unknown" ? (
                            <LoadingButton
                                id="fulfillment-operations-result-resolve-unknown"
                                type="button"
                                size="sm"
                                disabled={resolvePending || retryPending}
                                loading={resolvePending}
                                onClick={() => void onResolveUnknown()}
                            >
                                {resolvePending ? "核对中…" : "核对提交结果"}
                            </LoadingButton>
                        ) : null}
                        {showUnknownActions &&
                        lastResult.status === "unknown" &&
                        onRetryUnknown ? (
                            <LoadingButton
                                id="fulfillment-operations-result-retry-unknown"
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={resolvePending || retryPending}
                                loading={retryPending}
                                onClick={onRetryUnknown}
                            >
                                使用本次操作重试
                            </LoadingButton>
                        ) : null}
                        {lastResult.outcome?.kind === "POSTED" &&
                        lastResult.outcome.operationType === "RECEIPT" &&
                        lastResult.outcome.salesOrderId &&
                        onContinueWarehouseShip ? (
                            <Button
                                id="fulfillment-operations-result-continue-warehouse-ship"
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() =>
                                    onContinueWarehouseShip(
                                        lastResult.outcome!.salesOrderId,
                                    )
                                }
                            >
                                本单待仓发
                                <ArrowRightIcon
                                    aria-hidden="true"
                                    data-icon="inline-end"
                                />
                            </Button>
                        ) : null}
                        {lastResult.outcome?.kind === "POSTED" &&
                        lastResult.outcome.acceptanceRequired ? (
                            onOpenAcceptance ? (
                                <Button
                                    id="fulfillment-operations-result-open-acceptance"
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={onOpenAcceptance}
                                >
                                    去登记客户验收
                                    <ArrowRightIcon
                                        aria-hidden="true"
                                        data-icon="inline-end"
                                    />
                                </Button>
                            ) : (
                                <Button
                                    id="fulfillment-operations-result-go-acceptance"
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    render={
                                        <Link
                                            href={acceptanceHref(
                                                lastResult.outcome.salesOrderId,
                                                currentUrl,
                                            )}
                                        />
                                    }
                                >
                                    去登记客户验收
                                    <ArrowRightIcon
                                        aria-hidden="true"
                                        data-icon="inline-end"
                                    />
                                </Button>
                            )
                        ) : null}
                        {lastResult.outcome?.kind === "POSTED" &&
                        lastResult.outcome.acceptanceRequired &&
                        lastResult.outcome.salesOrderId &&
                        canAccessReturns ? (
                            <Button
                                id="fulfillment-operations-result-go-returns"
                                type="button"
                                size="sm"
                                variant="ghost"
                                render={
                                    <Link
                                        href={`/sales/orders/${encodeURIComponent(lastResult.outcome.salesOrderId)}?section=returns`}
                                    />
                                }
                            >
                                <RotateCcwIcon
                                    aria-hidden="true"
                                    data-icon="inline-start"
                                />
                                履约异常 / 售后
                            </Button>
                        ) : null}
                        {!showNext ||
                        lastResult.stayOnItem === false ||
                        lastResult.status === "blocked" ||
                        lastResult.status === "unknown" ? null : (
                            <Button
                                id="fulfillment-operations-result-next"
                                type="button"
                                size="sm"
                                onClick={onNext}
                            >
                                下一条
                            </Button>
                        )}
                    </div>
                }
            />
            {lastResult.outcome?.kind === "POSTED" &&
                lastResult.outcome.factType === "DELIVERY" && (
                    <DeliveryPackingDetails
                        deliveryId={lastResult.outcome.factId}
                        idPrefix="fulfillment-result"
                    />
                )}
        </>
    )
}

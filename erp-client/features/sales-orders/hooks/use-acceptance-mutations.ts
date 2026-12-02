"use client"

import * as React from "react"
import { useMutation, useQueryClient } from "@tanstack/react-query"

import {
    postCustomerAcceptanceWorkspace,
    reverseCustomerAcceptanceWorkspace,
} from "@/features/sales-orders/api/acceptance"
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
import type { FormalResultState } from "@/features/sales-orders/lib/acceptance-model"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { resultText } from "@/lib/ui-text"

/**
 * 验收登记 / 冲正与结果反馈。成功后同步刷新工作台任务。
 */
export function useAcceptanceMutations({
    salesOrderId,
    unitNames,
    idempotencyKey,
    onPostSucceeded,
    onReverseSucceeded,
}: {
    salesOrderId: string
    unitNames: ReadonlyMap<string, string>
    idempotencyKey: string
    onPostSucceeded: (payload: {
        remainingEligibleCount: number
        acceptanceNo: string
    }) => void
    onReverseSucceeded: () => void
}) {
    const queryClient = useQueryClient()
    const [formalResult, setFormalResult] =
        React.useState<FormalResultState | null>(null)

    const refreshAcceptance = () =>
        Promise.all(
            [
                salesOrderKeys.acceptanceRoot(salesOrderId),
                salesOrderKeys.detail(salesOrderId),
                queryKeyRoots.workItems,
                queryKeyRoots.salesReturnCases,
                queryKeyRoots.fulfillmentOperations,
                ["document-timeline"] as const,
            ].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
        )

    const refreshWorkspace = async () => {
        const filters = { queryKey: queryKeyRoots.workspaceHome }
        // 提交前已发出的队列请求可能返回旧任务状态。
        await queryClient.cancelQueries(filters)
        await queryClient.invalidateQueries(filters)
    }

    const postMutation = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: postCustomerAcceptanceWorkspace,
        onSuccess: async (result) => {
            if (result.status === "succeeded") {
                const quantities = result.remainingEligibleByUnit.flatMap(
                    ({ unitCode, quantity }) => {
                        const name = unitNames.get(unitCode.trim())
                        return name ? [`${quantity} ${name}`] : []
                    },
                )
                const quantityLabel =
                    quantities.length === result.remainingEligibleByUnit.length
                        ? quantities.join("、")
                        : ""
                const remaining =
                    result.remainingEligibleCount === 0
                        ? "本单待验已清零。"
                        : quantityLabel
                          ? `本单还有 ${quantityLabel} 待验。`
                          : `本单还有 ${result.remainingEligibleCount} 批待验。`
                setFormalResult({
                    kind: "post",
                    status: "succeeded",
                    title: "客户验收已登记",
                    description: remaining,
                    reference: result.acceptanceNo,
                    remainingEligibleCount: result.remainingEligibleCount,
                    facts: [
                        {
                            label: "验收结论",
                            value: "验收通过",
                        },
                        {
                            label: "待验",
                            value:
                                result.remainingEligibleCount === 0
                                    ? "已清零"
                                    : quantityLabel ||
                                      `${result.remainingEligibleCount} 批`,
                        },
                    ],
                })
                await refreshAcceptance()
                const workspaceRefresh = refreshWorkspace()
                onPostSucceeded({
                    remainingEligibleCount: result.remainingEligibleCount,
                    acceptanceNo: result.acceptanceNo,
                })
                await workspaceRefresh
                return
            } else if (result.status === "unknown") {
                setFormalResult({
                    kind: "post",
                    status: "unknown",
                    title: resultText.unknown,
                    description: `${result.message} 未确认前不按成功处理；请用原任务号查询后再决定是否重试。`,
                    facts: [
                        {
                            label: resultText.originalTaskNo,
                            value: result.idempotencyKey,
                        },
                    ],
                })
            } else {
                setFormalResult({
                    kind: "post",
                    status: "failed",
                    title: "验收登记失败",
                    description: result.message,
                    facts: [],
                })
            }
            await refreshAcceptance()
        },
        onError: () => {
            setFormalResult({
                kind: "post",
                status: "unknown",
                title: resultText.unknown,
                description:
                    "网络连接超时或中断，结果未确认；请先查询最新结果后再决定是否重试，避免重复登记。",
                facts: [
                    { label: resultText.originalTaskNo, value: idempotencyKey },
                ],
            })
        },
    })

    const reverseMutation = useMutation({
        mutationFn: reverseCustomerAcceptanceWorkspace,
        onSuccess: async (result) => {
            if (result.status === "succeeded") {
                setFormalResult({
                    kind: "reverse",
                    status: "succeeded",
                    title: "误录验收已冲正",
                    description: `已新增反向验收记录；原验收 ${result.originalAcceptanceNo} 保留可追溯。`,
                    reference: result.reverseAcceptanceNo,
                    facts: [
                        {
                            label: "原验收单号",
                            value: result.originalAcceptanceNo,
                        },
                        {
                            label: "冲正单号",
                            value: result.reverseAcceptanceNo,
                        },
                    ],
                })
                onReverseSucceeded()
            } else {
                setFormalResult({
                    kind: "reverse",
                    status: "failed",
                    title: "冲正失败",
                    description: result.message,
                    facts: [],
                })
            }
            await refreshAcceptance()
            if (result.status === "succeeded") await refreshWorkspace()
        },
    })

    return {
        postMutation,
        reverseMutation,
        formalResult,
        setFormalResult,
    }
}

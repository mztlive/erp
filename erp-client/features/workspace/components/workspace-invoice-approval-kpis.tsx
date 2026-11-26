"use client"

import { DecisionKpiBar, MoneyValue, RateValue } from "@/components/business"
import { compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type { InvoiceApprovalReview } from "../api/invoice-review"
import {
    invoiceApprovalQuota,
    summarizeInvoiceApprovalFinance,
    type invoiceApprovalSubmission,
} from "./workspace-invoice-approval-model"

export function InvoiceApprovalKpis({
    prefix,
    submission,
    review,
    shortage,
    onOpenFinanceRail,
}: {
    prefix: string
    submission: ReturnType<typeof invoiceApprovalSubmission>
    review?: InvoiceApprovalReview
    shortage?: string
    onOpenFinanceRail?: () => void
}) {
    const quota = review && invoiceApprovalQuota(review)
    const finance = summarizeInvoiceApprovalFinance(review)
    const availablePositive = (() => {
        if (!review || shortage) return false
        try {
            return compareDecimal(review.amounts.available, "0", 2) > 0
        } catch {
            return false
        }
    })()

    const amountFootnoteParts = [
        submission.lines.length > 0
            ? `共 ${submission.lines.length} 项明细`
            : null,
        submission.accountSeqLabel || null,
    ].filter((part): part is string => Boolean(part))

    return (
        <DecisionKpiBar
            columns={3}
            ariaLabel="开票审批关键指标"
            items={[
                {
                    id: "amount",
                    label: "本次申请开票金额",
                    basis: "含税",
                    emphasis: "primary",
                    formulaTooltipId: `${prefix}-amount-formula`,
                    formulaTooltip: (
                        <div className="num space-y-0.5">
                            <p>
                                申请金额为各行含税金额之和。每行按数量 ×
                                含税单价计算，并舍入至分。
                            </p>
                            <FormulaAmount
                                label="申请金额"
                                value={submission.amount}
                            />
                            {submission.lineTotal != null ? (
                                <FormulaAmount
                                    label="明细合计"
                                    value={submission.lineTotal}
                                />
                            ) : (
                                <p>当前资料无法逐行计算合计。</p>
                            )}
                        </div>
                    ),
                    value: (
                        <MoneyValue
                            value={submission.amount}
                            display="exact"
                            inheritColor
                        />
                    ),
                    footnote:
                        amountFootnoteParts.length > 0
                            ? amountFootnoteParts.join(" · ")
                            : undefined,
                },
                {
                    id: "quota",
                    label: "可开票额度",
                    basis: "扣除其他占用后",
                    emphasis: "secondary",
                    tone: shortage ? "destructive" : "default",
                    formulaTooltipId: `${prefix}-quota-formula`,
                    formulaTooltip: (
                        <div className="num space-y-0.5">
                            <p>
                                可开票额度 = 可开票总额 − 已开票净额 −
                                其他有效占用，最低为 0。
                            </p>
                            <p>
                                余量或超额按未截断余额再扣除本次有效占用计算。
                            </p>
                            {review ? (
                                <>
                                    <FormulaAmount
                                        label="可开票总额"
                                        value={review.invoiceable_total}
                                    />
                                    <FormulaAmount
                                        label="已开票净额"
                                        value={review.invoiced_total}
                                    />
                                    <FormulaAmount
                                        label="其他审批中占用"
                                        value={review.amounts.other_pending}
                                    />
                                    <FormulaAmount
                                        label="其他已批准待开票"
                                        value={review.amounts.other_approved}
                                    />
                                    <FormulaAmount
                                        label="本次有效占用"
                                        value={review.amounts.current_reserved}
                                    />
                                </>
                            ) : null}
                        </div>
                    ),
                    value: (
                        <MoneyValue
                            value={quota?.beforeRequest}
                            display="exact"
                            inheritColor
                        />
                    ),
                    footnoteTone: shortage
                        ? "destructive"
                        : availablePositive
                          ? "success"
                          : "muted",
                    footnote: review ? (
                        <>
                            <span>
                                {shortage ? "超额 " : "扣除本次后余量 "}
                                <MoneyValue
                                    value={shortage ?? review.amounts.available}
                                    display="exact"
                                    inheritColor
                                />
                            </span>
                            {onOpenFinanceRail ? (
                                <button
                                    id={`${prefix}-kpi-open-quota`}
                                    type="button"
                                    className="cursor-pointer font-medium text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                    onClick={onOpenFinanceRail}
                                >
                                    额度与占用
                                    {review.request_count > 0
                                        ? ` (${review.request_count})`
                                        : ""}
                                </button>
                            ) : null}
                        </>
                    ) : undefined,
                },
                {
                    id: "progress",
                    label: "本笔已回款",
                    basis: "回款 / 开票进度",
                    emphasis: "secondary",
                    formulaTooltipId: `${prefix}-progress-formula`,
                    formulaTooltip: (
                        <div className="num space-y-0.5">
                            <p>回款进度 = 已核销回款 ÷ 本笔应收。</p>
                            <p>开票进度 = 已实际开票净额 ÷ 可开票总额。</p>
                            {review ? (
                                <>
                                    <FormulaAmount
                                        label="本笔应收"
                                        value={review.gross_total}
                                    />
                                    <FormulaAmount
                                        label="本笔未回款"
                                        value={review.open_total}
                                    />
                                    <FormulaAmount
                                        label="可开票总额"
                                        value={review.invoiceable_total}
                                    />
                                    <FormulaAmount
                                        label="已开票净额"
                                        value={review.invoiced_total}
                                    />
                                </>
                            ) : null}
                        </div>
                    ),
                    value: (
                        <MoneyValue
                            value={review?.settled_total}
                            display="exact"
                            inheritColor
                        />
                    ),
                    extra:
                        finance.receivedRatio != null ? (
                            <div
                                aria-hidden="true"
                                className="h-1.5 overflow-hidden rounded-full bg-muted"
                            >
                                <div
                                    className={cn(
                                        "h-full rounded-full transition-all",
                                        finance.isUncollected
                                            ? "bg-warning"
                                            : "bg-success",
                                    )}
                                    style={{
                                        width: `calc(${finance.receivedRatio} * 100%)`,
                                    }}
                                />
                            </div>
                        ) : undefined,
                    footnote: review ? (
                        <>
                            <span>
                                <span
                                    className={cn(
                                        finance.isUncollected &&
                                            "font-medium text-warning-soft-foreground",
                                    )}
                                >
                                    回款{" "}
                                    {finance.receivedRate != null ? (
                                        <RateValue
                                            value={finance.receivedRate}
                                            precision={1}
                                            className="text-current"
                                        />
                                    ) : (
                                        "—"
                                    )}
                                </span>
                                {" · "}已开票{" "}
                                <MoneyValue
                                    value={review.invoiced_total}
                                    display="exact"
                                />
                                {finance.invoicedRate != null ? (
                                    <>
                                        {" ("}
                                        <RateValue
                                            value={finance.invoicedRate}
                                            precision={1}
                                            className="text-muted-foreground"
                                        />
                                        {")"}
                                    </>
                                ) : null}
                            </span>
                            {onOpenFinanceRail ? (
                                <button
                                    id={`${prefix}-kpi-open-finance`}
                                    type="button"
                                    className="cursor-pointer font-medium text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                    onClick={onOpenFinanceRail}
                                >
                                    票款记录
                                </button>
                            ) : null}
                        </>
                    ) : undefined,
                },
            ]}
        />
    )
}

function FormulaAmount({
    label,
    value,
}: {
    label: string
    value?: string | null
}) {
    return (
        <p>
            {label} <MoneyValue value={value} display="exact" inheritColor />
        </p>
    )
}

"use client"

import { MoneyValue, detailWorkspaceStyles } from "@/components/business"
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
import { getErrorMessage } from "@/lib/api"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { compareDecimal } from "@/lib/fixed-decimal"
import { useRequestDownloadMutation } from "../hooks/queries"
import { requestStatusLabel, requestStatusTone } from "../lib/display"
import { summarizePaymentReviewHistory } from "../lib/review"
import type { PaymentRequest, PaymentReviewLine } from "../types"

type RequestReviewHistoryProps = {
    request?: PaymentRequest
    workItemId?: string
    submissionVersion?: number
    /** `table` 用于单栏正文/抽屉兜底；`rail` 用于审批右侧上下文轨的窄栏紧凑布局。 */
    layout?: "table" | "rail"
    idPrefix?: string
    loading?: boolean
    balanceExceeded?: boolean
    onSelectFile?: (fileId: string) => void
}

function settlementStatusBadge(row: PaymentReviewLine["settlements"][number]) {
    const reversed = compareDecimal(row.reversed_amount, "0", 4) > 0
    const fullyReversed = compareDecimal(row.effective_amount, "0", 4) === 0
    return {
        reversed,
        tone: fullyReversed
            ? ("void" as const)
            : reversed
              ? ("warning" as const)
              : ("success" as const),
        label: fullyReversed
            ? "已冲正"
            : reversed
              ? "部分冲正"
              : row.method_label === "银行付款"
                ? "已付款"
                : "已核销",
    }
}

export function RequestReviewHistory({
    request,
    workItemId,
    submissionVersion,
    layout = "table",
    idPrefix = "ppr-review",
    loading = false,
    balanceExceeded = false,
    onSelectFile,
}: RequestReviewHistoryProps) {
    const download = useRequestDownloadMutation()

    if (layout === "rail") {
        return (
            <RequestReviewHistoryRail
                request={request}
                workItemId={workItemId}
                submissionVersion={submissionVersion}
                idPrefix={idPrefix}
                loading={loading}
                balanceExceeded={balanceExceeded}
                onSelectFile={onSelectFile}
                download={download}
            />
        )
    }

    if (!request) return null
    const reviews = request.review_lines
    return (
        <section
            aria-label="采购付款记录"
            className="space-y-3 border-t border-grid pt-4"
        >
            <h2 className="text-section-title font-semibold tracking-tight">
                付款记录
            </h2>
            {submissionVersion != null ? (
                <p className="text-xs text-muted-foreground">
                    当前为第 {submissionVersion}{" "}
                    次提交材料，不包含后续付款记录。
                </p>
            ) : reviews == null ? (
                <p className="text-xs text-muted-foreground">
                    采购付款记录暂未取得。
                </p>
            ) : (
                reviews.map((review) => {
                    const line = request.lines.find(
                        (line) =>
                            line.payable_account_id ===
                            review.payable_account_id,
                    )
                    return (
                        <div
                            key={review.payable_account_id}
                            className="space-y-2"
                        >
                            {reviews.length > 1 && (
                                <p className="num text-body-compact font-medium">
                                    {line?.purchase_order_no ?? "关联采购单"}
                                </p>
                            )}
                            {review.settlements.length === 0 ? (
                                <p className="text-xs text-muted-foreground">
                                    暂无付款核销记录
                                </p>
                            ) : (
                                <Table
                                    aria-label={`${line?.purchase_order_no ?? "采购单"}付款核销记录`}
                                    className="min-w-[680px] [--table-cell-block:0.5rem] [--table-cell-inline:0.75rem]"
                                >
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>
                                                付款 / 核销时间
                                            </TableHead>
                                            <TableHead>单号</TableHead>
                                            <TableHead>方式</TableHead>
                                            <TableHead>状态</TableHead>
                                            <TableHead data-align="end">
                                                有效金额
                                            </TableHead>
                                            <TableHead data-align="end">
                                                回单
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {review.settlements.map((row) => {
                                            const receipt =
                                                request.payments.find(
                                                    (payment) =>
                                                        payment.payment_id ===
                                                        row.payment_id,
                                                )?.receipt
                                            const status =
                                                settlementStatusBadge(row)
                                            return (
                                                <TableRow key={row.id}>
                                                    <TableCell className="num text-muted-foreground">
                                                        {formatDateTime(
                                                            new Date(
                                                                row.occurred_at *
                                                                    1000,
                                                            ).toISOString(),
                                                        )}
                                                    </TableCell>
                                                    <TableCell className="num whitespace-normal break-all">
                                                        {row.document_no || "—"}
                                                    </TableCell>
                                                    <TableCell>
                                                        {row.method_label}
                                                    </TableCell>
                                                    <TableCell>
                                                        <StatusBadge
                                                            tone={status.tone}
                                                            label={status.label}
                                                        />
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        <p className="font-medium">
                                                            <MoneyValue
                                                                value={
                                                                    row.effective_amount
                                                                }
                                                            />
                                                        </p>
                                                        {status.reversed && (
                                                            <p className="mt-1 text-xs text-muted-foreground">
                                                                原核销{" "}
                                                                <MoneyValue
                                                                    value={
                                                                        row.amount
                                                                    }
                                                                />
                                                                {" · "}已冲正{" "}
                                                                <MoneyValue
                                                                    value={
                                                                        row.reversed_amount
                                                                    }
                                                                />
                                                            </p>
                                                        )}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {receipt ? (
                                                            <Button
                                                                id={`${idPrefix}-${toAutomationIdSegment(review.payable_account_id)}-${toAutomationIdSegment(row.id)}-receipt`}
                                                                variant="outline"
                                                                size="sm"
                                                                disabled={
                                                                    download.isPending
                                                                }
                                                                onClick={() =>
                                                                    download.mutate(
                                                                        {
                                                                            requestId:
                                                                                request.id,
                                                                            attachment:
                                                                                receipt,
                                                                            workItemId,
                                                                        },
                                                                    )
                                                                }
                                                            >
                                                                下载回单
                                                            </Button>
                                                        ) : (
                                                            <span className="text-xs text-muted-foreground">
                                                                —
                                                            </span>
                                                        )}
                                                    </TableCell>
                                                </TableRow>
                                            )
                                        })}
                                    </TableBody>
                                </Table>
                            )}
                            {review.other_requests.length === 0 ? (
                                <p className="text-xs text-muted-foreground">
                                    无其他申请占用
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    <h3 className="font-medium">
                                        其他申请{" "}
                                        <span className="text-xs font-normal text-muted-foreground">
                                            {review.other_requests.length} 笔
                                        </span>
                                    </h3>
                                    <Table
                                        aria-label={`${line?.purchase_order_no ?? "采购单"}其他付款申请`}
                                        className="min-w-[560px] [--table-cell-block:0.5rem] [--table-cell-inline:0.75rem]"
                                    >
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>申请时间</TableHead>
                                                <TableHead>申请单号</TableHead>
                                                <TableHead>状态</TableHead>
                                                <TableHead data-align="end">
                                                    申请金额
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {review.other_requests.map(
                                                (row) => (
                                                    <TableRow
                                                        key={row.request_id}
                                                    >
                                                        <TableCell className="num text-muted-foreground">
                                                            {formatDateTime(
                                                                new Date(
                                                                    row.created_at *
                                                                        1000,
                                                                ).toISOString(),
                                                            )}
                                                        </TableCell>
                                                        <TableCell className="num whitespace-normal break-all">
                                                            {row.request_no}
                                                        </TableCell>
                                                        <TableCell>
                                                            <StatusBadge
                                                                tone={
                                                                    requestStatusTone[
                                                                        row
                                                                            .status
                                                                    ]
                                                                }
                                                                label={
                                                                    requestStatusLabel[
                                                                        row
                                                                            .status
                                                                    ]
                                                                }
                                                            />
                                                        </TableCell>
                                                        <TableCell data-align="end">
                                                            <MoneyValue
                                                                value={
                                                                    row.amount
                                                                }
                                                            />
                                                        </TableCell>
                                                    </TableRow>
                                                ),
                                            )}
                                        </TableBody>
                                    </Table>
                                </div>
                            )}
                        </div>
                    )
                })
            )}
            {request.credit_uses.length > 0 && (
                <div className="space-y-3">
                    <h3 className="font-medium text-muted-foreground">
                        本申请留抵抵扣
                    </h3>
                    {request.credit_uses.map((row) => (
                        <div
                            key={row.id}
                            className="flex justify-between gap-4 text-body-compact"
                        >
                            <span>
                                {request.lines.find(
                                    (line) =>
                                        line.payable_account_id ===
                                        row.payable_account_id,
                                )?.purchase_order_no ?? "关联采购单"}
                            </span>
                            <MoneyValue value={row.amount} />
                        </div>
                    ))}
                </div>
            )}
            {download.isError && (
                <p role="alert" className="text-body-compact text-destructive">
                    {getErrorMessage(download.error, "回单下载失败")}
                </p>
            )}
        </section>
    )
}

function RequestReviewHistoryRail({
    request,
    workItemId,
    submissionVersion,
    idPrefix,
    loading,
    balanceExceeded,
    onSelectFile,
    download,
}: {
    request?: PaymentRequest
    workItemId?: string
    submissionVersion?: number
    idPrefix: string
    loading: boolean
    balanceExceeded: boolean
    onSelectFile?: (fileId: string) => void
    download: ReturnType<typeof useRequestDownloadMutation>
}) {
    if (loading && !request) {
        return (
            <p
                role="status"
                className="py-6 text-center text-xs text-muted-foreground"
            >
                正在读取付款与占用记录…
            </p>
        )
    }

    if (submissionVersion != null) {
        return (
            <p className="py-2 text-xs text-muted-foreground">
                当前为第 {submissionVersion}{" "}
                次提交材料，不包含后续付款与占用记录。
            </p>
        )
    }

    if (!request || request.review_lines == null) {
        return (
            <p className="py-2 text-xs text-muted-foreground">
                付款与占用记录暂未取得。
            </p>
        )
    }

    const reviews = request.review_lines
    const summary = summarizePaymentReviewHistory(request)

    return (
        <section
            aria-label="付款核销与其他申请占用"
            className="min-w-0 space-y-4"
        >
            {balanceExceeded ? (
                <div
                    role="status"
                    className="rounded-r-md border-l-2 border-l-destructive bg-destructive-soft/65 px-2.5 py-2 text-xs text-destructive-soft-foreground"
                >
                    部分采购单申请金额超出可申请余额，请结合下方历史核销与其他申请占用核对。
                </div>
            ) : null}

            {summary.totalCount === 0 ? (
                <div className="space-y-1 py-4 text-center">
                    <p className="text-body-compact font-medium text-foreground">
                        暂无历史付款与其他申请占用
                    </p>
                    <p className="text-xs text-muted-foreground">
                        关联采购单当前无已核销付款、并发申请占用或留抵抵扣记录。
                    </p>
                </div>
            ) : (
                <>
                    <div className="num flex flex-wrap items-center gap-x-2 gap-y-1 border-b border-border/60 pb-2.5 text-xs text-muted-foreground">
                        <span>历史核销 {summary.settlementCount} 笔</span>
                        <span aria-hidden="true">·</span>
                        <span>其他申请 {summary.otherRequestCount} 笔</span>
                        {summary.creditUseCount > 0 ? (
                            <>
                                <span aria-hidden="true">·</span>
                                <span>
                                    留抵抵扣 {summary.creditUseCount} 笔
                                </span>
                            </>
                        ) : null}
                    </div>

                    <div className="space-y-4">
                        {reviews.map((review) => {
                            const line = request.lines.find(
                                (item) =>
                                    item.payable_account_id ===
                                    review.payable_account_id,
                            )
                            const accountSeg = toAutomationIdSegment(
                                review.payable_account_id,
                            )
                            const hasAnyInOrder =
                                review.settlements.length > 0 ||
                                review.other_requests.length > 0

                            return (
                                <div
                                    key={review.payable_account_id}
                                    className="space-y-3"
                                >
                                    {reviews.length > 1 ? (
                                        <div className="flex flex-wrap items-baseline justify-between gap-2 border-b border-border/60 pb-1.5">
                                            <h3 className="num text-body-compact font-medium break-all text-foreground">
                                                {line?.purchase_order_no ??
                                                    "关联采购单"}
                                            </h3>
                                            <span className="num text-tiny text-muted-foreground">
                                                核销 {review.settlements.length}{" "}
                                                · 占用{" "}
                                                {review.other_requests.length}
                                            </span>
                                        </div>
                                    ) : null}

                                    {!hasAnyInOrder ? (
                                        <p className="text-xs text-muted-foreground">
                                            该采购单暂无核销与其他申请占用。
                                        </p>
                                    ) : (
                                        <>
                                            <div className="space-y-2">
                                                <div className="flex items-baseline justify-between gap-2">
                                                    <h4 className="text-xs font-medium text-muted-foreground">
                                                        历史付款核销
                                                    </h4>
                                                    {review.settlements.length >
                                                    0 ? (
                                                        <span className="num text-tiny text-muted-foreground">
                                                            {
                                                                review
                                                                    .settlements
                                                                    .length
                                                            }{" "}
                                                            笔
                                                        </span>
                                                    ) : null}
                                                </div>
                                                {review.settlements.length ===
                                                0 ? (
                                                    <p className="text-xs text-muted-foreground">
                                                        暂无付款核销记录
                                                    </p>
                                                ) : (
                                                    <ul className="divide-y divide-border/60">
                                                        {review.settlements.map(
                                                            (row) => {
                                                                const receipt =
                                                                    request.payments.find(
                                                                        (
                                                                            payment,
                                                                        ) =>
                                                                            payment.payment_id ===
                                                                            row.payment_id,
                                                                    )?.receipt
                                                                const status =
                                                                    settlementStatusBadge(
                                                                        row,
                                                                    )
                                                                const rowSeg =
                                                                    toAutomationIdSegment(
                                                                        row.id,
                                                                    )
                                                                return (
                                                                    <li
                                                                        key={
                                                                            row.id
                                                                        }
                                                                        className="space-y-1 py-2.5 first:pt-0 last:pb-0"
                                                                    >
                                                                        <div className="flex items-start justify-between gap-2">
                                                                            <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                                                                                <span className="num text-body-compact font-medium break-all text-foreground">
                                                                                    {row.document_no ||
                                                                                        "—"}
                                                                                </span>
                                                                                <StatusBadge
                                                                                    tone={
                                                                                        status.tone
                                                                                    }
                                                                                    label={
                                                                                        status.label
                                                                                    }
                                                                                />
                                                                            </div>
                                                                            <span className="shrink-0 text-body-compact font-medium text-foreground">
                                                                                <MoneyValue
                                                                                    display="exact"
                                                                                    value={
                                                                                        row.effective_amount
                                                                                    }
                                                                                />
                                                                            </span>
                                                                        </div>
                                                                        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-xs text-muted-foreground">
                                                                            <span className="num">
                                                                                {
                                                                                    row.method_label
                                                                                }
                                                                                {
                                                                                    " · "
                                                                                }
                                                                                {formatDateTime(
                                                                                    new Date(
                                                                                        row.occurred_at *
                                                                                            1000,
                                                                                    ).toISOString(),
                                                                                )}
                                                                            </span>
                                                                            {receipt ? (
                                                                                <span className="inline-flex items-center gap-1">
                                                                                    {onSelectFile ? (
                                                                                        <Button
                                                                                            id={`${idPrefix}-${accountSeg}-${rowSeg}-receipt-preview`}
                                                                                            type="button"
                                                                                            variant="ghost"
                                                                                            size="xs"
                                                                                            className={
                                                                                                detailWorkspaceStyles.quietButton
                                                                                            }
                                                                                            onClick={() =>
                                                                                                onSelectFile(
                                                                                                    receipt.file_asset_id,
                                                                                                )
                                                                                            }
                                                                                        >
                                                                                            预览回单
                                                                                        </Button>
                                                                                    ) : null}
                                                                                    <Button
                                                                                        id={`${idPrefix}-${accountSeg}-${rowSeg}-receipt`}
                                                                                        type="button"
                                                                                        variant="ghost"
                                                                                        size="xs"
                                                                                        className={
                                                                                            detailWorkspaceStyles.quietButton
                                                                                        }
                                                                                        disabled={
                                                                                            download.isPending
                                                                                        }
                                                                                        onClick={() =>
                                                                                            download.mutate(
                                                                                                {
                                                                                                    requestId:
                                                                                                        request.id,
                                                                                                    attachment:
                                                                                                        receipt,
                                                                                                    workItemId,
                                                                                                },
                                                                                            )
                                                                                        }
                                                                                    >
                                                                                        下载
                                                                                    </Button>
                                                                                </span>
                                                                            ) : null}
                                                                        </div>
                                                                        {status.reversed ? (
                                                                            <p className="num text-tiny text-muted-foreground">
                                                                                原核销{" "}
                                                                                <MoneyValue
                                                                                    display="exact"
                                                                                    value={
                                                                                        row.amount
                                                                                    }
                                                                                />
                                                                                {
                                                                                    " · "
                                                                                }
                                                                                已冲正{" "}
                                                                                <MoneyValue
                                                                                    display="exact"
                                                                                    value={
                                                                                        row.reversed_amount
                                                                                    }
                                                                                />
                                                                            </p>
                                                                        ) : null}
                                                                    </li>
                                                                )
                                                            },
                                                        )}
                                                    </ul>
                                                )}
                                            </div>

                                            <div className="space-y-2 border-t border-border/60 pt-3">
                                                <div className="flex items-baseline justify-between gap-2">
                                                    <h4 className="text-xs font-medium text-muted-foreground">
                                                        其他申请占用
                                                    </h4>
                                                    {review.other_requests
                                                        .length > 0 ? (
                                                        <span className="num text-tiny text-muted-foreground">
                                                            {
                                                                review
                                                                    .other_requests
                                                                    .length
                                                            }{" "}
                                                            笔
                                                        </span>
                                                    ) : null}
                                                </div>
                                                {review.other_requests
                                                    .length === 0 ? (
                                                    <p className="text-xs text-muted-foreground">
                                                        无其他申请占用
                                                    </p>
                                                ) : (
                                                    <ul className="divide-y divide-border/60">
                                                        {review.other_requests.map(
                                                            (row) => (
                                                                <li
                                                                    key={
                                                                        row.request_id
                                                                    }
                                                                    className="space-y-1 py-2.5 first:pt-0 last:pb-0"
                                                                >
                                                                    <div className="flex items-start justify-between gap-2">
                                                                        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                                                                            <span className="num text-body-compact font-medium break-all text-foreground">
                                                                                {
                                                                                    row.request_no
                                                                                }
                                                                            </span>
                                                                            <StatusBadge
                                                                                tone={
                                                                                    requestStatusTone[
                                                                                        row
                                                                                            .status
                                                                                    ]
                                                                                }
                                                                                label={
                                                                                    requestStatusLabel[
                                                                                        row
                                                                                            .status
                                                                                    ]
                                                                                }
                                                                            />
                                                                        </div>
                                                                        <span className="shrink-0 text-body-compact font-medium text-foreground">
                                                                            <MoneyValue
                                                                                display="exact"
                                                                                value={
                                                                                    row.amount
                                                                                }
                                                                            />
                                                                        </span>
                                                                    </div>
                                                                    <p className="num text-xs text-muted-foreground">
                                                                        申请时间{" "}
                                                                        {formatDateTime(
                                                                            new Date(
                                                                                row.created_at *
                                                                                    1000,
                                                                            ).toISOString(),
                                                                        )}
                                                                    </p>
                                                                </li>
                                                            ),
                                                        )}
                                                    </ul>
                                                )}
                                            </div>
                                        </>
                                    )}
                                </div>
                            )
                        })}
                    </div>

                    {request.credit_uses.length > 0 ? (
                        <div className="space-y-2 border-t border-border/60 pt-3">
                            <h4 className="text-xs font-medium text-muted-foreground">
                                本申请留抵抵扣
                            </h4>
                            <ul className="divide-y divide-border/60">
                                {request.credit_uses.map((row) => (
                                    <li
                                        key={row.id}
                                        className="flex items-baseline justify-between gap-3 py-2 text-body-compact first:pt-0 last:pb-0"
                                    >
                                        <span className="num break-all text-foreground">
                                            {request.lines.find(
                                                (item) =>
                                                    item.payable_account_id ===
                                                    row.payable_account_id,
                                            )?.purchase_order_no ??
                                                "关联采购单"}
                                        </span>
                                        <span className="shrink-0 font-medium text-foreground">
                                            <MoneyValue
                                                display="exact"
                                                value={row.amount}
                                            />
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </div>
                    ) : null}
                </>
            )}

            {download.isError ? (
                <p role="alert" className="text-body-compact text-destructive">
                    {getErrorMessage(download.error, "回单下载失败")}
                </p>
            ) : null}
        </section>
    )
}

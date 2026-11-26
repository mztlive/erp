"use client"

import { useEffect, useState, type ReactNode } from "react"
import {
    FileCheck2Icon,
    Maximize2Icon,
    MessageSquareTextIcon,
    RefreshCwIcon,
    TriangleAlertIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    MoneyValue,
    QuantityValue,
    RateValue,
    detailWorkspaceStyles,
} from "@/components/business"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { StatusBadge, type StatusTone } from "@/components/ui/status-badge"
import type {
    ApprovalMaterials,
    ApprovalSalesRevision,
} from "@/features/approval-workflow/api/materials"
import {
    approvalSalesTaxPoint,
    approvalSalesUnit,
    displayDateString,
    displayUnixDate,
    displayUnixSeconds,
} from "@/features/approval-workflow/display"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { displayName } from "@/lib/display-name"
import { compareDecimal, multiplyFixed } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type {
    InvoiceApprovalReview,
    InvoiceReviewRecord,
} from "../api/invoice-review"
import type { WorkspacePaperTarget } from "./workspace-document-paper-dialog"
import {
    invoiceApprovalQuota,
    invoiceApprovalRisks,
    invoiceSourceNumber,
    normalizeInvoiceMoneyLabel,
    resolveInvoiceSalesRevision,
    type InvoiceSource,
} from "./workspace-invoice-approval-model"

const PULSE_DURATION_MS = 2200

export type InvoiceRailFocusTarget = "source-warnings" | "quota-evidence"

export type InvoiceRailFocusRequest = Readonly<{
    target: InvoiceRailFocusTarget
    seq: number
}>

function usePulseTarget(
    focusTarget: InvoiceRailFocusRequest | null | undefined,
    expectedTarget: InvoiceRailFocusTarget,
    elementId: string,
) {
    const [pulseSeq, setPulseSeq] = useState<number>()

    useEffect(() => {
        if (!focusTarget || focusTarget.target !== expectedTarget) return
        setPulseSeq(focusTarget.seq)
        const reducedMotion = window.matchMedia?.(
            "(prefers-reduced-motion: reduce)",
        ).matches
        const frame = window.requestAnimationFrame(() => {
            const element = document.getElementById(elementId)
            element?.focus({ preventScroll: true })
            element?.scrollIntoView({
                behavior: reducedMotion ? "instant" : "smooth",
                block: "center",
            })
        })
        const timer = window.setTimeout(
            () => setPulseSeq(undefined),
            PULSE_DURATION_MS,
        )
        return () => {
            window.cancelAnimationFrame(frame)
            window.clearTimeout(timer)
        }
    }, [elementId, expectedTarget, focusTarget])

    return pulseSeq
}

function recordStatusTone(status: string): StatusTone {
    const normalized = status.trim()
    if (normalized === "已冲正" || normalized === "已红冲") return "void"
    if (normalized === "红票" || normalized === "已退回") return "warning"
    if (
        normalized === "已登记" ||
        normalized === "蓝票" ||
        normalized === "已批准" ||
        normalized === "已开票" ||
        normalized === "已生效"
    ) {
        return "success"
    }
    if (normalized === "审批中" || normalized === "待审批") return "info"
    return "neutral"
}

function formatTaxRatePercent(raw?: string | null): string | undefined {
    const value = raw?.trim()
    if (!value) return undefined
    try {
        return multiplyFixed(value, "100", {
            leftMaxScale: 4,
            rightMaxScale: 0,
            outputScale: 1,
        })
    } catch {
        return undefined
    }
}

type SalesBasisEntry = Readonly<{
    key: string
    source: InvoiceSource
    frozen: boolean
    revision?: ApprovalSalesRevision
    view: "source-sales" | "current-source-sales"
}>

/**
 * 销项开票审批右轨「销售依据」页签（窄屏 / 抽屉同步复用）：
 * - 对齐付款申请审批 `PaymentSourceDocumentsRail` 视觉语法；
 * - 优先消费服务端已下发的结构化 `ApprovalSalesRevision` 明细（精确两位小数 + 税率/税额），
 *   彻底替代「数量/金额与交期」失真表头；
 * - 提交后销售版本发生变更时，支持原地切换「提交时版本 / 当前生效版本」核对。
 */
export function InvoiceSalesBasisRail({
    instanceId,
    idPrefix,
    materials,
    materialsLoading = false,
    materialsError,
    review,
    onRetryMaterials,
    onPreview,
    focusTarget,
}: {
    instanceId: string
    idPrefix: string
    materials?: ApprovalMaterials
    materialsLoading?: boolean
    materialsError?: unknown
    review?: InvoiceApprovalReview
    onRetryMaterials?: () => void
    onPreview: (target: WorkspacePaperTarget) => void
    focusTarget?: InvoiceRailFocusRequest | null
}) {
    const { sourceWarnings } = invoiceApprovalRisks(review)
    const warningsId = `${idPrefix}-source-warnings`
    const warningsPulse = usePulseTarget(
        focusTarget,
        "source-warnings",
        warningsId,
    )

    const submittedSales = materials?.display.source_sales ?? []
    const currentBasis = materials?.current_sales_basis
    const showCurrent = Boolean(
        currentBasis &&
        (!submittedSales.length ||
            submittedSales.some(
                (source) =>
                    source.revision_id !== currentBasis.source.revision_id,
            )),
    )

    const entries: SalesBasisEntry[] = [
        ...submittedSales.map((source) => ({
            key: `submitted:${source.revision_id}`,
            source,
            frozen: true,
            revision: resolveInvoiceSalesRevision(
                materials,
                source.revision_id,
            ),
            view: "source-sales" as const,
        })),
        ...(showCurrent && currentBasis
            ? [
                  {
                      key: `current:${currentBasis.source.revision_id}`,
                      source: currentBasis.source,
                      frozen: false,
                      revision: currentBasis.sales_order.revision,
                      view: "current-source-sales" as const,
                  },
              ]
            : []),
    ]

    const [selectedKey, setSelectedKey] = useState<string>()
    const active =
        entries.find((entry) => entry.key === selectedKey) ?? entries[0]

    const hasStructuredLines = Boolean(
        entries.some(
            (entry) => (entry.revision?.commercial_lines.length ?? 0) > 0,
        ),
    )
    const { names: unitNames } = useProductUnitNames([], hasStructuredLines)

    if (materialsLoading && !materials) {
        return (
            <p
                role="status"
                className="flex items-center justify-center gap-2 py-6 text-xs text-muted-foreground"
            >
                <Spinner />
                正在读取来源销售单依据…
            </p>
        )
    }

    if (materialsError && !materials) {
        return (
            <BusinessFailureState
                id={`${idPrefix}-sales-basis-retry`}
                title="销售依据读取失败"
                error={materialsError}
                onRetry={onRetryMaterials}
            />
        )
    }

    const activeSource = active?.source
    const activeRevision = active?.revision
    const salesFields = new Map(
        activeSource?.source.extra_sections.map(({ label, value }) => [
            label,
            value.trim(),
        ]),
    )
    const customerName =
        displayName(activeRevision?.customer_name) ??
        displayName(activeSource?.source.customer)
    const rawContract =
        activeRevision?.contract_no?.trim() ||
        salesFields.get("合同编号")?.trim()
    const contractNo =
        rawContract &&
        !["无", "未关联合同", "无合同", "—"].includes(rawContract)
            ? rawContract
            : undefined
    const sellerEntity =
        displayName(activeRevision?.settlement_party_name) ??
        displayName(salesFields.get("我方开票主体"))
    const paymentTerm =
        activeRevision?.payment_term_name?.trim() ||
        salesFields.get("付款条件") ||
        undefined
    const invoiceType =
        activeRevision?.invoice_type?.trim() ||
        salesFields.get("开票要求") ||
        undefined
    const taxPointLabel = activeRevision?.tax_point
        ? approvalSalesTaxPoint(activeRevision.tax_point)
        : undefined
    const salesOwner = displayName(review?.sales_owner)
    const businessRemark =
        activeRevision?.business_remark?.trim() ||
        salesFields.get("业务说明") ||
        undefined
    const submittedReceivable = normalizeInvoiceMoneyLabel(
        salesFields.get("提交时本笔应收"),
    )
    const grossTotal =
        activeRevision?.gross_amount ??
        normalizeInvoiceMoneyLabel(activeSource?.source.amount_label)
    const openPaper = (entry: SalesBasisEntry) =>
        onPreview({
            kind: "approval_snapshot",
            objectId: instanceId,
            materialsView: entry.view,
            sourceRevisionId: entry.source.revision_id,
        })

    return (
        <div
            data-slot="invoice-sales-basis-rail"
            className="min-w-0 space-y-3.5"
        >
            {sourceWarnings.length > 0 ? (
                <section
                    id={warningsId}
                    tabIndex={-1}
                    aria-label="销售依据与票税资料异常"
                    className={cn(
                        "scroll-mt-16 space-y-1.5 rounded-r-md border-l-2 border-l-warning bg-warning-soft/75 px-3 py-2 text-xs text-warning-soft-foreground outline-none transition-colors",
                        warningsPulse != null &&
                            "ring-1 ring-info-border motion-safe:animate-pulse",
                    )}
                >
                    <p className="flex items-center gap-1.5 font-medium">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-3.5 shrink-0"
                        />
                        <span>销售依据与票税资料异常</span>
                    </p>
                    <ul className="list-disc space-y-0.5 pl-5 wrap-anywhere">
                        {sourceWarnings.map((warning) => (
                            <li key={warning}>{warning}</li>
                        ))}
                    </ul>
                </section>
            ) : null}

            {!active || !activeSource ? (
                <div className="rounded-lg bg-surface-sunken/70 px-3 py-5 text-center text-xs text-muted-foreground">
                    {materials?.current_sales_basis_error ??
                        "暂无可对照的来源销售单依据。"}
                </div>
            ) : (
                <>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        {entries.length > 1 ? (
                            <div
                                role="group"
                                aria-label="切换销售单版本"
                                className="inline-flex flex-wrap items-center rounded-md bg-surface-sunken p-0.5"
                            >
                                {entries.map((entry) => {
                                    const isSelected = entry.key === active.key
                                    const label = `${entry.frozen ? "提交时" : "当前生效"} V${entry.source.revision_no}`
                                    return (
                                        <button
                                            key={entry.key}
                                            id={`${idPrefix}-select-${toAutomationIdSegment(entry.key)}`}
                                            type="button"
                                            aria-pressed={isSelected}
                                            onClick={() =>
                                                setSelectedKey(entry.key)
                                            }
                                            className={cn(
                                                "num cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                                                isSelected
                                                    ? "bg-card text-foreground shadow-xs"
                                                    : "text-muted-foreground hover:text-foreground",
                                            )}
                                        >
                                            {label}
                                        </button>
                                    )
                                })}
                            </div>
                        ) : (
                            <span className="text-xs font-medium text-muted-foreground">
                                {active.frozen
                                    ? "提交时锁定销售单"
                                    : "当前生效销售单"}
                            </span>
                        )}
                        <Button
                            id={`${idPrefix}-sales-open-paper`}
                            type="button"
                            variant="ghost"
                            size="xs"
                            className={detailWorkspaceStyles.quietButton}
                            onClick={() => openPaper(active)}
                        >
                            <Maximize2Icon aria-hidden="true" />
                            纸质预览
                        </Button>
                    </div>

                    <div className="space-y-2.5 rounded-lg bg-surface-sunken p-3">
                        <div className="space-y-1">
                            <div className="flex flex-wrap items-center gap-1.5">
                                <span className="num select-all text-body-compact font-semibold text-foreground">
                                    {invoiceSourceNumber(activeSource)}
                                </span>
                                <Badge variant="neutral" className="num">
                                    V{activeSource.revision_no}
                                </Badge>
                                <StatusBadge
                                    tone={active.frozen ? "neutral" : "info"}
                                    label={
                                        active.frozen
                                            ? "提交时版本"
                                            : "当前生效版本"
                                    }
                                />
                                {review?.sales_status ? (
                                    <StatusBadge
                                        tone={recordStatusTone(
                                            review.sales_status,
                                        )}
                                        label={review.sales_status}
                                    />
                                ) : null}
                                {review?.fulfillment_status ? (
                                    <StatusBadge
                                        tone="neutral"
                                        label={review.fulfillment_status}
                                    />
                                ) : null}
                            </div>
                            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                                {customerName ? (
                                    <span className="font-medium text-foreground">
                                        {customerName}
                                    </span>
                                ) : null}
                                {contractNo ? (
                                    <span className="num inline-flex items-center gap-1 text-tiny text-muted-foreground">
                                        <FileCheck2Icon
                                            aria-hidden="true"
                                            className="size-3 shrink-0"
                                        />
                                        {contractNo}
                                    </span>
                                ) : (
                                    <Badge variant="neutral">无合同</Badge>
                                )}
                            </div>
                        </div>

                        <dl className="grid grid-cols-2 gap-x-4 gap-y-2 border-t border-border/60 pt-2.5 text-xs">
                            <div>
                                <dt className="text-tiny text-muted-foreground">
                                    我方开票主体
                                </dt>
                                <dd className="mt-0.5 font-medium wrap-anywhere text-foreground">
                                    {sellerEntity ?? "—"}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-tiny text-muted-foreground">
                                    负责销售
                                </dt>
                                <dd className="mt-0.5 text-foreground">
                                    {salesOwner ?? "—"}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-tiny text-muted-foreground">
                                    付款条件
                                </dt>
                                <dd className="mt-0.5 text-foreground">
                                    {paymentTerm ?? "—"}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-tiny text-muted-foreground">
                                    开票要求
                                </dt>
                                <dd className="num mt-0.5 text-foreground">
                                    {invoiceType ?? "—"}
                                    {taxPointLabel && taxPointLabel !== "—"
                                        ? ` · ${taxPointLabel}`
                                        : ""}
                                </dd>
                            </div>
                            {submittedReceivable ? (
                                <div className="col-span-2 flex items-baseline justify-between gap-2 border-t border-border/60 pt-2">
                                    <dt className="text-tiny text-muted-foreground">
                                        提交时本笔应收
                                    </dt>
                                    <dd className="num font-semibold text-foreground">
                                        <MoneyValue
                                            value={submittedReceivable}
                                            display="exact"
                                        />
                                    </dd>
                                </div>
                            ) : null}
                        </dl>

                        {businessRemark ? (
                            <div className="flex items-start gap-2 rounded-r-md border-l-2 border-info bg-info-soft/30 px-2.5 py-1.5 text-xs">
                                <MessageSquareTextIcon
                                    aria-hidden="true"
                                    className="mt-0.5 size-3.5 shrink-0 text-info-soft-foreground"
                                />
                                <p className="min-w-0 whitespace-pre-wrap wrap-anywhere text-foreground/90">
                                    <span className="font-medium text-info-soft-foreground">
                                        销售备注：
                                    </span>
                                    {businessRemark}
                                </p>
                            </div>
                        ) : null}
                    </div>

                    <section aria-label="销售成交明细" className="space-y-2">
                        <div className="flex items-center justify-between gap-2">
                            <h3 className="text-xs font-semibold text-foreground">
                                销售成交明细
                            </h3>
                            <span className="num text-tiny text-muted-foreground">
                                共{" "}
                                {activeRevision
                                    ? activeRevision.commercial_lines.length
                                    : activeSource.source.lines.length +
                                      activeSource.source.more_count}{" "}
                                项
                            </span>
                        </div>

                        {activeRevision &&
                        activeRevision.commercial_lines.length > 0 ? (
                            <>
                                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                                    {activeRevision.commercial_lines.map(
                                        (line) => {
                                            const isVoucher =
                                                line.card_count != null &&
                                                line.face_value != null
                                            const unitLabel = approvalSalesUnit(
                                                line,
                                                isVoucher,
                                                unitNames,
                                            )
                                            const taxPercent =
                                                formatTaxRatePercent(
                                                    line.sales_tax_rate,
                                                )
                                            return (
                                                <li
                                                    key={line.id}
                                                    className="space-y-1 p-2.5 text-xs"
                                                >
                                                    <div className="flex items-start justify-between gap-2">
                                                        <div className="min-w-0 flex-1">
                                                            <p className="font-medium wrap-anywhere text-foreground">
                                                                <span className="num mr-1.5 text-tiny text-muted-foreground">
                                                                    #
                                                                    {
                                                                        line.line_no
                                                                    }
                                                                </span>
                                                                {
                                                                    line.item_name_snapshot
                                                                }
                                                            </p>
                                                            {line.spec_snapshot ? (
                                                                <p className="text-tiny text-muted-foreground">
                                                                    {
                                                                        line.spec_snapshot
                                                                    }
                                                                </p>
                                                            ) : null}
                                                        </div>
                                                        <span className="num shrink-0 font-semibold text-foreground">
                                                            <MoneyValue
                                                                value={
                                                                    line.gross_amount
                                                                }
                                                                display="exact"
                                                            />
                                                        </span>
                                                    </div>
                                                    <div className="num flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 text-tiny text-muted-foreground">
                                                        <span>
                                                            {isVoucher ? (
                                                                <>
                                                                    {
                                                                        line.card_count
                                                                    }{" "}
                                                                    张 · 面值{" "}
                                                                    <MoneyValue
                                                                        value={
                                                                            line.face_value
                                                                        }
                                                                        display="exact"
                                                                    />
                                                                </>
                                                            ) : (
                                                                <>
                                                                    {line.quantity !=
                                                                    null ? (
                                                                        <QuantityValue
                                                                            value={
                                                                                line.quantity
                                                                            }
                                                                            unit={
                                                                                unitLabel
                                                                            }
                                                                        />
                                                                    ) : (
                                                                        "—"
                                                                    )}
                                                                    {line.unit_price_gross ? (
                                                                        <>
                                                                            {
                                                                                " × "
                                                                            }
                                                                            <MoneyValue
                                                                                value={
                                                                                    line.unit_price_gross
                                                                                }
                                                                                display="exact"
                                                                            />
                                                                        </>
                                                                    ) : null}
                                                                </>
                                                            )}
                                                        </span>
                                                        <span>
                                                            {taxPercent !=
                                                            null ? (
                                                                <>
                                                                    税率{" "}
                                                                    <RateValue
                                                                        value={
                                                                            taxPercent
                                                                        }
                                                                        precision={
                                                                            1
                                                                        }
                                                                        className="text-muted-foreground"
                                                                    />
                                                                    {" · "}
                                                                </>
                                                            ) : null}
                                                            税额{" "}
                                                            <MoneyValue
                                                                value={
                                                                    line.tax_amount
                                                                }
                                                                display="exact"
                                                            />
                                                        </span>
                                                    </div>
                                                </li>
                                            )
                                        },
                                    )}
                                </ul>
                                <div className="space-y-1 rounded-lg bg-surface-sunken px-3 py-2.5 text-xs">
                                    <div className="num flex flex-wrap items-center justify-between gap-2 text-tiny text-muted-foreground">
                                        <span>
                                            不含税{" "}
                                            <MoneyValue
                                                value={
                                                    activeRevision.net_amount
                                                }
                                                display="exact"
                                            />
                                        </span>
                                        <span>
                                            税额{" "}
                                            <MoneyValue
                                                value={
                                                    activeRevision.tax_amount
                                                }
                                                display="exact"
                                            />
                                        </span>
                                    </div>
                                    <div className="flex items-baseline justify-between gap-2">
                                        <span className="font-medium text-muted-foreground">
                                            销售含税总额
                                        </span>
                                        <span className="num text-body-compact font-semibold text-foreground">
                                            <MoneyValue
                                                value={
                                                    activeRevision.gross_amount
                                                }
                                                display="exact"
                                            />
                                        </span>
                                    </div>
                                </div>
                            </>
                        ) : activeSource.source.lines.length > 0 ? (
                            <>
                                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                                    {activeSource.source.lines.map(
                                        (line, index) => (
                                            <li
                                                key={`${index}:${line.title}`}
                                                className="space-y-1 p-2.5 text-xs"
                                            >
                                                <p className="font-medium wrap-anywhere text-foreground">
                                                    <span className="num mr-1.5 text-tiny text-muted-foreground">
                                                        #{index + 1}
                                                    </span>
                                                    {line.title}
                                                </p>
                                                <div className="num flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 text-tiny text-muted-foreground">
                                                    <span>
                                                        {line.quantity ?? "—"}
                                                    </span>
                                                    <span>
                                                        {line.due_label ?? "—"}
                                                    </span>
                                                </div>
                                            </li>
                                        ),
                                    )}
                                </ul>
                                {grossTotal ? (
                                    <div className="flex items-baseline justify-between gap-2 rounded-lg bg-surface-sunken px-3 py-2.5 text-xs">
                                        <span className="font-medium text-muted-foreground">
                                            销售含税总额
                                        </span>
                                        <span className="num text-body-compact font-semibold text-foreground">
                                            <MoneyValue
                                                value={grossTotal}
                                                display="exact"
                                            />
                                        </span>
                                    </div>
                                ) : null}
                            </>
                        ) : (
                            <div className="rounded-lg bg-surface-sunken/70 px-3 py-4 text-center text-xs text-muted-foreground">
                                未记录销售明细
                            </div>
                        )}
                    </section>
                </>
            )}
        </div>
    )
}

/**
 * 销项开票审批右轨「票款与占用」页签（窄屏 / 抽屉同步复用）：
 * - 统一承载实时核对时间与刷新、开票额度构成、占用额度的开票申请、关联回款与已开发票记录；
 * - 窄轨列表行排布（对齐 `RequestReviewHistoryRail`），彻底消除 5 列等宽挤压导致长单号折 4 行的问题。
 */
export function InvoiceFinanceRail({
    idPrefix,
    review,
    loading = false,
    fetching = false,
    error,
    onRefresh,
    focusTarget,
}: {
    idPrefix: string
    review?: InvoiceApprovalReview
    loading?: boolean
    fetching?: boolean
    error?: unknown
    onRefresh?: () => void
    focusTarget?: InvoiceRailFocusRequest | null
}) {
    const quotaId = `${idPrefix}-quota-evidence`
    const quotaPulse = usePulseTarget(focusTarget, "quota-evidence", quotaId)

    if (loading && !review) {
        return (
            <p
                role="status"
                className="flex items-center justify-center gap-2 py-6 text-xs text-muted-foreground"
            >
                <Spinner />
                正在读取开票额度与票款记录…
            </p>
        )
    }

    if (error && !review) {
        return (
            <BusinessFailureState
                id={`${idPrefix}-finance-retry`}
                title="票款核对依据读取失败"
                error={error}
                onRetry={onRefresh}
            />
        )
    }

    if (!review) {
        return (
            <div className="rounded-lg bg-surface-sunken/70 px-3 py-5 text-center text-xs text-muted-foreground">
                票款与占用记录暂未取得。
            </div>
        )
    }

    const { shortage, quotaWarnings } = invoiceApprovalRisks(review)
    const quota = invoiceApprovalQuota(review)
    const readAt = displayUnixSeconds(review.read_at)
    const availablePositive = (() => {
        if (shortage) return false
        try {
            return compareDecimal(review.amounts.available, "0", 2) > 0
        } catch {
            return false
        }
    })()

    return (
        <section
            data-slot="invoice-finance-rail"
            aria-label="票款与开票额度占用"
            className="min-w-0 space-y-4"
        >
            <div className="space-y-1 border-b border-border/60 pb-2.5">
                <p
                    className="num truncate text-xs font-medium text-foreground"
                    title={review.account_label}
                >
                    {review.account_label}
                </p>
                <div className="flex items-center justify-between gap-2">
                    {readAt ? (
                        <time
                            className="num text-tiny text-muted-foreground"
                            dateTime={readAt.dateTime}
                        >
                            核对于 {readAt.label}
                        </time>
                    ) : (
                        <span />
                    )}
                    {onRefresh ? (
                        <Button
                            id={`${idPrefix}-refresh-finance`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            className={cn(
                                detailWorkspaceStyles.inlineLinkButton,
                                "h-control-xs shrink-0 px-1.5 text-xs",
                            )}
                            disabled={fetching}
                            onClick={onRefresh}
                        >
                            <RefreshCwIcon
                                aria-hidden="true"
                                className={cn(
                                    fetching && "motion-safe:animate-spin",
                                )}
                            />
                            刷新票款
                        </Button>
                    ) : null}
                </div>
            </div>

            <section
                id={quotaId}
                tabIndex={-1}
                aria-label="开票额度构成"
                className={cn(
                    "scroll-mt-16 space-y-2.5 rounded-lg outline-none transition-colors",
                    quotaPulse != null &&
                        "-mx-1.5 bg-info-soft/25 p-1.5 ring-1 ring-info-border motion-safe:animate-pulse",
                )}
            >
                <div className="flex items-baseline justify-between gap-2">
                    <h3 className="text-xs font-semibold text-foreground">
                        开票额度构成
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        未回款{" "}
                        <MoneyValue value={review.open_total} display="exact" />
                    </span>
                </div>

                {shortage ? (
                    <div
                        role="status"
                        className="space-y-1 rounded-r-md border-l-2 border-l-destructive bg-destructive-soft/65 px-2.5 py-2 text-xs text-destructive-soft-foreground"
                    >
                        <p className="num font-medium">
                            当前开票占用超额{" "}
                            <MoneyValue
                                value={shortage}
                                display="exact"
                                inheritColor
                            />
                        </p>
                        {quotaWarnings.length > 0 ? (
                            <ul className="list-disc space-y-0.5 pl-4 wrap-anywhere">
                                {quotaWarnings.map((warning) => (
                                    <li key={warning}>{warning}</li>
                                ))}
                            </ul>
                        ) : null}
                    </div>
                ) : null}

                <div className="space-y-2.5 rounded-lg bg-surface-sunken p-3">
                    <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
                        <QuotaMetric
                            label="可开票总额"
                            value={review.invoiceable_total}
                        />
                        <QuotaMetric
                            label="已开票净额"
                            value={review.invoiced_total}
                        />
                        <QuotaMetric
                            label="其他审批中占用"
                            value={review.amounts.other_pending}
                        />
                        <QuotaMetric
                            label="其他已批准待开票"
                            value={review.amounts.other_approved}
                        />
                        <QuotaMetric
                            label="本次有效占用"
                            value={review.amounts.current_reserved}
                        />
                        <div>
                            <dt className="text-tiny text-muted-foreground">
                                {shortage ? "超额" : "扣除本次后可再申请"}
                            </dt>
                            <dd
                                className={cn(
                                    "num mt-0.5 text-body-compact font-semibold",
                                    shortage
                                        ? "text-destructive-soft-foreground"
                                        : availablePositive
                                          ? "text-success-soft-foreground"
                                          : "text-foreground",
                                )}
                            >
                                <MoneyValue
                                    value={shortage ?? review.amounts.available}
                                    display="exact"
                                    inheritColor
                                />
                            </dd>
                        </div>
                    </dl>
                    <p className="border-t border-border/60 pt-2 text-tiny text-muted-foreground">
                        可开票总额扣除已开票净额与全部有效占用，余额为负时计为超额；已批准申请按未开票部分占用。
                    </p>
                </div>
            </section>

            <section
                aria-label="占用额度的开票申请"
                className="space-y-2 border-t border-border/60 pt-3"
            >
                <div className="flex items-baseline justify-between gap-2">
                    <h3 className="text-xs font-semibold text-foreground">
                        占用额度的开票申请
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        {review.request_count > review.requests.length
                            ? `展示 ${review.requests.length} / ${review.request_count} 笔`
                            : `${review.request_count} 笔`}
                    </span>
                </div>
                {review.requests.length > 0 ? (
                    <>
                        <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                            {review.requests.map((row) => (
                                <li
                                    key={row.request_no}
                                    className={cn(
                                        "space-y-1.5 p-2.5 text-xs",
                                        row.is_current && "bg-info-soft/25",
                                    )}
                                >
                                    <div className="flex items-baseline justify-between gap-2">
                                        <span
                                            className="num min-w-0 flex-1 truncate select-all text-body-compact font-medium text-foreground"
                                            title={row.request_no}
                                        >
                                            {row.request_no}
                                        </span>
                                        <span className="num shrink-0 text-body-compact font-semibold text-foreground">
                                            <MoneyValue
                                                value={row.amount}
                                                display="exact"
                                            />
                                        </span>
                                    </div>
                                    <div className="num flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-tiny text-muted-foreground">
                                        <span className="inline-flex flex-wrap items-center gap-1.5">
                                            {row.is_current ? (
                                                <StatusBadge
                                                    tone="info"
                                                    label="本次申请"
                                                />
                                            ) : null}
                                            <StatusBadge
                                                tone={recordStatusTone(
                                                    row.status,
                                                )}
                                                label={row.status}
                                            />
                                            <span>
                                                {displayUnixDate(
                                                    row.created_at,
                                                )}
                                            </span>
                                        </span>
                                        <span>
                                            已开{" "}
                                            <MoneyValue
                                                value={row.invoiced_amount}
                                                display="exact"
                                            />
                                        </span>
                                    </div>
                                </li>
                            ))}
                        </ul>
                        <div className="flex items-baseline justify-between gap-2 rounded-lg bg-surface-sunken px-3 py-2 text-xs">
                            <span className="text-muted-foreground">
                                有效占用合计（尚未开票部分）
                            </span>
                            <span className="num font-semibold text-foreground">
                                <MoneyValue
                                    value={quota.reserved}
                                    display="exact"
                                />
                            </span>
                        </div>
                    </>
                ) : (
                    <RailEmptyState
                        title="暂无占用额度的开票申请"
                        description="本笔应收当前没有审批中或待开票的额度占用记录。"
                    />
                )}
            </section>

            <RailRecordListSection
                title="关联回款记录"
                records={review.records.receipts}
                totalCount={review.records.receipt_count}
                totalLabel="本笔已核销回款"
                totalAmount={review.settled_total}
                headerHint={
                    <>
                        未回款{" "}
                        <MoneyValue value={review.open_total} display="exact" />
                    </>
                }
                emptyTitle="本笔应收暂无已登记回款"
                emptyDescription="回款按本笔应收核销金额统计，开票时点请核对合同约定。"
            />

            <RailRecordListSection
                title="已开发票记录"
                records={review.records.invoices}
                totalCount={review.records.invoice_count}
                totalLabel="本笔已开票净额"
                totalAmount={review.invoiced_total}
                emptyTitle="本笔应收暂无已开发票"
                emptyDescription="尚无已登记的蓝票或红字发票记录。"
            />
        </section>
    )
}

function QuotaMetric({ label, value }: { label: string; value: string }) {
    return (
        <div>
            <dt className="text-tiny text-muted-foreground">{label}</dt>
            <dd className="num mt-0.5 text-body-compact font-medium text-foreground">
                <MoneyValue value={value} display="exact" />
            </dd>
        </div>
    )
}

function RailRecordListSection({
    title,
    records,
    totalCount,
    totalLabel,
    totalAmount,
    headerHint,
    emptyTitle,
    emptyDescription,
}: {
    title: string
    records: readonly InvoiceReviewRecord[]
    totalCount: number
    totalLabel: string
    totalAmount: string
    headerHint?: ReactNode
    emptyTitle: string
    emptyDescription: string
}) {
    return (
        <section
            aria-label={title}
            className="space-y-2 border-t border-border/60 pt-3"
        >
            <div className="flex flex-wrap items-baseline justify-between gap-2">
                <h3 className="text-xs font-semibold text-foreground">
                    {title}
                </h3>
                <span className="num text-tiny text-muted-foreground">
                    {totalCount > records.length
                        ? `展示 ${records.length} / ${totalCount} 笔`
                        : `${totalCount} 笔`}
                    {headerHint ? (
                        <>
                            {" · "}
                            {headerHint}
                        </>
                    ) : null}
                </span>
            </div>

            {records.length > 0 ? (
                <>
                    <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                        {records.map((row, index) => (
                            <li
                                key={`${row.number}:${row.date}:${index}`}
                                className="space-y-1 p-2.5 text-xs"
                            >
                                <div className="flex items-start justify-between gap-2">
                                    <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
                                        <span className="num select-all text-body-compact font-medium break-all text-foreground">
                                            {row.number}
                                        </span>
                                        <StatusBadge
                                            tone={recordStatusTone(row.status)}
                                            label={row.status}
                                        />
                                    </div>
                                    <span className="num shrink-0 text-body-compact font-semibold text-foreground">
                                        <MoneyValue
                                            value={row.amount}
                                            display="exact"
                                        />
                                    </span>
                                </div>
                                <p className="num text-tiny text-muted-foreground">
                                    {displayDateString(row.date)}
                                </p>
                            </li>
                        ))}
                    </ul>
                    <div className="flex items-baseline justify-between gap-2 rounded-lg bg-surface-sunken px-3 py-2 text-xs">
                        <span className="text-muted-foreground">
                            {totalLabel}
                        </span>
                        <span className="num font-semibold text-foreground">
                            <MoneyValue value={totalAmount} display="exact" />
                        </span>
                    </div>
                </>
            ) : (
                <RailEmptyState
                    title={emptyTitle}
                    description={emptyDescription}
                />
            )}
        </section>
    )
}

function RailEmptyState({
    title,
    description,
}: {
    title: string
    description: string
}) {
    return (
        <div className="space-y-0.5 rounded-lg bg-surface-sunken/70 px-3 py-3 text-center">
            <p className="text-xs font-medium text-foreground/85">{title}</p>
            <p className="text-tiny text-muted-foreground">{description}</p>
        </div>
    )
}

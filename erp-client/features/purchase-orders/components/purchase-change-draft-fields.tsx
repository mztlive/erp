"use client"

import { useProductUnitNames } from "@/hooks/use-product-unit-names"

import {
    blockedChangeOrderSections,
    ChangeOrderBlockers,
    DetailFormGrid,
    MoneyChangePhrase,
    MoneyValue,
} from "@/components/business"
import {
    paymentTermLabel,
    SUPPLIER_PAYMENT_TERM_OPTIONS,
} from "@/lib/business-options"
import { compareDecimal, subtractFixed } from "@/lib/fixed-decimal"
import type { PurchaseChangeDraft } from "../api/purchase-change-draft"
import {
    purchaseChangeTotal,
    type PurchaseChangeDeliveryOptions,
} from "../lib/purchase-change-draft"
import type { PurchaseChangeDraftFormApi } from "../lib/purchase-change-draft-form-types"
import { PurchaseChangeLineItems } from "./purchase-change-line-items"

/** 改单正文：纯白细线分区——采购明细与交付 → 商业条款与变更说明。 */
export function PurchaseChangeDraftFields({
    form,
    id,
    draft,
    options,
    disabled,
    occurredExpenseIds,
    paidAmount,
}: {
    form: PurchaseChangeDraftFormApi
    id: string
    draft: PurchaseChangeDraft
    options: PurchaseChangeDeliveryOptions
    disabled: boolean
    occurredExpenseIds: ReadonlySet<string>
    paidAmount?: string
}) {
    const { names } = useProductUnitNames(
        draft.lines.map((line) => line.sku_id),
        draft.lines.length > 0,
    )
    const paymentOptions = SUPPLIER_PAYMENT_TERM_OPTIONS.some(
        (option) => option.value === draft.payment_term_code,
    )
        ? SUPPLIER_PAYMENT_TERM_OPTIONS
        : [
              ...SUPPLIER_PAYMENT_TERM_OPTIONS,
              {
                  value: draft.payment_term_code,
                  label:
                      paymentTermLabel(draft.payment_term_code) ===
                      draft.payment_term_code
                          ? "原付款条件"
                          : paymentTermLabel(draft.payment_term_code),
              },
          ]
    const hasPaidFloor = (() => {
        if (!paidAmount) return false
        try {
            return compareDecimal(paidAmount, "0", 2) > 0
        } catch {
            return false
        }
    })()

    return (
        <div className="space-y-5">
            <PurchaseChangeLineItems
                unitNames={names}
                form={form}
                id={id}
                draft={draft}
                options={options}
                disabled={disabled}
                occurredExpenseIds={occurredExpenseIds}
            />

            <DetailFormGrid
                layout="stack"
                className="grid grid-cols-1 gap-x-6 gap-y-4 border-t border-border/60 pt-4 sm:grid-cols-[17rem_minmax(0,1fr)]"
            >
                <section
                    id={`${id}-terms`}
                    aria-labelledby={`${id}-terms-title`}
                    className="min-w-0 space-y-2.5"
                >
                    <h3
                        id={`${id}-terms-title`}
                        className="font-heading text-section-title font-semibold tracking-tight text-foreground"
                    >
                        商业条款
                    </h3>
                    <form.AppField name="paymentTermCode">
                        {(field) => (
                            <field.SelectField
                                id={`${id}-payment-term`}
                                label="付款条件"
                                required
                                disabled={disabled}
                                allowClear={false}
                                className="gap-1.5"
                                description={
                                    hasPaidFloor && paidAmount ? (
                                        <span className="num">
                                            本单已付款{" "}
                                            <MoneyValue
                                                value={paidAmount}
                                                emphasis="subtle"
                                                showHint={false}
                                            />
                                            ，改后总额不得低于已付款
                                        </span>
                                    ) : undefined
                                }
                                options={paymentOptions}
                            />
                        )}
                    </form.AppField>
                </section>

                <section
                    id={`${id}-explain`}
                    aria-labelledby={`${id}-explain-title`}
                    className="min-w-0 space-y-2.5"
                >
                    <h3
                        id={`${id}-explain-title`}
                        className="font-heading text-section-title font-semibold tracking-tight text-foreground"
                    >
                        变更说明
                    </h3>
                    <form.AppField name="reason">
                        {(field) => (
                            <field.TextareaField
                                id={`${id}-reason`}
                                label="变更原因"
                                placeholder="例如：供应商断货，本单减量，缺口改由其他供应商供应"
                                rows={2}
                                maxLength={500}
                                counterMode="chars"
                                className="gap-1.5"
                                textareaClassName="min-h-14 py-1.5"
                                required
                                disabled={disabled}
                            />
                        )}
                    </form.AppField>
                </section>
            </DetailFormGrid>
        </div>
    )
}

/** 页脚金额：变更后总额与相对当前生效版本的调整额；低于已付款时提示办理退款。 */
export function PurchaseChangeTotalSummary({
    form,
    baseAmount,
    paidAmount,
}: {
    form: PurchaseChangeDraftFormApi
    baseAmount: string
    /** 已付款金额；改后总额不得低于此金额。 */
    paidAmount?: string
}) {
    return (
        <form.Subscribe selector={(state) => state.values.lines}>
            {(lines) => {
                const total = purchaseChangeTotal(lines)
                let delta: string | null = null
                let belowPaid = false
                try {
                    if (total !== null) {
                        delta = subtractFixed(total, baseAmount || "0", {
                            maxScale: 2,
                            outputScale: 2,
                        })
                        belowPaid =
                            Boolean(paidAmount) &&
                            compareDecimal(total, paidAmount!, 2) < 0
                    }
                } catch {
                    /* 字段错误会标出未填写完整的行。 */
                }
                return (
                    <div className="min-w-0 space-y-0.5" aria-live="polite">
                        <div className="flex flex-wrap items-baseline gap-x-2.5">
                            <span className="text-xs text-muted-foreground">
                                变更后含税总额
                            </span>
                            <MoneyValue
                                value={total}
                                size="compact"
                                showHint={false}
                                unavailableReason={
                                    total === null ? "待填写完整" : undefined
                                }
                            />
                        </div>
                        <p className="text-xs text-muted-foreground">
                            当前生效{" "}
                            <MoneyValue
                                value={baseAmount || null}
                                emphasis="subtle"
                                showHint={false}
                            />
                            <MoneyChangePhrase delta={delta} />
                            {belowPaid && paidAmount ? (
                                <span className="ml-2 font-medium text-destructive">
                                    · 低于已付款{" "}
                                    <MoneyValue
                                        value={paidAmount}
                                        showHint={false}
                                        inheritColor
                                    />
                                    ，请先办理供应商退款
                                </span>
                            ) : null}
                        </p>
                    </div>
                )
            }}
        </form.Subscribe>
    )
}

const BLOCKER_SECTIONS = [
    ["lines", "采购明细"],
    ["delivery", "交付安排"],
    ["terms", "商业条款"],
    ["explain", "变更说明"],
] as const

function blockerSection(name: string) {
    if (name === "paymentTermCode") return "terms"
    if (name === "reason") return "explain"
    if (/^lines\[\d+\]\.(expectedDeliveryDate|deliveryRows)/.test(name))
        return "delivery"
    return "lines"
}

/** 提交按钮不可用时说明哪几块还没填好，点击跳到该块。 */
export function PurchaseChangeBlockers({
    form,
    id,
}: {
    form: PurchaseChangeDraftFormApi
    id: string
}) {
    return (
        <form.Subscribe
            selector={(state) =>
                state.canSubmit
                    ? ""
                    : blockedChangeOrderSections(
                          state.fieldMeta,
                          blockerSection,
                      )
            }
        >
            {(blocked) => (
                <ChangeOrderBlockers
                    id={id}
                    blocked={blocked}
                    sections={BLOCKER_SECTIONS}
                />
            )}
        </form.Subscribe>
    )
}

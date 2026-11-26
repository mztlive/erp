"use client"

import { DetailFormGrid, detailWorkspaceStyles } from "@/components/business"
import { toFieldErrors } from "@/components/form"
import { Button } from "@/components/ui/button"
import { DatePicker } from "@/components/ui/date-picker"
import { FieldError } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { RequiredMark } from "@/components/ui/required-mark"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { fullDeliveryAddress } from "@/lib/delivery-address"
import { compactFixed, compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type { PurchaseChangeDraftLine } from "../api/purchase-change-draft"
import type { PurchaseDeliveryLineOption } from "../api/purchase-delivery-options"
import {
    afterDueDates,
    deliveryRowExceedsAvailable,
    deliveryRowsMatchQuantity,
    deliveryRowsTotal,
    expectedDateAfterDue,
    removedDeliveryRows,
} from "../lib/delivery-adjustment"
import type { PurchaseChangeLineValues } from "../lib/purchase-change-draft"
import type { PurchaseChangeDraftFormApi } from "../lib/purchase-change-draft-form-types"
import type { PurchaseDeliveryAllocation } from "../types"

/**
 * 单行商品附带的交付安排：直接铺在纯白行内、以细左竖线收束，无套娃外框。
 * 预计交付日与收件分配紧随本商品，避免重复商品名与多层卡片。
 */
export function PurchaseChangeLineDeliveryBand({
    form,
    id,
    line,
    base,
    index,
    option,
    unit,
    disabled,
    isDeliveryAnchor,
}: {
    form: PurchaseChangeDraftFormApi
    id: string
    line: PurchaseChangeLineValues
    base: PurchaseChangeDraftLine | undefined
    index: number
    option: PurchaseDeliveryLineOption | undefined
    unit: string
    disabled: boolean
    /** 供页脚 blocker 跳转锚点定位（全表仅一处挂载）。 */
    isDeliveryAnchor: boolean
}) {
    const source = line.source
    const prefix = `${id}-line-${toAutomationIdSegment(line.lineKey)}`
    const dueDateLate = Boolean(
        option?.salesDueDate &&
        line.expectedDeliveryDate &&
        expectedDateAfterDue(line.expectedDeliveryDate, option.salesDueDate),
    )
    const dateChanged = Boolean(
        base?.expected_delivery_date &&
        line.expectedDeliveryDate.trim() !== base.expected_delivery_date,
    )
    const removedAddresses = option?.requiresAddresses
        ? removedDeliveryRows(option, source.delivery_allocations ?? [])
        : []

    return (
        <DetailFormGrid
            layout="stack"
            id={isDeliveryAnchor ? `${id}-delivery-title` : undefined}
            className="mt-2.5 space-y-2 border-l-2 border-grid pl-3"
        >
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1.5">
                    {option ? (
                        <label
                            htmlFor={`${prefix}-expected-date`}
                            className="text-xs font-medium text-foreground/75"
                        >
                            预计交付日
                            <RequiredMark />
                        </label>
                    ) : (
                        <span className="text-xs font-medium text-foreground/75">
                            预计交付日
                        </span>
                    )}

                    {option ? (
                        <form.AppField
                            name={`lines[${index}].expectedDeliveryDate`}
                        >
                            {(field) => {
                                const errors = toFieldErrors(
                                    field.state.meta.errors,
                                )
                                const isInvalid =
                                    errors.length > 0 &&
                                    (field.state.meta.isTouched ||
                                        field.state.meta.isDirty)
                                const errorId = `${prefix}-expected-date-error`
                                return (
                                    <div className="flex flex-wrap items-center gap-2">
                                        <DatePicker
                                            id={`${prefix}-expected-date`}
                                            name={field.name}
                                            size="sm"
                                            value={
                                                field.state.value || undefined
                                            }
                                            onValueChange={(next) => {
                                                field.handleChange(next ?? "")
                                                field.handleBlur()
                                            }}
                                            placeholder="选择交付日期"
                                            disabled={disabled}
                                            clearable={false}
                                            disabledDates={afterDueDates(
                                                option.salesDueDate,
                                            )}
                                            aria-invalid={
                                                isInvalid ||
                                                dueDateLate ||
                                                undefined
                                            }
                                            aria-describedby={
                                                isInvalid ? errorId : undefined
                                            }
                                            className={cn(
                                                "num w-36",
                                                dateChanged &&
                                                    !dueDateLate &&
                                                    "border-warning-border bg-warning-soft/30 ring-1 ring-warning-border/60",
                                            )}
                                        />
                                        <span
                                            className={cn(
                                                "num text-xs",
                                                dueDateLate
                                                    ? "font-medium text-destructive"
                                                    : "text-muted-foreground",
                                            )}
                                        >
                                            不晚于 {option.salesDueDate}
                                        </span>
                                        {dueDateLate ? (
                                            <Button
                                                id={`${prefix}-align-due-date`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={disabled}
                                                className={
                                                    detailWorkspaceStyles.inlineLinkButton
                                                }
                                                onClick={() =>
                                                    field.handleChange(
                                                        option.salesDueDate,
                                                    )
                                                }
                                            >
                                                调至销售期限
                                            </Button>
                                        ) : null}
                                        {dateChanged &&
                                        base?.expected_delivery_date ? (
                                            <span className="num text-tiny text-warning-soft-foreground">
                                                原 {base.expected_delivery_date}
                                            </span>
                                        ) : null}
                                        {isInvalid ? (
                                            <FieldError
                                                id={errorId}
                                                errors={errors}
                                            />
                                        ) : null}
                                    </div>
                                )
                            }}
                        </form.AppField>
                    ) : (
                        <span className="num text-xs text-foreground">
                            {source.expected_delivery_date ?? "—"}
                        </span>
                    )}
                </div>

                {option?.requiresAddresses ? (
                    <DeliveryAllocationHeaderSummary
                        id={`${prefix}-delivery`}
                        option={option}
                        rows={line.deliveryRows}
                        quantity={line.quantity}
                        unit={unit}
                        disabled={disabled}
                        onAlignSingle={(aligned) =>
                            form.setFieldValue(
                                `lines[${index}].deliveryRows`,
                                aligned,
                            )
                        }
                    />
                ) : null}
            </div>

            {option?.requiresAddresses ? (
                <form.AppField name={`lines[${index}].deliveryRows`}>
                    {(field) => {
                        const rows: PurchaseDeliveryAllocation[] =
                            field.state.value
                        const matches = deliveryRowsMatchQuantity(
                            rows,
                            line.quantity,
                        )
                        const fieldErrors = toFieldErrors(
                            field.state.meta.errors,
                        )
                        return (
                            <section
                                id={`${prefix}-delivery`}
                                aria-label={`${source.product_name ?? "商品"} 收件分配`}
                                className="space-y-1.5"
                            >
                                <ul className="divide-y divide-grid/70 border-t border-grid/70">
                                    {rows.map((row) => {
                                        const key = toAutomationIdSegment(
                                            `${row.recipient}-${row.phone}-${row.region_code}-${row.address}`,
                                        )
                                        const available = option.addresses.find(
                                            (address) =>
                                                address.recipient ===
                                                    row.recipient &&
                                                address.phone === row.phone &&
                                                address.region_code ===
                                                    row.region_code &&
                                                address.address === row.address,
                                        )?.availableQuantity
                                        const exceeds =
                                            deliveryRowExceedsAvailable(
                                                row,
                                                option,
                                            )
                                        return (
                                            <li
                                                key={key}
                                                className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 py-1.5 text-xs last:pb-0"
                                            >
                                                <div className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-1.5 gap-y-0.5 break-words">
                                                    <span className="font-medium text-foreground">
                                                        {row.recipient}
                                                    </span>
                                                    <span className="num text-muted-foreground">
                                                        {row.phone}
                                                    </span>
                                                    <span
                                                        aria-hidden="true"
                                                        className="text-muted-foreground/40"
                                                    >
                                                        ·
                                                    </span>
                                                    <span className="text-muted-foreground">
                                                        {fullDeliveryAddress(
                                                            row,
                                                        )}
                                                    </span>
                                                </div>
                                                <div className="flex shrink-0 items-center gap-2">
                                                    <Input
                                                        id={`${prefix}-delivery-${key}-quantity`}
                                                        size="sm"
                                                        className="num w-20 text-right"
                                                        inputMode="decimal"
                                                        value={row.quantity}
                                                        disabled={disabled}
                                                        aria-label={`${fullDeliveryAddress(row)} 交付数量`}
                                                        aria-invalid={
                                                            exceeds ||
                                                            !matches ||
                                                            undefined
                                                        }
                                                        onChange={(event) =>
                                                            field.handleChange(
                                                                rows.map(
                                                                    (item) =>
                                                                        item ===
                                                                        row
                                                                            ? {
                                                                                  ...item,
                                                                                  quantity:
                                                                                      event
                                                                                          .target
                                                                                          .value,
                                                                              }
                                                                            : item,
                                                                ),
                                                            )
                                                        }
                                                    />
                                                    <span
                                                        className={cn(
                                                            "num w-14 text-right text-xs",
                                                            exceeds
                                                                ? "font-medium text-destructive"
                                                                : "text-muted-foreground",
                                                        )}
                                                    >
                                                        最多{" "}
                                                        {available
                                                            ? compactFixed(
                                                                  available,
                                                              )
                                                            : "0"}
                                                    </span>
                                                </div>
                                            </li>
                                        )
                                    })}
                                </ul>

                                {removedAddresses.length > 0 ? (
                                    <p className="text-xs text-muted-foreground">
                                        以下原收件地址已不在销售收件资料中，保存后移除：
                                        {removedAddresses
                                            .map(
                                                (row) =>
                                                    `${row.recipient} · ${fullDeliveryAddress(row)}`,
                                            )
                                            .join("；")}
                                    </p>
                                ) : null}
                                {!matches ? (
                                    <p
                                        role="alert"
                                        className="text-xs text-destructive"
                                    >
                                        各地址交付数量合计须等于采购数量。
                                    </p>
                                ) : fieldErrors.length > 0 ? (
                                    <FieldError errors={fieldErrors} />
                                ) : null}
                            </section>
                        )
                    }}
                </form.AppField>
            ) : null}
        </DetailFormGrid>
    )
}

function DeliveryAllocationHeaderSummary({
    id,
    option,
    rows,
    quantity,
    unit,
    disabled,
    onAlignSingle,
}: {
    id: string
    option: PurchaseDeliveryLineOption
    rows: PurchaseChangeLineValues["deliveryRows"]
    quantity: string
    unit: string
    disabled: boolean
    onAlignSingle: (rows: PurchaseChangeLineValues["deliveryRows"]) => void
}) {
    const total = deliveryRowsTotal(rows)
    const matches = deliveryRowsMatchQuantity(rows, quantity)
    const canAutoAlignSingle = (() => {
        if (disabled || matches || rows.length !== 1) return false
        const trimmed = quantity.trim()
        const maxAvail = option.addresses[0]?.availableQuantity
        if (!trimmed || !maxAvail) return false
        try {
            return (
                compareDecimal(trimmed, "0", 6) > 0 &&
                compareDecimal(trimmed, maxAvail, 6) <= 0
            )
        } catch {
            return false
        }
    })()

    return (
        <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="text-muted-foreground">
                收件分配
                {rows.length > 1 ? (
                    <span className="num ml-1">{rows.length} 处</span>
                ) : null}
            </span>
            <span aria-hidden="true" className="text-muted-foreground/40">
                ·
            </span>
            <span
                className={cn(
                    "num",
                    matches
                        ? "text-muted-foreground"
                        : "font-medium text-destructive",
                )}
            >
                合计 {total ?? "—"} / {compactFixed(quantity || "0")}
                {unit ? ` ${unit}` : ""}
            </span>
            {canAutoAlignSingle ? (
                <Button
                    id={`${id}-align-single`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.inlineLinkButton}
                    onClick={() =>
                        onAlignSingle(
                            rows.map((row) => ({
                                ...row,
                                quantity: compactFixed(quantity.trim()),
                            })),
                        )
                    }
                >
                    对齐数量
                </Button>
            ) : null}
        </div>
    )
}

"use client"

import * as React from "react"

import {
    DetailInlineTable,
    DetailWorkspaceDirtyBadge,
    MoneyValue,
    detailWorkspaceStyles,
} from "@/components/business"
import { toFieldErrors } from "@/components/form"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { FieldError, FieldLabel } from "@/components/ui/field"
import {
    InputGroup,
    InputGroupAddon,
    InputGroupInput,
} from "@/components/ui/input-group"
import { RequiredMark } from "@/components/ui/required-mark"
import { StatusBadge, type StatusTone } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    compactFixed,
    compareDecimal,
    divideFixed,
    multiplyFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type {
    PurchaseChangeDraft,
    PurchaseChangeDraftLine,
} from "../api/purchase-change-draft"
import {
    expenseLineName,
    mapExpenseDetail,
} from "../api/purchase-order-mapping"
import { sameDeliveryRows } from "../lib/delivery-adjustment"
import {
    purchaseChangeBaseLine,
    purchaseChangeGapAfter,
    purchaseChangeLineAmount,
    purchaseChangeLineDiff,
    purchaseChangeLineOption,
    purchaseChangeLineRemoved,
    type PurchaseChangeDeliveryOptions,
    type PurchaseChangeLineDiff,
    type PurchaseChangeLineValues,
} from "../lib/purchase-change-draft"
import type { PurchaseChangeDraftFormApi } from "../lib/purchase-change-draft-form-types"
import { PurchaseChangeLineDeliveryBand } from "./purchase-change-delivery-section"

const DIFF_BADGE: Record<
    Exclude<PurchaseChangeLineDiff["status"], "unchanged">,
    { label: string; tone: StatusTone }
> = {
    changed: { label: "已修改", tone: "warning" },
    removed: { label: "已移除", tone: "neutral" },
}

const SOFT_INPUT_GROUP_CLASS =
    "border-border/95 bg-muted/26 hover:border-primary/42 hover:bg-muted/42 has-[[data-slot=input-group-control]:focus-visible]:border-primary has-[[data-slot=input-group-control]:focus-visible]:bg-card"

const CHANGED_INPUT_GROUP_CLASS =
    "border-warning-border bg-warning-soft/30 hover:border-warning hover:bg-warning-soft/45 has-[[data-slot=input-group-control]:focus-visible]:border-primary has-[[data-slot=input-group-control]:focus-visible]:bg-card"

function formatAmount(line: PurchaseChangeLineValues) {
    try {
        return purchaseChangeLineAmount(line)
    } catch {
        return null
    }
}

function formatBaseAmount(base: PurchaseChangeDraftLine | undefined) {
    if (!base) return null
    try {
        if (base.line_type === "LOGISTICS_FEE") {
            return sumFixed([(base.gross_amount ?? "").trim()], {
                maxScale: 2,
                outputScale: 2,
            })
        }
        return multiplyFixed(
            (base.quantity ?? "0").trim(),
            (base.unit_cost_gross ?? "0").trim(),
            {
                leftMaxScale: 6,
                rightMaxScale: 6,
                outputScale: 2,
            },
        )
    } catch {
        return null
    }
}

function taxRateToPercent(raw: string): string {
    const trimmed = raw.trim()
    if (!trimmed) return ""
    try {
        return compactFixed(
            multiplyFixed(trimmed, "100", {
                leftMaxScale: 6,
                rightMaxScale: 0,
                outputScale: 4,
            }),
        )
    } catch {
        return raw
    }
}

function parseTaxRatePercent(raw: string): string {
    const trimmed = raw.trim()
    if (!trimmed) return ""
    try {
        return compactFixed(
            divideFixed(trimmed, "100", {
                numeratorMaxScale: 4,
                denominatorMaxScale: 0,
                outputScale: 6,
            }),
        )
    } catch {
        return raw
    }
}

function hasDeliveryChanged(
    value: PurchaseChangeLineValues,
    base: PurchaseChangeDraftLine | undefined,
): boolean {
    if (!base || value.source.line_type !== "ITEM_SERVICE") return false
    if (purchaseChangeLineRemoved(value)) return false
    const dateChanged =
        (value.expectedDeliveryDate.trim() || "") !==
        (base.expected_delivery_date ?? "")
    const addrChanged = !sameDeliveryRows(
        value.deliveryRows,
        base.delivery_allocations ?? [],
    )
    return dateChanged || addrChanged
}

/** 采购明细与交付：纯白通栏无外框表格 + 柔底轻控件，商品与交付安排收束在同一行内。 */
export function PurchaseChangeLineItems({
    form,
    id,
    draft,
    unitNames,
    options,
    disabled,
    occurredExpenseIds,
}: {
    form: PurchaseChangeDraftFormApi
    id: string
    draft: PurchaseChangeDraft
    unitNames: ReadonlyMap<string, string>
    options: PurchaseChangeDeliveryOptions
    disabled: boolean
    /** 已确认发生的费用行身份；这些行在改单中只读。 */
    occurredExpenseIds: ReadonlySet<string>
}) {
    return (
        <form.Subscribe
            selector={(state) => ({
                values: state.values.lines,
                fieldMeta: state.fieldMeta,
            })}
        >
            {({ values, fieldMeta }) => {
                const diffs = values.map((value) => {
                    const base = purchaseChangeBaseLine(draft, value.source)
                    const baseDiff = purchaseChangeLineDiff(value, base)
                    if (
                        baseDiff.status === "unchanged" &&
                        hasDeliveryChanged(value, base)
                    ) {
                        return { ...baseDiff, status: "changed" as const }
                    }
                    return baseDiff
                })
                const touched = diffs.filter(
                    (diff) => diff.status !== "unchanged",
                ).length
                const hasFeeLine = values.some(
                    (value) => value.source.line_type === "LOGISTICS_FEE",
                )
                const hasItemLine = values.some(
                    (value) => value.source.line_type === "ITEM_SERVICE",
                )
                const firstDeliveryErrorIndex = values.findIndex((_, idx) =>
                    Boolean(
                        fieldMeta[`lines[${idx}].expectedDeliveryDate`]?.errors
                            ?.length ||
                        fieldMeta[`lines[${idx}].deliveryRows`]?.errors?.length,
                    ),
                )
                const firstActiveDeliveryIndex = values.findIndex(
                    (value) =>
                        value.source.line_type === "ITEM_SERVICE" &&
                        !purchaseChangeLineRemoved(value),
                )
                const deliveryAnchorIndex =
                    firstDeliveryErrorIndex >= 0
                        ? firstDeliveryErrorIndex
                        : firstActiveDeliveryIndex

                return (
                    <section
                        id={`${id}-lines`}
                        aria-labelledby={`${id}-lines-title`}
                        className="@container/lines min-w-0 space-y-2.5"
                    >
                        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
                            <div className="flex flex-wrap items-center gap-2">
                                <h3
                                    id={`${id}-lines-title`}
                                    className="text-body-compact font-semibold text-foreground"
                                >
                                    {hasItemLine
                                        ? "采购明细与交付"
                                        : "采购费用明细"}
                                </h3>
                                <span className="num text-xs text-muted-foreground">
                                    共 {values.length} 项
                                </span>
                                {touched > 0 ? (
                                    <DetailWorkspaceDirtyBadge
                                        label={`已改动 ${touched} 项`}
                                    />
                                ) : null}
                            </div>
                            <p className="hidden text-xs text-muted-foreground @2xl/lines:block">
                                {touched > 0
                                    ? "移除的商品保留记录，销售缺口生效后回到供给分配"
                                    : "直接修改数量、单价、税率或交付安排；不再采购点「移除」"}
                            </p>
                        </div>

                        <DetailInlineTable frame="scroll">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>商品 / 规格</TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-28"
                                        >
                                            数量
                                            <RequiredMark />
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-32"
                                        >
                                            {hasFeeLine && !hasItemLine
                                                ? "含税费用金额"
                                                : hasFeeLine
                                                  ? "含税单价 / 费用"
                                                  : "含税采购单价"}
                                            <RequiredMark />
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-24"
                                        >
                                            进项税率
                                            <RequiredMark />
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-28"
                                        >
                                            含税小计
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-16"
                                        >
                                            操作
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {values.map((value, index) => (
                                        <PurchaseChangeLineRow
                                            key={value.lineKey}
                                            form={form}
                                            id={id}
                                            value={value}
                                            index={index}
                                            totalCount={values.length}
                                            diff={diffs[index]}
                                            draft={draft}
                                            unitNames={unitNames}
                                            options={options}
                                            disabled={disabled}
                                            occurredExpenseIds={
                                                occurredExpenseIds
                                            }
                                            isDeliveryAnchor={
                                                index === deliveryAnchorIndex
                                            }
                                        />
                                    ))}
                                </TableBody>
                            </Table>
                        </DetailInlineTable>
                    </section>
                )
            }}
        </form.Subscribe>
    )
}

function PurchaseChangeLineRow({
    form,
    id,
    value,
    index,
    totalCount,
    diff,
    draft,
    unitNames,
    options,
    disabled: formDisabled,
    occurredExpenseIds,
    isDeliveryAnchor,
}: {
    form: PurchaseChangeDraftFormApi
    id: string
    value: PurchaseChangeLineValues
    index: number
    totalCount: number
    diff: PurchaseChangeLineDiff
    draft: PurchaseChangeDraft
    unitNames: ReadonlyMap<string, string>
    options: PurchaseChangeDeliveryOptions
    disabled: boolean
    occurredExpenseIds: ReadonlySet<string>
    isDeliveryAnchor: boolean
}) {
    const line = value.source
    const item = line.line_type === "ITEM_SERVICE"
    const expense = mapExpenseDetail(line.expense)
    const occurred = Boolean(
        expense && occurredExpenseIds.has(expense.expenseLineId),
    )
    const disabled = formDisabled || occurred
    const removed = diff.status === "removed"
    const prefix = `${id}-line-${toAutomationIdSegment(value.lineKey)}`
    const badge = diff.status === "unchanged" ? null : DIFF_BADGE[diff.status]
    const amount = formatAmount(value)
    const base = purchaseChangeBaseLine(draft, line)
    const baseAmount = formatBaseAmount(base)
    const amountChanged = Boolean(
        !removed &&
        amount !== null &&
        baseAmount !== null &&
        compareDecimal(amount, baseAmount, 2) !== 0,
    )
    const option = purchaseChangeLineOption(line, options)
    const bound = option?.quantityBound
    const unit = unitNames.get(line.base_unit_code?.trim() ?? "") ?? ""
    const gap = item ? purchaseChangeGapAfter(value.quantity, bound) : undefined
    const fulfilled = bound ? compactFixed(bound.fulfilledQuantity) : "0"
    const canUseSalesTarget = Boolean(
        item &&
        bound?.quantityAffected &&
        compactFixed(value.quantity || "0") !== compactFixed(bound.maxQuantity),
    )

    const applySalesTarget = () => {
        if (!bound) return
        const target = compactFixed(bound.maxQuantity)
        form.setFieldValue(`lines[${index}].quantity`, target)
        // 单地址无需用户重复填写；多地址保留人工分配。
        if (
            option?.requiresAddresses &&
            option.addresses.length === 1 &&
            compareDecimal(target, option.addresses[0].availableQuantity, 6) <=
                0
        ) {
            const address = option.addresses[0]
            form.setFieldValue(`lines[${index}].deliveryRows`, [
                {
                    recipient: address.recipient,
                    phone: address.phone,
                    region_code: address.region_code,
                    region_name: address.region_name,
                    address: address.address,
                    quantity: target,
                },
            ])
        }
    }

    const metaParts = [line.specification?.trim(), unit].filter(Boolean)
    const hasSubBand = Boolean((item && !removed) || gap)

    return (
        <>
            <TableRow
                className={cn(
                    "align-top hover:bg-transparent",
                    removed && "bg-muted/25",
                    hasSubBand && "border-b-0",
                )}
            >
                <TableCell className="min-w-48 space-y-1 py-3 whitespace-normal">
                    <div className="flex flex-wrap items-center gap-1.5">
                        {totalCount > 1 ? (
                            <span className="num text-xs text-muted-foreground">
                                {index + 1}.
                            </span>
                        ) : null}
                        {!item ? (
                            <Badge variant="outline" className="font-normal">
                                费用
                            </Badge>
                        ) : null}
                        <p
                            className={cn(
                                "break-words text-body-compact font-medium text-foreground",
                                removed &&
                                    "text-muted-foreground line-through decoration-muted-foreground/60",
                            )}
                        >
                            {item
                                ? (line.product_name ?? "采购商品/服务")
                                : expenseLineName(expense)}
                        </p>
                        {occurred ? (
                            <Badge variant="secondary">已发生 · 不可修改</Badge>
                        ) : null}
                        {badge ? (
                            <StatusBadge
                                tone={badge.tone}
                                label={badge.label}
                            />
                        ) : null}
                        {bound?.quantityAffected && !removed ? (
                            <StatusBadge tone="warning" label="销售已调减" />
                        ) : null}
                    </div>

                    {item && metaParts.length > 0 ? (
                        <p className="text-xs text-muted-foreground">
                            {metaParts.join(" · ")}
                        </p>
                    ) : null}

                    {item && bound ? (
                        <div className="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-xs text-muted-foreground">
                            <span
                                className={cn(
                                    "num",
                                    bound.quantityAffected &&
                                        "font-medium text-warning-soft-foreground",
                                )}
                            >
                                可填 {compactFixed(bound.minQuantity)} 至{" "}
                                {compactFixed(bound.maxQuantity)}
                                {unit ? ` ${unit}` : ""}
                            </span>
                            <span
                                aria-hidden="true"
                                className="text-muted-foreground/40"
                            >
                                ·
                            </span>
                            <span className="num">
                                销售需 {compactFixed(bound.salesQuantity)}
                                ，其他覆盖{" "}
                                {compactFixed(bound.otherCoveredQuantity)}
                                {fulfilled !== "0"
                                    ? `，已履约 ${fulfilled}`
                                    : ""}
                            </span>
                            {canUseSalesTarget ? (
                                <Button
                                    id={`${prefix}-use-sales-target`}
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    disabled={disabled}
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={applySalesTarget}
                                >
                                    按可调数量填入
                                </Button>
                            ) : null}
                        </div>
                    ) : null}
                </TableCell>

                <TableCell data-align="end" className="py-3 align-top">
                    {item ? (
                        <CompactNumericField
                            form={form}
                            name={`lines[${index}].quantity`}
                            id={`${prefix}-quantity`}
                            label="采购数量"
                            suffix={unit || undefined}
                            disabled={disabled}
                            previousValue={diff.previous.quantity}
                            forceShowError={Boolean(bound?.quantityAffected)}
                        />
                    ) : (
                        <div className="flex h-control items-center justify-end text-xs text-muted-foreground">
                            —
                        </div>
                    )}
                </TableCell>

                {removed ? (
                    <>
                        <TableCell data-align="end" className="py-3 align-top">
                            <RemovedCell label="含税采购单价" />
                        </TableCell>
                        <TableCell data-align="end" className="py-3 align-top">
                            <RemovedCell label="进项税率" />
                        </TableCell>
                    </>
                ) : (
                    <>
                        <TableCell data-align="end" className="py-3 align-top">
                            {item ? (
                                <CompactNumericField
                                    form={form}
                                    name={`lines[${index}].unitCostGross`}
                                    id={`${prefix}-unit-cost`}
                                    label="含税采购单价"
                                    prefix="¥"
                                    money
                                    disabled={disabled}
                                    previousValue={diff.previous.unitCostGross}
                                />
                            ) : (
                                <CompactNumericField
                                    form={form}
                                    name={`lines[${index}].grossAmount`}
                                    id={`${prefix}-logistics-gross`}
                                    label="含税费用金额"
                                    prefix="¥"
                                    money
                                    disabled={disabled}
                                    previousValue={diff.previous.grossAmount}
                                />
                            )}
                        </TableCell>
                        <TableCell data-align="end" className="py-3 align-top">
                            <TaxRatePercentField
                                form={form}
                                name={`lines[${index}].inputTaxRate`}
                                id={`${prefix}-tax-rate`}
                                disabled={disabled}
                                previousValue={diff.previous.inputTaxRate}
                            />
                        </TableCell>
                    </>
                )}

                <TableCell data-align="end" className="py-3 align-top">
                    <div className="space-y-0.5 text-right">
                        <div className="flex h-control items-center justify-end">
                            {removed ? (
                                <span className="num text-muted-foreground">
                                    —
                                </span>
                            ) : (
                                <MoneyValue
                                    value={amount}
                                    emphasis="strong"
                                    showHint={false}
                                    className="justify-end"
                                />
                            )}
                        </div>
                        {amountChanged && baseAmount ? (
                            <p className="num text-tiny text-muted-foreground line-through">
                                <MoneyValue
                                    value={baseAmount}
                                    emphasis="subtle"
                                    showHint={false}
                                    inheritColor
                                />
                            </p>
                        ) : null}
                    </div>
                </TableCell>

                <TableCell data-align="end" className="py-3 align-top">
                    <div className="flex justify-end">
                        {!item ? null : removed ? (
                            <Button
                                id={`${prefix}-restore`}
                                type="button"
                                size="sm"
                                variant="outline"
                                className="h-control px-2.5"
                                disabled={disabled}
                                onClick={() =>
                                    form.setFieldValue(
                                        `lines[${index}].quantity`,
                                        compactFixed(
                                            base?.quantity &&
                                                base.quantity !== "0"
                                                ? base.quantity
                                                : "1",
                                        ),
                                    )
                                }
                            >
                                恢复
                            </Button>
                        ) : (
                            <Button
                                id={`${prefix}-remove`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={cn(
                                    "h-control px-2",
                                    detailWorkspaceStyles.quietDangerButton,
                                )}
                                disabled={disabled}
                                onClick={() =>
                                    form.setFieldValue(
                                        `lines[${index}].quantity`,
                                        "0",
                                    )
                                }
                            >
                                移除
                            </Button>
                        )}
                    </div>
                </TableCell>
            </TableRow>

            {hasSubBand ? (
                <TableRow
                    className={cn(
                        "hover:bg-transparent",
                        removed && "bg-muted/25",
                    )}
                >
                    <TableCell
                        colSpan={6}
                        className="pt-0 pb-3 whitespace-normal"
                    >
                        {item && !removed ? (
                            <PurchaseChangeLineDeliveryBand
                                form={form}
                                id={id}
                                line={value}
                                base={base}
                                index={index}
                                option={option}
                                unit={unit}
                                disabled={disabled}
                                isDeliveryAnchor={isDeliveryAnchor}
                            />
                        ) : null}

                        {gap ? (
                            <p
                                role="status"
                                aria-live="polite"
                                className="num mt-2.5 border-l-2 border-l-warning bg-warning-soft/45 px-3 py-1.5 text-xs text-warning-soft-foreground"
                            >
                                改后销售还差 {gap}
                                {unit ? ` ${unit}` : ""}
                                ，生效后回到供给分配，由采购负责人重新安排供应
                            </p>
                        ) : null}
                    </TableCell>
                </TableRow>
            ) : null}
        </>
    )
}

function CompactNumericField({
    form,
    name,
    id,
    label,
    prefix,
    suffix,
    money = false,
    disabled,
    previousValue,
    forceShowError = false,
}: {
    form: PurchaseChangeDraftFormApi
    name:
        | `lines[${number}].quantity`
        | `lines[${number}].unitCostGross`
        | `lines[${number}].grossAmount`
    id: string
    label: string
    prefix?: string
    suffix?: string
    money?: boolean
    disabled: boolean
    previousValue?: string
    forceShowError?: boolean
}) {
    const changed = previousValue !== undefined

    return (
        <form.AppField name={name}>
            {(field) => {
                const errors = toFieldErrors(field.state.meta.errors)
                const isInvalid =
                    errors.length > 0 &&
                    (field.state.meta.isTouched ||
                        field.state.meta.isDirty ||
                        forceShowError)
                const errorId = `${id}-error`

                return (
                    <div className="min-w-0 space-y-1">
                        <FieldLabel
                            htmlFor={id}
                            className="text-xs text-foreground/75 @3xl/lines:sr-only"
                        >
                            {label}
                            <RequiredMark />
                        </FieldLabel>
                        <InputGroup
                            className={cn(
                                !isInvalid &&
                                    (changed
                                        ? CHANGED_INPUT_GROUP_CLASS
                                        : SOFT_INPUT_GROUP_CLASS),
                            )}
                        >
                            {prefix ? (
                                <InputGroupAddon
                                    align="inline-start"
                                    className="pl-2 text-xs text-muted-foreground"
                                >
                                    {prefix}
                                </InputGroupAddon>
                            ) : null}
                            <InputGroupInput
                                id={id}
                                name={field.name}
                                inputMode="decimal"
                                value={field.state.value ?? ""}
                                disabled={disabled}
                                aria-invalid={isInvalid || undefined}
                                aria-describedby={
                                    isInvalid ? errorId : undefined
                                }
                                className="num px-2 text-right"
                                onBlur={field.handleBlur}
                                onChange={(event) =>
                                    field.handleChange(event.target.value)
                                }
                            />
                            {suffix ? (
                                <InputGroupAddon
                                    align="inline-end"
                                    className="pr-2 text-xs text-muted-foreground"
                                >
                                    <span className="num">{suffix}</span>
                                </InputGroupAddon>
                            ) : null}
                        </InputGroup>
                        {changed ? (
                            <p className="num text-right text-tiny text-warning-soft-foreground">
                                原 {money ? "¥" : ""}
                                {previousValue}
                            </p>
                        ) : null}
                        {isInvalid ? (
                            <FieldError
                                id={errorId}
                                errors={errors}
                                className="@3xl/lines:text-right"
                            />
                        ) : null}
                    </div>
                )
            }}
        </form.AppField>
    )
}

/** 进项税率按百分数展示与录入（如 13%），底层仍保存 0–1 小数与接口契约一致。 */
function TaxRatePercentField({
    form,
    name,
    id,
    disabled,
    previousValue,
}: {
    form: PurchaseChangeDraftFormApi
    name: `lines[${number}].inputTaxRate`
    id: string
    disabled: boolean
    previousValue?: string
}) {
    const [draftText, setDraftText] = React.useState<string | null>(null)
    const changed = previousValue !== undefined

    return (
        <form.AppField name={name}>
            {(field) => {
                const errors = toFieldErrors(field.state.meta.errors)
                const isInvalid =
                    errors.length > 0 &&
                    (field.state.meta.isTouched || field.state.meta.isDirty)
                const errorId = `${id}-error`
                const displayValue =
                    draftText ?? taxRateToPercent(field.state.value ?? "")

                return (
                    <div className="min-w-0 space-y-1">
                        <FieldLabel
                            htmlFor={id}
                            className="text-xs text-foreground/75 @3xl/lines:sr-only"
                        >
                            进项税率（%）
                            <RequiredMark />
                        </FieldLabel>
                        <InputGroup
                            className={cn(
                                !isInvalid &&
                                    (changed
                                        ? CHANGED_INPUT_GROUP_CLASS
                                        : SOFT_INPUT_GROUP_CLASS),
                            )}
                        >
                            <InputGroupInput
                                id={id}
                                name={field.name}
                                inputMode="decimal"
                                value={displayValue}
                                disabled={disabled}
                                aria-invalid={isInvalid || undefined}
                                aria-describedby={
                                    isInvalid ? errorId : undefined
                                }
                                className="num px-2 text-right"
                                onBlur={() => {
                                    setDraftText(null)
                                    field.handleBlur()
                                }}
                                onChange={(event) => {
                                    const next = event.target.value
                                    setDraftText(next)
                                    field.handleChange(
                                        parseTaxRatePercent(next),
                                    )
                                }}
                            />
                            <InputGroupAddon
                                align="inline-end"
                                className="pr-2 text-xs text-muted-foreground"
                            >
                                %
                            </InputGroupAddon>
                        </InputGroup>
                        {changed ? (
                            <p className="num text-right text-tiny text-warning-soft-foreground">
                                原 {taxRateToPercent(previousValue)}%
                            </p>
                        ) : null}
                        {isInvalid ? (
                            <FieldError
                                id={errorId}
                                errors={errors}
                                className="@3xl/lines:text-right"
                            />
                        ) : null}
                    </div>
                )
            }}
        </form.AppField>
    )
}

function RemovedCell({ label }: { label: string }) {
    return (
        <div className="flex items-center justify-between gap-2 text-muted-foreground @3xl/lines:flex @3xl/lines:h-control @3xl/lines:justify-end">
            <span className="text-xs @3xl/lines:sr-only">{label}</span>
            <span className="num">—</span>
        </div>
    )
}

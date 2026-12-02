"use client"

import * as React from "react"
import { SlidersHorizontalIcon } from "lucide-react"
import { OptionCombobox, detailWorkspaceStyles } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
    Popover,
    PopoverContent,
    PopoverDescription,
    PopoverTitle,
    PopoverTrigger,
} from "@/components/ui/popover"
import { compactFixed, compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import type { InquiryFulfillmentKind } from "../types"

export type BatchDemandTermsPatch = {
    fulfillment_kind?: InquiryFulfillmentKind
    delivery_terms?: string
    quantity?: string
}

const KIND_OPTIONS = [
    { value: "keep", label: "不修改" },
    { value: "physical", label: "实物配送" },
    { value: "virtual", label: "虚拟交付" },
    { value: "service", label: "服务交付" },
]

export function InquiryDemandBatchTermsPopover({
    count,
    total,
    disabled,
    compactTrigger = false,
    idPrefix = "sales-inquiry-batch-terms",
    onApply,
}: {
    count: number
    total: number
    disabled: boolean
    compactTrigger?: boolean
    idPrefix?: string
    onApply: (patch: BatchDemandTermsPatch) => void
}) {
    const [open, setOpen] = React.useState(false)
    const [kind, setKind] = React.useState<"keep" | InquiryFulfillmentKind>(
        "keep",
    )
    const [terms, setTerms] = React.useState("")
    const [clearTerms, setClearTerms] = React.useState(false)
    const [quantity, setQuantity] = React.useState("")

    const targetCount = count > 0 ? count : total
    const scopedToSelection = count > 0

    const resetState = () => {
        setKind("keep")
        setTerms("")
        setClearTerms(false)
        setQuantity("")
    }

    const quantityTrimmed = quantity.trim()
    let quantityError: string | undefined
    let normalizedQuantity: string | undefined
    if (quantityTrimmed) {
        try {
            parseDecimal(quantityTrimmed, { maxScale: 6 })
            if (compareDecimal(quantityTrimmed, "0", 6) <= 0) {
                quantityError = "需求数量须大于 0"
            } else {
                normalizedQuantity = compactFixed(quantityTrimmed)
            }
        } catch {
            quantityError = "请输入大于 0 的有效数量（最多 6 位小数）"
        }
    }

    const hasTermsChange = clearTerms || Boolean(terms.trim())
    const hasChanges =
        kind !== "keep" || hasTermsChange || Boolean(normalizedQuantity)
    const canApply =
        !disabled && targetCount > 0 && hasChanges && !quantityError

    const handleApply = () => {
        if (!canApply) return
        const patch: BatchDemandTermsPatch = {}
        if (kind !== "keep") patch.fulfillment_kind = kind
        if (clearTerms) patch.delivery_terms = ""
        else if (terms.trim()) patch.delivery_terms = terms.trim()
        if (normalizedQuantity) patch.quantity = normalizedQuantity
        onApply(patch)
        setOpen(false)
    }

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                if (next) resetState()
                setOpen(next)
            }}
        >
            <PopoverTrigger
                id={`${idPrefix}-open`}
                render={
                    <Button
                        type="button"
                        variant="ghost"
                        size={compactTrigger ? "xs" : "sm"}
                        className={
                            compactTrigger
                                ? "text-foreground hover:bg-card/80"
                                : detailWorkspaceStyles.subtleButton
                        }
                    />
                }
                disabled={disabled || targetCount === 0}
            >
                <SlidersHorizontalIcon
                    aria-hidden="true"
                    data-icon="inline-start"
                    className="size-3.5"
                />
                {scopedToSelection ? (
                    <>
                        批量设交付/数量（<span className="num">{count}</span>）
                    </>
                ) : (
                    "统一设交付/数量"
                )}
            </PopoverTrigger>
            <PopoverContent
                align={compactTrigger ? "start" : "end"}
                className="w-80 max-w-[calc(100vw-2rem)] space-y-3"
            >
                <div className="space-y-1">
                    <PopoverTitle>
                        {scopedToSelection
                            ? "批量设置交付条件与数量"
                            : "统一设置交付条件与数量"}
                    </PopoverTitle>
                    <PopoverDescription>
                        仅覆盖填写的字段，留空表示保留
                        {scopedToSelection ? "已选" : "全部"}{" "}
                        <span className="num">{targetCount}</span>{" "}
                        项商品的原值。
                    </PopoverDescription>
                </div>

                <div className="space-y-3">
                    <div className="space-y-1.5">
                        <Label htmlFor={`${idPrefix}-kind`}>交付类型</Label>
                        <OptionCombobox
                            id={`${idPrefix}-kind`}
                            aria-label="批量交付类型"
                            allowClear={false}
                            options={KIND_OPTIONS}
                            value={kind}
                            onValueChange={(value) =>
                                setKind(
                                    (value as
                                        | "keep"
                                        | InquiryFulfillmentKind) || "keep",
                                )
                            }
                        />
                    </div>

                    <div className="space-y-1.5">
                        <div className="flex items-center justify-between gap-2">
                            <Label htmlFor={`${idPrefix}-terms`}>
                                交付条件
                            </Label>
                            <label
                                htmlFor={`${idPrefix}-clear-terms`}
                                className="inline-flex cursor-pointer items-center gap-1 text-xs text-muted-foreground"
                            >
                                <NativeCheckbox
                                    id={`${idPrefix}-clear-terms`}
                                    checked={clearTerms}
                                    onCheckedChange={(checked) => {
                                        setClearTerms(checked)
                                        if (checked) setTerms("")
                                    }}
                                />
                                清空原条件
                            </label>
                        </div>
                        <Input
                            id={`${idPrefix}-terms`}
                            size="sm"
                            disabled={clearTerms}
                            value={terms}
                            maxLength={500}
                            placeholder={
                                clearTerms
                                    ? "将清空原交付条件"
                                    : "留空表示不修改，如：送货上门、含卸货"
                            }
                            onChange={(event) => setTerms(event.target.value)}
                        />
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor={`${idPrefix}-quantity`}>需求数量</Label>
                        <Input
                            id={`${idPrefix}-quantity`}
                            size="sm"
                            inputMode="decimal"
                            className="num text-right"
                            value={quantity}
                            aria-invalid={Boolean(quantityError) || undefined}
                            placeholder="留空表示不修改"
                            onChange={(event) =>
                                setQuantity(event.target.value)
                            }
                        />
                        {quantityError ? (
                            <p className="text-tiny text-destructive">
                                {quantityError}
                            </p>
                        ) : null}
                    </div>
                </div>

                <Button
                    id={`${idPrefix}-apply`}
                    type="button"
                    size="sm"
                    className="w-full"
                    disabled={!canApply}
                    onClick={handleApply}
                >
                    应用到{scopedToSelection ? "已选" : "全部"}{" "}
                    <span className="num">{targetCount}</span> 项商品
                </Button>
            </PopoverContent>
        </Popover>
    )
}

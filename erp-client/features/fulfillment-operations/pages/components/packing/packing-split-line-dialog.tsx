"use client"

import { useMemo, useState } from "react"
import { PlusIcon, Trash2Icon } from "lucide-react"
import { OptionCombobox } from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import {
    compactFixed,
    compareDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    packingQuantity,
    splitLineByParts,
    splitQuantityByCount,
    splitQuantityByMaxPerBox,
} from "../../../lib/packing-allocation"
import type { DeliveryPacking } from "../../../lib/delivery-packing"

type SplitStrategy = "count" | "maxPerBox" | "custom"

/** 单品策略拆箱弹窗：支持按包数均分、按每箱上限拆、自定义各包数量。 */
export function PackingSplitLineDialog({
    packing,
    destKey,
    lineId,
    itemName,
    unit,
    totalQuantity,
    sourceParcelId,
    defaultCarrier = "",
    disabled,
    onApply,
    onClose,
}: {
    packing: DeliveryPacking
    destKey: string
    lineId: string
    itemName: string
    unit: string
    totalQuantity: string
    sourceParcelId?: string
    defaultCarrier?: string
    disabled?: boolean
    onApply: (next: DeliveryPacking) => void
    onClose: () => void
}) {
    const [strategy, setStrategy] = useState<SplitStrategy>("count")
    const [boxCountInput, setBoxCountInput] = useState("2")
    const [maxPerBoxInput, setMaxPerBoxInput] = useState("1")
    const [customRows, setCustomRows] = useState<
        Array<{ key: string; value: string }>
    >(() => {
        try {
            const initial = splitQuantityByCount(totalQuantity, 2)
            return [
                { key: "box-1", value: initial[0]! },
                { key: "box-2", value: initial[1]! },
            ]
        } catch {
            return [
                { key: "box-1", value: totalQuantity },
                { key: "box-2", value: "0" },
            ]
        }
    })
    const [carrier, setCarrier] = useState(defaultCarrier)
    const [customSeq, setCustomSeq] = useState(3)

    const prefix = `fulfillment-packing-split-line-${toAutomationIdSegment(destKey)}-${toAutomationIdSegment(lineId)}`

    const computed = useMemo(() => {
        if (strategy === "count") {
            const parsedCount = Number.parseInt(boxCountInput.trim(), 10)
            if (
                !boxCountInput.trim() ||
                !/^\d+$/.test(boxCountInput.trim()) ||
                parsedCount < 2 ||
                parsedCount > 50
            ) {
                return {
                    parts: [] as string[],
                    error: "请输入 2 到 50 之间的整数包数",
                }
            }
            try {
                return {
                    parts: splitQuantityByCount(totalQuantity, parsedCount),
                    error: "",
                }
            } catch (reason) {
                return {
                    parts: [] as string[],
                    error:
                        reason instanceof Error
                            ? reason.message
                            : "拆箱数量计算失败",
                }
            }
        }
        if (strategy === "maxPerBox") {
            try {
                return {
                    parts: splitQuantityByMaxPerBox(
                        totalQuantity,
                        maxPerBoxInput,
                    ),
                    error: "",
                }
            } catch (reason) {
                return {
                    parts: [] as string[],
                    error:
                        reason instanceof Error
                            ? reason.message
                            : "请输入有效的每箱上限",
                }
            }
        }
        try {
            const values = customRows.map((row) => row.value.trim() || "0")
            const positive = values.filter(
                (value) => compareDecimal(value, "0", 6) > 0,
            )
            if (positive.length < 2) {
                return {
                    parts: [] as string[],
                    error: "至少填写 2 个大于 0 的包裹数量",
                }
            }
            const sum = compactFixed(
                sumFixed(values, { maxScale: 6, outputScale: 6 }),
            )
            const cmp = compareDecimal(sum, totalQuantity, 6)
            if (cmp !== 0) {
                const diff =
                    cmp > 0
                        ? `超出 ${compactFixed(subtractFixed(sum, totalQuantity, { maxScale: 6, outputScale: 6 }))}`
                        : `尚余 ${compactFixed(subtractFixed(totalQuantity, sum, { maxScale: 6, outputScale: 6 }))}`
                return {
                    parts: positive,
                    error: `各包裹合计须等于可拆总量 ${packingQuantity(totalQuantity)}（当前${diff}）`,
                }
            }
            return { parts: positive, error: "" }
        } catch {
            return {
                parts: [] as string[],
                error: "请填写有效数量，最多 6 位小数",
            }
        }
    }, [boxCountInput, customRows, maxPerBoxInput, strategy, totalQuantity])

    const customRemaining = useMemo(() => {
        if (strategy !== "custom") return "0"
        try {
            const sum = sumFixed(
                customRows.map((row) => row.value.trim() || "0"),
                { maxScale: 6, outputScale: 6 },
            )
            return compactFixed(
                subtractFixed(totalQuantity, sum, {
                    maxScale: 6,
                    outputScale: 6,
                }),
            )
        } catch {
            return "0"
        }
    }, [customRows, strategy, totalQuantity])

    const handleConfirm = () => {
        if (disabled || computed.error || computed.parts.length < 2) return
        const next = splitLineByParts(
            packing,
            destKey,
            lineId,
            computed.parts,
            {
                sourceParcelId,
                carrier,
            },
        )
        onApply(next)
        onClose()
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) onClose()
            }}
        >
            <DialogContent
                size="md"
                scroll="body"
                closeButtonId={`${prefix}-close`}
            >
                <DialogHeader>
                    <DialogTitle>策略拆箱 · {itemName}</DialogTitle>
                    <DialogDescription>
                        可拆总量{" "}
                        <span className="num font-medium text-foreground">
                            {packingQuantity(totalQuantity)} {unit}
                        </span>
                        。拆出的新包裹可随后分别扫码填入物流单号。
                    </DialogDescription>
                </DialogHeader>
                <DialogBody className="space-y-4">
                    <div
                        role="tablist"
                        aria-label="拆箱方式"
                        className="flex flex-wrap gap-1.5 rounded-md bg-surface-sunken p-1"
                    >
                        {(
                            [
                                { id: "count", label: "按包数均分" },
                                { id: "maxPerBox", label: "按每箱上限拆" },
                                { id: "custom", label: "自定义各包数量" },
                            ] as const
                        ).map((tab) => (
                            <Button
                                key={tab.id}
                                id={`${prefix}-mode-${tab.id}`}
                                type="button"
                                role="tab"
                                aria-selected={strategy === tab.id}
                                size="xs"
                                variant={
                                    strategy === tab.id ? "secondary" : "ghost"
                                }
                                onClick={() => setStrategy(tab.id)}
                            >
                                {tab.label}
                            </Button>
                        ))}
                    </div>

                    {strategy === "count" ? (
                        <div className="space-y-2">
                            <Label htmlFor={`${prefix}-count-input`}>
                                拆成多少个包裹（2 ~ 50）
                            </Label>
                            <div className="flex flex-wrap items-center gap-2">
                                <Input
                                    id={`${prefix}-count-input`}
                                    type="text"
                                    inputMode="numeric"
                                    value={boxCountInput}
                                    onChange={(event) =>
                                        setBoxCountInput(event.target.value)
                                    }
                                    className="num w-28"
                                    disabled={disabled}
                                />
                                {["2", "3", "4", "5", "10"].map((preset) => (
                                    <Button
                                        key={preset}
                                        id={`${prefix}-preset-${preset}`}
                                        type="button"
                                        size="xs"
                                        variant={
                                            boxCountInput === preset
                                                ? "secondary"
                                                : "outline"
                                        }
                                        disabled={disabled}
                                        onClick={() => setBoxCountInput(preset)}
                                    >
                                        {preset} 包
                                    </Button>
                                ))}
                            </div>
                        </div>
                    ) : null}

                    {strategy === "maxPerBox" ? (
                        <div className="space-y-2">
                            <Label htmlFor={`${prefix}-max-input`}>
                                每箱最多装多少 {unit || "件"}
                            </Label>
                            <Input
                                id={`${prefix}-max-input`}
                                inputMode="decimal"
                                value={maxPerBoxInput}
                                onChange={(event) =>
                                    setMaxPerBoxInput(event.target.value)
                                }
                                className="num w-36"
                                disabled={disabled}
                            />
                        </div>
                    ) : null}

                    {strategy === "custom" ? (
                        <div className="space-y-2">
                            <div className="flex items-center justify-between gap-2">
                                <span className="text-xs text-muted-foreground">
                                    各包裹分配数量（合计{" "}
                                    {packingQuantity(totalQuantity)} {unit}）
                                </span>
                                <Button
                                    id={`${prefix}-add-custom-box`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    disabled={
                                        disabled || customRows.length >= 50
                                    }
                                    onClick={() => {
                                        const nextIndex = customSeq
                                        setCustomSeq((n) => n + 1)
                                        setCustomRows((current) => [
                                            ...current,
                                            {
                                                key: `box-${nextIndex}`,
                                                value:
                                                    compareDecimal(
                                                        customRemaining,
                                                        "0",
                                                        6,
                                                    ) > 0
                                                        ? customRemaining
                                                        : "0",
                                            },
                                        ])
                                    }}
                                >
                                    <PlusIcon aria-hidden="true" />
                                    增加一包
                                </Button>
                            </div>
                            <div className="max-h-56 space-y-2 overflow-y-auto overscroll-contain pr-1">
                                {customRows.map((row, idx) => (
                                    <div
                                        key={row.key}
                                        className="flex items-center gap-2"
                                    >
                                        <span className="num w-14 text-xs text-muted-foreground">
                                            第 {idx + 1} 包
                                        </span>
                                        <Input
                                            id={`${prefix}-custom-${row.key}`}
                                            aria-label={`第 ${idx + 1} 包数量`}
                                            inputMode="decimal"
                                            value={row.value}
                                            onChange={(event) =>
                                                setCustomRows((current) =>
                                                    current.map((entry) =>
                                                        entry.key === row.key
                                                            ? {
                                                                  ...entry,
                                                                  value: event
                                                                      .target
                                                                      .value,
                                                              }
                                                            : entry,
                                                    ),
                                                )
                                            }
                                            className="num w-28"
                                            disabled={disabled}
                                        />
                                        <span className="text-xs text-muted-foreground">
                                            {unit}
                                        </span>
                                        {compareDecimal(
                                            customRemaining,
                                            "0",
                                            6,
                                        ) > 0 ? (
                                            <Button
                                                id={`${prefix}-fill-${row.key}`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() => {
                                                    const currentVal =
                                                        row.value.trim() || "0"
                                                    const nextVal =
                                                        compactFixed(
                                                            sumFixed(
                                                                [
                                                                    currentVal,
                                                                    customRemaining,
                                                                ],
                                                                {
                                                                    maxScale: 6,
                                                                    outputScale: 6,
                                                                },
                                                            ),
                                                        )
                                                    setCustomRows((current) =>
                                                        current.map((entry) =>
                                                            entry.key ===
                                                            row.key
                                                                ? {
                                                                      ...entry,
                                                                      value: nextVal,
                                                                  }
                                                                : entry,
                                                        ),
                                                    )
                                                }}
                                            >
                                                填余量
                                            </Button>
                                        ) : null}
                                        {customRows.length > 2 ? (
                                            <Button
                                                id={`${prefix}-remove-${row.key}`}
                                                type="button"
                                                size="icon-xs"
                                                variant="ghost"
                                                aria-label={`移除第 ${idx + 1} 包`}
                                                disabled={disabled}
                                                onClick={() =>
                                                    setCustomRows((current) =>
                                                        current.filter(
                                                            (entry) =>
                                                                entry.key !==
                                                                row.key,
                                                        ),
                                                    )
                                                }
                                            >
                                                <Trash2Icon aria-hidden="true" />
                                            </Button>
                                        ) : null}
                                    </div>
                                ))}
                            </div>
                        </div>
                    ) : null}

                    <div className="space-y-1.5">
                        <Label htmlFor={`${prefix}-carrier`}>
                            新包裹默认物流公司（可选）
                        </Label>
                        <OptionCombobox
                            id={`${prefix}-carrier`}
                            size="sm"
                            options={CARRIER_OPTIONS}
                            value={carrier || null}
                            disabled={disabled}
                            placeholder="留空或选择默认物流公司"
                            onValueChange={(value) => setCarrier(value ?? "")}
                        />
                    </div>

                    {computed.error ? (
                        <p role="alert" className="text-xs text-destructive">
                            {computed.error}
                        </p>
                    ) : (
                        <div className="space-y-1.5 rounded-md bg-surface-sunken p-3 text-xs">
                            <p className="font-medium text-foreground">
                                将拆分为{" "}
                                <span className="num">
                                    {computed.parts.length}
                                </span>{" "}
                                个包裹：
                            </p>
                            <p className="num wrap-anywhere text-muted-foreground">
                                {computed.parts
                                    .slice(0, 12)
                                    .map(
                                        (qty, idx) =>
                                            `包${idx + 1}: ${qty}${unit}`,
                                    )
                                    .join(" · ")}
                                {computed.parts.length > 12
                                    ? ` … 等共 ${computed.parts.length} 包`
                                    : ""}
                            </p>
                        </div>
                    )}
                </DialogBody>
                <DialogFooter>
                    <Button
                        id={`${prefix}-cancel`}
                        type="button"
                        variant="outline"
                        onClick={onClose}
                    >
                        取消
                    </Button>
                    <Button
                        id={`${prefix}-confirm`}
                        type="button"
                        disabled={
                            disabled ||
                            Boolean(computed.error) ||
                            computed.parts.length < 2
                        }
                        onClick={handleConfirm}
                    >
                        确认拆箱
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

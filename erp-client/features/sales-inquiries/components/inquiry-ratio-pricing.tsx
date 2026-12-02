"use client"

import * as React from "react"
import { SlidersHorizontalIcon } from "lucide-react"
import {
    MoneyValue,
    OptionCombobox,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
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
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { useSupplierOfferingsForSkusQuery } from "@/features/supplier-offerings/hooks/queries"
import { getErrorMessage } from "@/lib/api/errors"
import {
    compareDecimal,
    divideFixed,
    multiplyFixed,
    parseDecimal,
    sumFixed,
} from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { useInternalQuotes } from "../hooks/use-internal-quotes"
import {
    changeFeedbackConclusion,
    newFeedbackPrice,
} from "../lib/feedback-editing"
import {
    latestSupplierQuotes,
    quoteExclusion,
    quoteReferencePrice,
    type InternalQuote,
} from "../lib/internal-quotes"
import type { InquiryFeedbackLine, InquiryLine } from "../types"

type PricingBasis = "lowest_comparable" | "supplier_quote"
type QuoteKind = "dropship" | "bulk" | "reply"
type PricingScope = "selected" | "blank" | "non_unavailable"

const PERCENT_PRESETS: readonly { value: string; label: string }[] = [
    { value: "0", label: "0% 直接采纳" },
    { value: "5", label: "+5%" },
    { value: "10", label: "+10%" },
    { value: "15", label: "+15%" },
]

function quoteKindLabel(quote: InternalQuote): string {
    if (quote.system_price_kind === "dropship") return "系统一件代发价"
    if (quote.system_price_kind === "bulk") return "系统集采价"
    return "已登记报价"
}

export function InquiryRatioPricing({
    inquiryId,
    taskId,
    round,
    demand,
    lines,
    disabled,
    selectedIds,
    triggerId = "procurement-inquiry-ratio-open",
    triggerLabel = "批量定价",
    onChange,
}: {
    inquiryId: string
    taskId: string
    round: number
    demand: InquiryLine[]
    lines: InquiryFeedbackLine[]
    disabled: boolean
    selectedIds?: ReadonlySet<string>
    triggerId?: string
    triggerLabel?: string
    onChange: (lines: InquiryFeedbackLine[]) => void
}) {
    const [open, setOpen] = React.useState(false)
    const [basis, setBasis] = React.useState<PricingBasis>("lowest_comparable")
    const [supplier, setSupplier] = React.useState("")
    const [kind, setKind] = React.useState<QuoteKind>("dropship")
    const [percent, setPercent] = React.useState("15")
    const [scope, setScope] = React.useState<PricingScope>("non_unavailable")
    const [markPendingAvailable, setMarkPendingAvailable] = React.useState(true)
    const [onlyUpdatable, setOnlyUpdatable] = React.useState(false)
    const basisTouchedRef = React.useRef(false)

    const quotes = useInternalQuotes(inquiryId, taskId, open)
    const offerings = useSupplierOfferingsForSkusQuery(
        open ? demand.map((line) => line.sku_id) : [],
    )

    const current = React.useMemo(
        () => latestSupplierQuotes(quotes.data ?? []),
        [quotes.data],
    )
    const activeOfferingIds = React.useMemo(() => {
        if (!offerings.data) return null
        return new Set(
            offerings.data
                .filter((item) => item.status === "ACTIVE")
                .map((item) => item.id),
        )
    }, [offerings.data])

    const supplierNames = React.useMemo(() => {
        const names = new Map<string, string>()
        for (const item of offerings.data ?? []) {
            if (item.supplier_name?.trim()) {
                names.set(item.supplier_id, item.supplier_name.trim())
            }
        }
        for (const quote of current) {
            if (!names.has(quote.supplier_id) && quote.supplier_name?.trim()) {
                names.set(quote.supplier_id, quote.supplier_name.trim())
            }
        }
        return names
    }, [offerings.data, current])

    const suppliers = React.useMemo(
        () => [...new Set(current.map((quote) => quote.supplier_id))],
        [current],
    )

    const hasComparableQuote = React.useMemo(
        () =>
            demand.some((line) =>
                current.some((quote) => {
                    if (quote.line_id !== line.line_id) return false
                    if (
                        activeOfferingIds &&
                        !activeOfferingIds.has(quote.supplier_offering_id)
                    )
                        return false
                    if (quote.terms.unavailable) return false
                    return !quoteExclusion(quote, line, round)
                }),
            ),
        [demand, current, activeOfferingIds, round],
    )

    React.useEffect(() => {
        if (!open) {
            basisTouchedRef.current = false
            return
        }
        setScope(
            selectedIds && selectedIds.size > 0
                ? "selected"
                : "non_unavailable",
        )
    }, [open, selectedIds])

    React.useEffect(() => {
        if (!open || !quotes.data) return
        if (!supplier && suppliers.length > 0) {
            setSupplier(suppliers[0])
        }
        if (!basisTouchedRef.current) {
            setBasis(
                hasComparableQuote
                    ? "lowest_comparable"
                    : suppliers.length > 0
                      ? "supplier_quote"
                      : "lowest_comparable",
            )
        }
    }, [open, quotes.data, suppliers, supplier, hasComparableQuote])

    let error = ""
    let multiplier = ""
    try {
        parseDecimal(percent, { maxScale: 4, allowNegative: true })
        if (compareDecimal(percent, "-100", 4) <= 0)
            throw new Error("调整比例须大于 -100%")
        multiplier = sumFixed(
            [
                "1",
                divideFixed(percent, "100", {
                    numeratorMaxScale: 4,
                    denominatorMaxScale: 0,
                    outputScale: 6,
                    allowNegative: true,
                }),
            ],
            { maxScale: 6, outputScale: 6, allowNegative: true },
        )
    } catch (failure) {
        error = getErrorMessage(failure, "请输入有效比例，最多 4 位小数")
    }

    const existingByLine = React.useMemo(
        () => new Map(lines.map((item) => [item.line_id, item])),
        [lines],
    )

    const preview = React.useMemo(() => {
        return demand.map((line) => {
            const existing = existingByLine.get(line.line_id)
            const hasSelection = Boolean(selectedIds?.size)
            const inScope =
                scope === "selected"
                    ? Boolean(selectedIds?.has(line.line_id))
                    : scope === "blank"
                      ? existing?.conclusion !== "unavailable" &&
                        !(existing?.prices[0]?.unit_price_gross?.trim() ?? "")
                      : existing?.conclusion !== "unavailable"

            let matchedQuote: InternalQuote | undefined
            let reason = ""

            if (scope === "selected" && (!hasSelection || !inScope)) {
                reason = "未勾选，跳过"
            } else if (existing?.conclusion === "unavailable") {
                reason = "本行已设为不供应"
            } else if (!inScope) {
                reason = "已有供给单价，跳过"
            } else if (basis === "lowest_comparable") {
                const candidates = current
                    .filter((item) => {
                        if (item.line_id !== line.line_id) return false
                        if (
                            activeOfferingIds &&
                            !activeOfferingIds.has(item.supplier_offering_id)
                        )
                            return false
                        if (item.terms.unavailable) return false
                        return !quoteExclusion(item, line, round)
                    })
                    .map((quote) => ({
                        quote,
                        refPrice: quoteReferencePrice(quote, line.quantity),
                    }))
                    .sort((left, right) => {
                        const cmp = compareDecimal(
                            left.refPrice,
                            right.refPrice,
                            4,
                        )
                        if (cmp !== 0) return cmp
                        if (
                            !left.quote.system_price_kind &&
                            right.quote.system_price_kind
                        )
                            return -1
                        if (
                            left.quote.system_price_kind &&
                            !right.quote.system_price_kind
                        )
                            return 1
                        return right.quote.created_at - left.quote.created_at
                    })
                matchedQuote = candidates[0]?.quote
                if (!matchedQuote) {
                    reason = "暂无满足条件的可比报价"
                }
            } else {
                if (!supplier) {
                    reason = "请先选择供应商"
                } else {
                    matchedQuote = current.find(
                        (item) =>
                            item.line_id === line.line_id &&
                            item.supplier_id === supplier &&
                            (item.system_price_kind ?? "reply") === kind,
                    )
                    if (!matchedQuote) {
                        reason = "该供应商没有此类报价"
                    } else if (
                        activeOfferingIds &&
                        !activeOfferingIds.has(
                            matchedQuote.supplier_offering_id,
                        )
                    ) {
                        reason = "供给关系当前不可用"
                    } else {
                        reason = quoteExclusion(matchedQuote, line, round) ?? ""
                    }
                }
            }

            let price: string | null = null
            if (matchedQuote && !reason && multiplier) {
                try {
                    price = multiplyFixed(
                        quoteReferencePrice(matchedQuote, line.quantity),
                        multiplier,
                        {
                            leftMaxScale: 4,
                            rightMaxScale: 6,
                            outputScale: 4,
                        },
                    )
                } catch {
                    reason = "计算结果超出金额范围，请检查比例"
                }
            }

            const supplierName = matchedQuote
                ? (supplierNames.get(matchedQuote.supplier_id) ??
                  matchedQuote.supplier_name ??
                  "已登记供应商")
                : ""

            return {
                line,
                existing,
                quote: matchedQuote,
                supplierName,
                price,
                reason,
            }
        })
    }, [
        demand,
        existingByLine,
        selectedIds,
        scope,
        basis,
        current,
        activeOfferingIds,
        round,
        supplier,
        kind,
        multiplier,
        supplierNames,
    ])

    const updatableRows = preview.filter((row) => row.price !== null)
    const count = updatableRows.length
    const visiblePreview = onlyUpdatable ? updatableRows : preview
    const pending = quotes.isFetching || offerings.isFetching
    const failed = quotes.isError || offerings.isError
    const selectedCount = selectedIds?.size ?? 0

    const handleApply = () => {
        const previewByLineId = new Map(
            preview.map((row) => [row.line.line_id, row]),
        )
        const demandById = new Map(demand.map((item) => [item.line_id, item]))
        let updatedPendingCount = 0
        const nextLines = lines.map((line) => {
            const row = previewByLineId.get(line.line_id)
            const demandLine = demandById.get(line.line_id)
            if (!row?.quote || row.price === null || !demandLine) return line

            let nextLine = line
            if (markPendingAvailable && nextLine.conclusion === "pending") {
                updatedPendingCount += 1
                nextLine = changeFeedbackConclusion(
                    nextLine,
                    demandLine,
                    "available",
                )
            }
            return {
                ...nextLine,
                prices: [
                    {
                        ...(nextLine.prices[0] ?? newFeedbackPrice()),
                        unit_price_gross: row.price,
                        tax_rate: row.quote.terms.input_tax_rate,
                    },
                ],
            }
        })
        onChange(nextLines)
        toast.add({
            title: `已批量定价 ${count} 项商品`,
            description:
                updatedPendingCount > 0
                    ? `同时将其中 ${updatedPendingCount} 项待回复商品设为可供应，请核对后保存。`
                    : "已更新单价与税率，请核对后保存处理进度。",
            type: "success",
        })
        setOpen(false)
    }

    return (
        <>
            <Button
                id={triggerId}
                type="button"
                variant="ghost"
                size="sm"
                className={detailWorkspaceStyles.subtleButton}
                disabled={disabled}
                title="按最低可比报价或指定供应商报价批量设置供给单价"
                onClick={() => setOpen(true)}
            >
                <SlidersHorizontalIcon
                    aria-hidden="true"
                    data-icon="inline-start"
                />
                {triggerLabel}
                {selectedCount > 0 && (
                    <span className="num rounded-sm bg-primary/12 px-1 text-tiny font-medium text-primary">
                        {selectedCount}
                    </span>
                )}
            </Button>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    size="2xl"
                    scroll="body"
                    closeButtonId="procurement-inquiry-ratio-close"
                >
                    <DialogHeader>
                        <DialogTitle>批量定价器</DialogTitle>
                        <DialogDescription>
                            支持按「每行最低可比报价（跨供应商）」或指定供应商报价与比例一键生成含税供给单价，并同步填入来源税率。
                        </DialogDescription>
                    </DialogHeader>
                    <DialogBody className="space-y-4">
                        <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-4">
                            <div className="space-y-1.5">
                                <Label
                                    htmlFor="procurement-inquiry-ratio-basis"
                                    className="text-xs font-medium text-foreground/80"
                                >
                                    定价基准
                                </Label>
                                <OptionCombobox
                                    id="procurement-inquiry-ratio-basis"
                                    size="sm"
                                    allowClear={false}
                                    aria-label="定价基准"
                                    inputClassName="w-full"
                                    value={basis}
                                    options={[
                                        {
                                            value: "lowest_comparable",
                                            label: "每行最低可比报价（跨供应商）",
                                        },
                                        {
                                            value: "supplier_quote",
                                            label: "指定供应商报价",
                                        },
                                    ]}
                                    onValueChange={(next) => {
                                        if (!next) return
                                        basisTouchedRef.current = true
                                        setBasis(next as PricingBasis)
                                    }}
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label
                                    htmlFor="procurement-inquiry-ratio-scope"
                                    className="text-xs font-medium text-foreground/80"
                                >
                                    作用范围
                                </Label>
                                <OptionCombobox
                                    id="procurement-inquiry-ratio-scope"
                                    size="sm"
                                    allowClear={false}
                                    aria-label="作用范围"
                                    inputClassName="w-full"
                                    value={scope}
                                    options={[
                                        {
                                            value: "selected",
                                            disabled: selectedCount === 0,
                                            label:
                                                selectedCount > 0
                                                    ? `仅已勾选行（${selectedCount} 项）`
                                                    : "仅已勾选行（未勾选）",
                                        },
                                        {
                                            value: "blank",
                                            label: "仅未填单价的空白行",
                                        },
                                        {
                                            value: "non_unavailable",
                                            label: "全部非不供应行",
                                        },
                                    ]}
                                    onValueChange={(next) => {
                                        if (next) setScope(next as PricingScope)
                                    }}
                                />
                            </div>

                            {basis === "supplier_quote" && (
                                <>
                                    <div className="space-y-1.5">
                                        <Label
                                            htmlFor="procurement-inquiry-ratio-supplier"
                                            className="text-xs font-medium text-foreground/80"
                                        >
                                            指定供应商
                                        </Label>
                                        <OptionCombobox
                                            id="procurement-inquiry-ratio-supplier"
                                            size="sm"
                                            allowClear={false}
                                            aria-label="指定供应商"
                                            placeholder="选择供应商"
                                            inputClassName="w-full"
                                            value={supplier}
                                            options={suppliers.map((id) => ({
                                                value: id,
                                                label:
                                                    supplierNames.get(id) ??
                                                    "供应商名称未匹配",
                                            }))}
                                            onValueChange={(next) =>
                                                setSupplier(next ?? "")
                                            }
                                        />
                                    </div>

                                    <div className="space-y-1.5">
                                        <Label
                                            htmlFor="procurement-inquiry-ratio-kind"
                                            className="text-xs font-medium text-foreground/80"
                                        >
                                            报价基础
                                        </Label>
                                        <OptionCombobox
                                            id="procurement-inquiry-ratio-kind"
                                            size="sm"
                                            allowClear={false}
                                            aria-label="报价基础"
                                            inputClassName="w-full"
                                            value={kind}
                                            options={[
                                                {
                                                    value: "dropship",
                                                    label: "系统一件代发价",
                                                },
                                                {
                                                    value: "bulk",
                                                    label: "系统集采价",
                                                },
                                                {
                                                    value: "reply",
                                                    label: "已登记供应商报价",
                                                },
                                            ]}
                                            onValueChange={(next) => {
                                                if (next)
                                                    setKind(next as QuoteKind)
                                            }}
                                        />
                                    </div>
                                </>
                            )}

                            <div
                                className={cn(
                                    "space-y-1.5",
                                    basis === "lowest_comparable" &&
                                        "md:col-span-2",
                                )}
                            >
                                <Label
                                    htmlFor="procurement-inquiry-ratio-percent"
                                    className="text-xs font-medium text-foreground/80"
                                >
                                    调整比例（%）：加价填 15，降价填 -5
                                </Label>
                                <div className="flex flex-wrap items-center gap-1.5">
                                    <Input
                                        id="procurement-inquiry-ratio-percent"
                                        size="sm"
                                        inputMode="decimal"
                                        className="num w-28 text-right"
                                        value={percent}
                                        onChange={(event) =>
                                            setPercent(event.target.value)
                                        }
                                    />
                                    <div className="flex flex-wrap items-center gap-1">
                                        {PERCENT_PRESETS.map((preset) => {
                                            const active =
                                                percent.trim() === preset.value
                                            return (
                                                <Button
                                                    key={preset.value}
                                                    id={`procurement-inquiry-ratio-preset-${preset.value}`}
                                                    type="button"
                                                    size="xs"
                                                    variant={
                                                        active
                                                            ? "secondary"
                                                            : "outline"
                                                    }
                                                    onClick={() =>
                                                        setPercent(preset.value)
                                                    }
                                                >
                                                    {preset.label}
                                                </Button>
                                            )
                                        })}
                                    </div>
                                </div>
                            </div>
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-surface-sunken/50 px-3 py-2">
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="procurement-inquiry-ratio-mark-available"
                                    checked={markPendingAvailable}
                                    onCheckedChange={(checked) =>
                                        setMarkPendingAvailable(
                                            Boolean(checked),
                                        )
                                    }
                                />
                                <Label
                                    htmlFor="procurement-inquiry-ratio-mark-available"
                                    className="cursor-pointer text-xs font-normal"
                                >
                                    同时将范围内「待回复」商品设为可供应
                                </Label>
                            </div>
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="procurement-inquiry-ratio-only-updatable"
                                    checked={onlyUpdatable}
                                    onCheckedChange={(checked) =>
                                        setOnlyUpdatable(Boolean(checked))
                                    }
                                />
                                <Label
                                    htmlFor="procurement-inquiry-ratio-only-updatable"
                                    className="cursor-pointer text-xs font-normal"
                                >
                                    仅看可更新项（{count}）
                                </Label>
                            </div>
                        </div>

                        {failed ? (
                            <p
                                role="alert"
                                className="text-body-compact text-destructive"
                            >
                                {getErrorMessage(
                                    quotes.error ?? offerings.error,
                                    "报价资料读取失败，请重试",
                                )}
                            </p>
                        ) : pending ? (
                            <p
                                role="status"
                                className="text-xs text-muted-foreground"
                            >
                                正在读取供应商报价…
                            </p>
                        ) : !suppliers.length ? (
                            <p className="text-xs text-muted-foreground">
                                未找到当前可用的供给关系或供应商报价，请补齐供给关系或登记报价。
                            </p>
                        ) : null}

                        {error && (
                            <p
                                role="alert"
                                className="text-body-compact text-destructive"
                            >
                                {error}
                            </p>
                        )}

                        <div className="max-h-72 overflow-auto rounded-md border">
                            <Table
                                data-density="compact"
                                className="w-full text-body-compact"
                            >
                                <TableHeader className="sticky top-0 z-10 bg-surface-sunken">
                                    <TableRow>
                                        <TableHead className="p-2 text-left">
                                            商品
                                        </TableHead>
                                        <TableHead className="p-2 text-left">
                                            来源供应商
                                        </TableHead>
                                        <TableHead className="p-2 text-right">
                                            当前供给价
                                        </TableHead>
                                        <TableHead className="p-2 text-right">
                                            调整后
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {visiblePreview.length === 0 ? (
                                        <TableRow>
                                            <TableCell
                                                colSpan={4}
                                                className="py-8 text-center text-xs text-muted-foreground"
                                            >
                                                当前筛选范围内没有可更新的商品报价
                                            </TableCell>
                                        </TableRow>
                                    ) : (
                                        visiblePreview.map((row) => (
                                            <TableRow
                                                key={row.line.line_id}
                                                className="border-t"
                                            >
                                                <TableCell className="p-2 whitespace-normal">
                                                    <div className="min-w-0">
                                                        <p className="truncate font-medium">
                                                            {
                                                                row.line
                                                                    .product_name
                                                            }
                                                        </p>
                                                        <p className="num text-xs text-muted-foreground">
                                                            {row.line.sku_code}
                                                        </p>
                                                    </div>
                                                </TableCell>
                                                <TableCell className="p-2 whitespace-normal">
                                                    {row.quote ? (
                                                        <div className="min-w-0">
                                                            <p className="truncate">
                                                                {
                                                                    row.supplierName
                                                                }
                                                            </p>
                                                            <p className="text-tiny text-muted-foreground">
                                                                {quoteKindLabel(
                                                                    row.quote,
                                                                )}
                                                            </p>
                                                        </div>
                                                    ) : (
                                                        <span className="text-xs text-muted-foreground">
                                                            —
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="p-2 text-right">
                                                    <MoneyValue
                                                        value={
                                                            row.existing
                                                                ?.prices[0]
                                                                ?.unit_price_gross
                                                        }
                                                    />
                                                </TableCell>
                                                <TableCell className="p-2 text-right">
                                                    {row.reason ? (
                                                        <span className="text-xs text-muted-foreground">
                                                            {row.reason}
                                                        </span>
                                                    ) : (
                                                        <MoneyValue
                                                            value={row.price}
                                                            display="exact"
                                                        />
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))
                                    )}
                                </TableBody>
                            </Table>
                        </div>
                    </DialogBody>
                    <DialogFooter className="sm:items-center">
                        <p className="mr-auto text-xs text-muted-foreground">
                            将覆盖 {count} 项单价和税率，其他商品保留原值。
                        </p>
                        <Button
                            id="procurement-inquiry-ratio-cancel"
                            type="button"
                            variant="outline"
                            onClick={() => setOpen(false)}
                        >
                            取消
                        </Button>
                        <Button
                            id="procurement-inquiry-ratio-apply"
                            type="button"
                            disabled={
                                disabled ||
                                pending ||
                                failed ||
                                !!error ||
                                !count ||
                                (basis === "supplier_quote" && !supplier)
                            }
                            onClick={handleApply}
                        >
                            应用到 {count} 项商品
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    )
}

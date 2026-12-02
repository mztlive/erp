"use client"

import * as React from "react"
import { useStore } from "@tanstack/react-form"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    ClipboardPasteIcon,
    CopyIcon,
    InfoIcon,
    MapPinIcon,
    PackageIcon,
    PlusIcon,
    SearchIcon,
    Trash2Icon,
    TruckIcon,
    UploadIcon,
    XIcon,
} from "lucide-react"
import {
    BusinessFailureState,
    DetailInlineTable,
    MoneyValue,
    TableRowActions,
    TableToolbarScope,
    detailWorkspaceStyles,
} from "@/components/business"
import { withForm } from "@/components/form"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { DatePicker } from "@/components/ui/date-picker"
import { Input } from "@/components/ui/input"
import { RequiredMark } from "@/components/ui/required-mark"
import {
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
} from "@/components/ui/sheet"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { SkuThumbnail } from "@/features/sales-orders/components/sku-thumbnail"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { deliveryProgress } from "../lib/delivery-progress"
import { summarizeInquiryDelivery } from "../lib/demand-delivery-pool"
import { demandFormDefaults } from "../lib/demand-form"
import {
    isLineQuantityValid,
    isLineReferencePriceValid,
    summarizeDemand,
} from "../lib/demand-summary"
import { inquiryDateInput, inquiryDateSeconds } from "../lib/format"
import type { InquiryLine, SalesInquiry } from "../types"
import {
    InquiryDemandBatchTermsPopover,
    type BatchDemandTermsPatch,
} from "./inquiry-demand-batch-terms-popover"
import {
    InquiryDeliveryWorkspace,
    type InquiryDeliveryWorkspaceTab,
} from "./inquiry-delivery-workspace"
import { InquiryDueDateBatchBar } from "./inquiry-due-date-batch-bar"

const INLINE_DATE_PICKER_CLASS =
    "w-full [&_[data-variant=control]]:border-transparent [&_[data-variant=control]]:bg-muted/52 [&_[data-variant=control]]:hover:bg-muted/85 [&_[data-variant=control]]:focus-visible:border-primary/65 [&_[data-variant=control]]:focus-visible:bg-card"

const FULFILLMENT_KIND_TAG: Record<InquiryLine["fulfillment_kind"], string> = {
    physical: "实物",
    virtual: "虚拟",
    service: "服务",
}

const PAGE_SIZE_OPTIONS = [20, 50, 100] as const

type DemandLineFilterKey =
    | "all"
    | "pending_delivery"
    | "missing_due_date"
    | "invalid_qty_or_price"
    | "missing_price"

type RemovedEntry = {
    line: InquiryLine
    index: number
}

export type DeliverySheetRequest = {
    nonce: number
    tab: InquiryDeliveryWorkspaceTab
    lineId?: string
}

type DemandLineRowProps = {
    form: React.ComponentProps<typeof InquiryDemandLines>["form"]
    line: InquiryLine
    index: number
    visibleIndex: number
    unit: string
    imageAssetId?: string
    selected: boolean
    disabled: boolean
    onToggleSelect: (
        lineId: string,
        checked: boolean,
        shiftKey: boolean,
    ) => void
    onOpenDelivery: (lineId: string, trigger: HTMLButtonElement | null) => void
    onDuplicate: (line: InquiryLine, index: number) => void
    onRemove: (line: InquiryLine, index: number) => void
    onVerticalNavigate: (
        column: "quantity" | "reference-price",
        targetVisibleIndex: number,
    ) => void
}

const DemandLineRow = React.memo(function DemandLineRow({
    form,
    line,
    index,
    visibleIndex,
    unit,
    imageAssetId,
    selected,
    disabled,
    onToggleSelect,
    onOpenDelivery,
    onDuplicate,
    onRemove,
    onVerticalNavigate,
}: DemandLineRowProps) {
    const shiftHeldRef = React.useRef(false)
    const prefix = `sales-inquiry-line-${toAutomationIdSegment(line.line_id)}`
    const progress = deliveryProgress({
        ...line,
        unit_code: unit,
    })
    const quantityValid = isLineQuantityValid(line)
    const priceValid = isLineReferencePriceValid(line)
    const specLine = [
        line.specification && line.specification !== "无规格"
            ? line.specification
            : null,
        `SKU ${line.sku_code}`,
    ]
        .filter(Boolean)
        .join(" · ")
    const deliveryOk = progress.complete && !progress.overAllocated

    const handleVerticalKeyDown = (
        event: React.KeyboardEvent<HTMLInputElement>,
        column: "quantity" | "reference-price",
    ) => {
        if (
            event.nativeEvent.isComposing ||
            event.altKey ||
            event.ctrlKey ||
            event.metaKey ||
            event.shiftKey
        ) {
            return
        }
        if (event.key === "Enter" || event.key === "ArrowDown") {
            event.preventDefault()
            onVerticalNavigate(column, visibleIndex + 1)
        } else if (event.key === "ArrowUp") {
            event.preventDefault()
            onVerticalNavigate(column, visibleIndex - 1)
        }
    }

    return (
        <TableRow data-state={selected ? "selected" : undefined}>
            <TableCell className="py-3 align-top">
                <div className="pt-1.5">
                    <NativeCheckbox
                        id={`${prefix}-select`}
                        aria-label={`选择${line.product_name}`}
                        checked={selected}
                        disabled={disabled}
                        onClick={(event) => {
                            shiftHeldRef.current = event.shiftKey
                        }}
                        onCheckedChange={(checked) => {
                            const withShift = shiftHeldRef.current
                            shiftHeldRef.current = false
                            onToggleSelect(line.line_id, checked, withShift)
                        }}
                    />
                </div>
            </TableCell>
            <TableCell className="whitespace-normal py-3 align-top">
                <div className="flex items-start gap-2.5">
                    <SkuThumbnail
                        className="size-10 rounded-md"
                        assetId={imageAssetId}
                        label={line.product_name}
                    />
                    <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                            <p className="min-w-0 font-medium text-foreground wrap-anywhere">
                                {line.product_name}
                            </p>
                            {line.fulfillment_kind !== "physical" && (
                                <span className="shrink-0 rounded-sm bg-muted px-1.5 py-0.5 text-tiny font-medium text-muted-foreground">
                                    {
                                        FULFILLMENT_KIND_TAG[
                                            line.fulfillment_kind
                                        ]
                                    }
                                </span>
                            )}
                        </div>
                        <p
                            className="num mt-0.5 truncate text-xs text-muted-foreground"
                            title={specLine}
                        >
                            {specLine}
                        </p>
                    </div>
                </div>
            </TableCell>
            <TableCell data-align="end" className="py-3 align-top">
                <form.Field name={`draft.lines[${index}].quantity`}>
                    {(qtyField) => (
                        <div className="flex items-center justify-end gap-1.5">
                            <Input
                                id={`${prefix}-quantity`}
                                data-demand-nav={`quantity-${visibleIndex}`}
                                size="sm"
                                aria-label={`${line.product_name}需求数量`}
                                aria-invalid={!quantityValid || undefined}
                                title={
                                    quantityValid
                                        ? undefined
                                        : "请输入大于 0 的有效数量"
                                }
                                inputMode="decimal"
                                placeholder="数量"
                                aria-required="true"
                                disabled={disabled}
                                className="num min-w-0 flex-1 text-right"
                                value={qtyField.state.value}
                                onBlur={qtyField.handleBlur}
                                onKeyDown={(event) =>
                                    handleVerticalKeyDown(event, "quantity")
                                }
                                onChange={(event) =>
                                    qtyField.handleChange(event.target.value)
                                }
                            />
                            {unit ? (
                                <span className="shrink-0 text-xs text-muted-foreground">
                                    {unit}
                                </span>
                            ) : null}
                        </div>
                    )}
                </form.Field>
            </TableCell>
            <TableCell data-align="end" className="py-3 align-top">
                <form.Field
                    name={`draft.lines[${index}].sales_reference_price_gross`}
                >
                    {(priceField) => (
                        <div className="relative min-w-0">
                            <span
                                aria-hidden="true"
                                className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-xs text-muted-foreground/70"
                            >
                                ¥
                            </span>
                            <Input
                                id={`${prefix}-reference-price`}
                                data-demand-nav={`reference-price-${visibleIndex}`}
                                size="sm"
                                aria-label={`${line.product_name}销售价（元）`}
                                aria-invalid={!priceValid || undefined}
                                title={
                                    priceValid
                                        ? undefined
                                        : "请输入非负金额（最多 4 位小数）"
                                }
                                className="num pl-6 text-right"
                                inputMode="decimal"
                                placeholder="选填"
                                disabled={disabled}
                                value={priceField.state.value ?? ""}
                                onBlur={priceField.handleBlur}
                                onKeyDown={(event) =>
                                    handleVerticalKeyDown(
                                        event,
                                        "reference-price",
                                    )
                                }
                                onChange={(event) =>
                                    priceField.handleChange(
                                        event.target.value.replaceAll(
                                            "¥",
                                            "",
                                        ) || null,
                                    )
                                }
                            />
                        </div>
                    )}
                </form.Field>
            </TableCell>
            <TableCell className="py-3 align-top">
                <form.Field name={`draft.lines[${index}].delivery_due_at`}>
                    {(dateField) => (
                        <DatePicker
                            id={`${prefix}-due-date`}
                            size="sm"
                            placeholder="选择日期"
                            disabled={disabled}
                            className={INLINE_DATE_PICKER_CLASS}
                            value={
                                inquiryDateInput(dateField.state.value) ||
                                undefined
                            }
                            onValueChange={(value) =>
                                dateField.handleChange(
                                    inquiryDateSeconds(value ?? ""),
                                )
                            }
                        />
                    )}
                </form.Field>
            </TableCell>
            <TableCell className="whitespace-normal py-3 align-top">
                <button
                    id={`${prefix}-delivery-trigger`}
                    type="button"
                    disabled={disabled}
                    onClick={(event) =>
                        onOpenDelivery(line.line_id, event.currentTarget)
                    }
                    className={cn(
                        "group/delivery -mx-1.5 -my-1 flex w-[calc(100%+0.75rem)] flex-col items-start gap-1 rounded-md px-1.5 py-1 text-left transition-colors",
                        "hover:bg-muted/70 focus-visible:outline-2 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-60",
                    )}
                >
                    <span className="flex w-full items-center justify-between gap-1">
                        <StatusBadge
                            className="h-auto min-h-5 max-w-full justify-start text-left whitespace-normal wrap-anywhere"
                            tone={deliveryOk ? "neutral" : "warning"}
                            label={progress.label}
                        />
                        <ChevronRightIcon
                            aria-hidden="true"
                            className="size-3.5 shrink-0 text-muted-foreground/45 transition-colors group-hover/delivery:text-primary"
                        />
                    </span>
                    {line.delivery_terms && (
                        <span
                            className="line-clamp-2 text-xs text-muted-foreground wrap-anywhere"
                            title={line.delivery_terms}
                        >
                            {line.delivery_terms}
                        </span>
                    )}
                </button>
            </TableCell>
            <TableCell className="sticky right-0 z-1 bg-card py-3 align-top group-hover/row:bg-row-hover group-data-[state=selected]/row:bg-row-selected">
                <TableRowActions
                    moreId={`${prefix}-more`}
                    moreLabel={`${line.product_name}更多操作`}
                    moreIconOnly
                    actions={[
                        {
                            id: `${prefix}-edit-delivery`,
                            label:
                                line.fulfillment_kind === "physical"
                                    ? "配送"
                                    : "交付",
                            icon: TruckIcon,
                            disabled,
                            onClick: (event) =>
                                onOpenDelivery(
                                    line.line_id,
                                    event.currentTarget as HTMLButtonElement,
                                ),
                        },
                        {
                            id: `${prefix}-duplicate`,
                            label: "复制一行",
                            icon: CopyIcon,
                            placement: "menu",
                            disabled,
                            onClick: () => onDuplicate(line, index),
                        },
                        {
                            id: `${prefix}-remove`,
                            label: "移除",
                            icon: Trash2Icon,
                            placement: "inline",
                            destructive: true,
                            disabled,
                            onClick: () => onRemove(line, index),
                        },
                    ]}
                />
            </TableCell>
        </TableRow>
    )
})

export const InquiryDemandLines = withForm({
    defaultValues: demandFormDefaults,
    props: {
        inquiry: undefined as SalesInquiry | undefined,
        disabled: false,
        selectedIds: new Set<string>() as ReadonlySet<string>,
        onSelectedIdsChange: (() => undefined) as (next: Set<string>) => void,
        onAddProducts: (() => undefined) as () => void,
        onImport: undefined as (() => void) | undefined,
        onOpenUnifiedAddress: undefined as (() => void) | undefined,
        onOpenPaste: undefined as
            | ((
                  filteredLines: readonly InquiryLine[],
                  isFiltered: boolean,
              ) => void)
            | undefined,
        onBatchDueDate: undefined as ((date: string) => void) | undefined,
        onBatchTerms: undefined as
            | ((patch: BatchDemandTermsPatch) => void)
            | undefined,
        deliverySheetRequest: null as DeliverySheetRequest | null,
        filteredLinesRef: undefined as
            | React.RefObject<readonly InquiryLine[]>
            | undefined,
    },
    render: function DemandLines({
        form,
        inquiry,
        disabled,
        selectedIds,
        onSelectedIdsChange,
        onAddProducts,
        onImport,
        onOpenUnifiedAddress,
        onOpenPaste,
        onBatchDueDate,
        onBatchTerms,
        deliverySheetRequest,
        filteredLinesRef,
    }) {
        const lines = useStore(form.store, (state) => state.values.draft.lines)
        const skuKey = lines.map((line) => line.sku_id).join(",")
        const skuIds = React.useMemo(
            () => (skuKey ? [...new Set(skuKey.split(","))] : []),
            [skuKey],
        )
        const skuDetails = useInquirySkuDetailsQuery(skuIds)
        const unitLabel = React.useCallback(
            (code: string) =>
                skuDetails.units.get(code) ??
                (skuDetails.isPending ? "加载中" : ""),
            [skuDetails.isPending, skuDetails.units],
        )

        const [filter, setFilter] = React.useState<DemandLineFilterKey>("all")
        const [searchQuery, setSearchQuery] = React.useState("")
        const [page, setPage] = React.useState(1)
        const [pageSize, setPageSize] = React.useState<number>(20)
        const [workspaceOpen, setWorkspaceOpen] = React.useState(false)
        const [workspaceTab, setWorkspaceTab] =
            React.useState<InquiryDeliveryWorkspaceTab>("product")
        const [activeLineId, setActiveLineId] = React.useState<string | null>(
            null,
        )
        const [removed, setRemoved] = React.useState<RemovedEntry[]>([])
        const returnFocus = React.useRef<HTMLButtonElement | null>(null)
        const tableScopeRef = React.useRef<HTMLDivElement | null>(null)
        const lastAnchorIdRef = React.useRef<string | null>(null)

        const selectedIdsRef = React.useRef(selectedIds)
        selectedIdsRef.current = selectedIds

        React.useEffect(() => {
            if (!deliverySheetRequest) return
            setWorkspaceTab(deliverySheetRequest.tab)
            setActiveLineId(
                deliverySheetRequest.lineId ??
                    form.getFieldValue("draft.lines")[0]?.line_id ??
                    null,
            )
            setWorkspaceOpen(true)
        }, [deliverySheetRequest, form])

        React.useEffect(() => {
            setPage(1)
        }, [filter, searchQuery, pageSize])

        const summary = React.useMemo(
            () =>
                summarizeDemand({
                    draft: { lines, note: "" },
                } as typeof demandFormDefaults),
            [lines],
        )

        const deliverySummary = React.useMemo(
            () => summarizeInquiryDelivery(lines, inquiry),
            [inquiry, lines],
        )

        const counts = React.useMemo(() => {
            let pendingDelivery = 0
            let missingDueDate = 0
            let invalidQtyOrPrice = 0
            let missingPrice = 0
            for (const line of lines) {
                if (!deliveryProgress(line).complete) pendingDelivery += 1
                if (!line.delivery_due_at) missingDueDate += 1
                if (
                    !isLineQuantityValid(line) ||
                    !isLineReferencePriceValid(line)
                ) {
                    invalidQtyOrPrice += 1
                }
                if (!line.sales_reference_price_gross?.trim()) {
                    missingPrice += 1
                }
            }
            return {
                all: lines.length,
                pendingDelivery,
                missingDueDate,
                invalidQtyOrPrice,
                missingPrice,
            }
        }, [lines])

        const filteredEntries = React.useMemo(() => {
            const needle = searchQuery.trim().toLowerCase()
            const entries: { line: InquiryLine; index: number }[] = []
            for (let index = 0; index < lines.length; index += 1) {
                const line = lines[index]!
                if (
                    filter === "pending_delivery" &&
                    deliveryProgress(line).complete
                ) {
                    continue
                }
                if (filter === "missing_due_date" && line.delivery_due_at) {
                    continue
                }
                if (
                    filter === "invalid_qty_or_price" &&
                    isLineQuantityValid(line) &&
                    isLineReferencePriceValid(line)
                ) {
                    continue
                }
                if (
                    filter === "missing_price" &&
                    line.sales_reference_price_gross?.trim()
                ) {
                    continue
                }
                if (needle) {
                    const matched = [
                        line.product_name,
                        line.specification,
                        line.sku_code,
                    ].some((field) => field.toLowerCase().includes(needle))
                    if (!matched) continue
                }
                entries.push({ line, index })
            }
            return entries
        }, [filter, lines, searchQuery])

        const filteredLines = React.useMemo(
            () => filteredEntries.map((entry) => entry.line),
            [filteredEntries],
        )
        const filteredEntriesRef = React.useRef(filteredEntries)
        filteredEntriesRef.current = filteredEntries
        if (filteredLinesRef) {
            filteredLinesRef.current = filteredLines
        }

        const totalPages = Math.max(
            1,
            Math.ceil(filteredEntries.length / pageSize),
        )
        const safePage = Math.min(page, totalPages)
        const startOffset = (safePage - 1) * pageSize
        const pageEntries = filteredEntries.slice(
            startOffset,
            startOffset + pageSize,
        )

        const handleToggleSelect = React.useCallback(
            (lineId: string, checked: boolean, shiftKey: boolean) => {
                const next = new Set(selectedIdsRef.current)
                const entries = filteredEntriesRef.current
                const anchorId = lastAnchorIdRef.current
                if (shiftKey && anchorId && anchorId !== lineId) {
                    const anchorIndex = entries.findIndex(
                        (entry) => entry.line.line_id === anchorId,
                    )
                    const currentIndex = entries.findIndex(
                        (entry) => entry.line.line_id === lineId,
                    )
                    if (anchorIndex >= 0 && currentIndex >= 0) {
                        const start = Math.min(anchorIndex, currentIndex)
                        const end = Math.max(anchorIndex, currentIndex)
                        for (let i = start; i <= end; i += 1) {
                            const targetId = entries[i]!.line.line_id
                            if (checked) next.add(targetId)
                            else next.delete(targetId)
                        }
                        onSelectedIdsChange(next)
                        lastAnchorIdRef.current = lineId
                        return
                    }
                }

                if (checked) next.add(lineId)
                else next.delete(lineId)
                lastAnchorIdRef.current = lineId
                onSelectedIdsChange(next)
            },
            [onSelectedIdsChange],
        )

        const handleOpenDelivery = React.useCallback(
            (lineId: string, trigger: HTMLButtonElement | null) => {
                returnFocus.current = trigger
                setActiveLineId(lineId)
                setWorkspaceTab("product")
                setWorkspaceOpen(true)
            },
            [],
        )

        const handleDuplicate = React.useCallback(
            (line: InquiryLine, index: number) => {
                if (disabled) return
                const current = form.getFieldValue("draft.lines")
                if (current.length >= 200) {
                    toast.add({
                        title: "已达商品数量上限",
                        description: "单张询价最多包含 200 条商品需求。",
                        type: "warning",
                    })
                    return
                }
                const cloned: InquiryLine = {
                    ...line,
                    line_id: crypto.randomUUID(),
                    allocations: line.allocations.map((address) => ({
                        ...address,
                        allocation_id: crypto.randomUUID(),
                    })),
                }
                form.insertFieldValue("draft.lines", index + 1, cloned)
                toast.add({
                    title: "已复制商品需求行",
                    description: `已复制「${line.product_name}」，可分别调整交期或配送地址。`,
                    type: "success",
                })
            },
            [disabled, form],
        )

        const handleRemoveLine = React.useCallback(
            (line: InquiryLine, index: number) => {
                if (disabled) return
                setRemoved([{ line, index }])
                form.removeFieldValue("draft.lines", index)
                if (selectedIdsRef.current.has(line.line_id)) {
                    const next = new Set(selectedIdsRef.current)
                    next.delete(line.line_id)
                    onSelectedIdsChange(next)
                }
            },
            [disabled, form, onSelectedIdsChange],
        )

        const handleVerticalNavigate = React.useCallback(
            (
                column: "quantity" | "reference-price",
                targetVisibleIndex: number,
            ) => {
                if (targetVisibleIndex < 0) return
                const target =
                    tableScopeRef.current?.querySelector<HTMLInputElement>(
                        `input[data-demand-nav="${column}-${targetVisibleIndex}"]`,
                    )
                if (!target) return
                target.focus()
                target.select()
            },
            [],
        )

        const removeSelected = (currentLines: readonly InquiryLine[]) => {
            if (disabled) return
            const entries = currentLines.flatMap((line, index) =>
                selectedIds.has(line.line_id) ? [{ line, index }] : [],
            )
            if (entries.length === 0) return
            const ids = new Set(entries.map((entry) => entry.line.line_id))
            form.setFieldValue(
                "draft.lines",
                currentLines.filter((line) => !ids.has(line.line_id)),
            )
            setRemoved(entries)
            onSelectedIdsChange(new Set())
        }

        const activeLine =
            lines.find((line) => line.line_id === activeLineId) ?? lines[0]
        const selectedCount = lines.filter((line) =>
            selectedIds.has(line.line_id),
        ).length
        const selectedFilteredCount = filteredEntries.filter((entry) =>
            selectedIds.has(entry.line.line_id),
        ).length
        const pageLineIds = pageEntries.map((entry) => entry.line.line_id)
        const selectedOnPageCount = pageLineIds.filter((id) =>
            selectedIds.has(id),
        ).length
        const allOnPageSelected =
            pageLineIds.length > 0 && selectedOnPageCount === pageLineIds.length
        const someOnPageSelected =
            selectedOnPageCount > 0 && selectedOnPageCount < pageLineIds.length

        const isFiltered = filter !== "all" || Boolean(searchQuery.trim())
        const showFilterToolbar = lines.length > 0
        const showPagination =
            lines.length > 20 || filteredEntries.length > pageSize
        const useBoundedScroll = pageEntries.length > 8

        const filterPills: {
            key: DemandLineFilterKey
            label: string
            count: number
            tone?: "warning" | "destructive" | "neutral"
        }[] = [
            { key: "all", label: "全部", count: counts.all },
            {
                key: "pending_delivery",
                label: "待完善配送",
                count: counts.pendingDelivery,
                tone: "warning",
            },
            {
                key: "missing_due_date",
                label: "缺交付日",
                count: counts.missingDueDate,
            },
            {
                key: "invalid_qty_or_price",
                label: "数量或价格异常",
                count: counts.invalidQtyOrPrice,
                tone: "destructive",
            },
            {
                key: "missing_price",
                label: "未填销售价",
                count: counts.missingPrice,
            },
        ]

        return (
            <div ref={tableScopeRef} className="space-y-2.5">
                <TableToolbarScope>
                    {skuDetails.error && (
                        <BusinessFailureState
                            id="sales-inquiry-demand-sku-details"
                            title="商品图片与单位资料读取失败"
                            error={skuDetails.error}
                            onRetry={() => void skuDetails.refetch()}
                        />
                    )}

                    {showFilterToolbar && (
                        <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
                            <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                                <div className="relative w-56 max-w-full">
                                    <SearchIcon
                                        className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                                        aria-hidden="true"
                                    />
                                    <Input
                                        id="sales-inquiry-lines-search"
                                        size="sm"
                                        value={searchQuery}
                                        onChange={(event) =>
                                            setSearchQuery(event.target.value)
                                        }
                                        placeholder="搜索商品名称、规格、SKU…"
                                        className="pr-7 pl-8"
                                    />
                                    {searchQuery ? (
                                        <button
                                            id="sales-inquiry-lines-search-clear"
                                            type="button"
                                            aria-label="清空搜索"
                                            className="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer text-muted-foreground hover:text-foreground"
                                            onClick={() => setSearchQuery("")}
                                        >
                                            <XIcon
                                                className="size-3.5"
                                                aria-hidden="true"
                                            />
                                        </button>
                                    ) : null}
                                </div>

                                <div
                                    role="group"
                                    aria-label="商品状态筛选"
                                    className="flex flex-wrap items-center gap-1"
                                >
                                    {filterPills.map((pill) => {
                                        const active = filter === pill.key
                                        return (
                                            <button
                                                key={pill.key}
                                                id={`sales-inquiry-lines-filter-${pill.key}`}
                                                type="button"
                                                aria-pressed={active}
                                                onClick={() =>
                                                    setFilter(pill.key)
                                                }
                                                className={cn(
                                                    "inline-flex h-control-sm cursor-pointer items-center gap-1 rounded-md px-2.5 text-xs transition-colors",
                                                    active
                                                        ? "bg-sidebar-accent font-medium text-sidebar-accent-foreground"
                                                        : pill.tone ===
                                                            "destructive"
                                                          ? "bg-destructive-soft/60 text-destructive-soft-foreground hover:bg-destructive-soft"
                                                          : pill.tone ===
                                                              "warning"
                                                            ? "bg-warning-soft/70 text-warning-soft-foreground hover:bg-warning-soft"
                                                            : "bg-muted/65 text-muted-foreground hover:bg-muted hover:text-foreground",
                                                )}
                                            >
                                                <span>{pill.label}</span>
                                                <span className="num">
                                                    {pill.count}
                                                </span>
                                            </button>
                                        )
                                    })}
                                </div>
                            </div>

                            {filteredEntries.length > 0 &&
                            (filteredEntries.length > pageSize ||
                                lines.length > 20) ? (
                                <span className="num text-xs text-muted-foreground">
                                    显示第 {startOffset + 1}–
                                    {Math.min(
                                        startOffset + pageSize,
                                        filteredEntries.length,
                                    )}{" "}
                                    项，共 {filteredEntries.length} 项
                                </span>
                            ) : null}
                        </div>
                    )}

                    {lines.length > 0 && selectedCount > 0 && (
                        <div
                            role="region"
                            aria-label="已选商品批量操作"
                            className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-primary/20 bg-sidebar-accent/55 px-3 py-1.5 text-body-compact"
                        >
                            <div className="flex flex-wrap items-center gap-1.5">
                                <span className="font-medium text-sidebar-accent-foreground">
                                    已选{" "}
                                    <span className="num">{selectedCount}</span>{" "}
                                    /{" "}
                                    <span className="num">{lines.length}</span>{" "}
                                    项
                                </span>
                                {selectedFilteredCount <
                                    filteredEntries.length && (
                                    <Button
                                        id="sales-inquiry-batch-select-all-filtered"
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        disabled={disabled}
                                        onClick={() => {
                                            const next = new Set(selectedIds)
                                            for (const entry of filteredEntries) {
                                                next.add(entry.line.line_id)
                                            }
                                            onSelectedIdsChange(next)
                                        }}
                                    >
                                        全选当前
                                        {isFiltered ? "筛选结果" : "全部"}{" "}
                                        {filteredEntries.length} 项
                                    </Button>
                                )}
                                <span
                                    aria-hidden="true"
                                    className="mx-0.5 h-3.5 w-px bg-primary/20"
                                />
                                {onOpenUnifiedAddress ? (
                                    <Button
                                        id="sales-inquiry-selection-batch-address"
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        className="text-primary hover:bg-card/80 hover:text-primary"
                                        disabled={disabled}
                                        onClick={onOpenUnifiedAddress}
                                    >
                                        <MapPinIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                            className="size-3.5"
                                        />
                                        批量设地址
                                    </Button>
                                ) : null}
                                {onBatchDueDate ? (
                                    <InquiryDueDateBatchBar
                                        idPrefix="sales-inquiry-selection-due-date"
                                        compactTrigger
                                        count={selectedCount}
                                        total={lines.length}
                                        disabled={disabled}
                                        onApply={onBatchDueDate}
                                    />
                                ) : null}
                                {onBatchTerms ? (
                                    <InquiryDemandBatchTermsPopover
                                        idPrefix="sales-inquiry-selection-batch-terms"
                                        compactTrigger
                                        count={selectedCount}
                                        total={lines.length}
                                        disabled={disabled}
                                        onApply={onBatchTerms}
                                    />
                                ) : null}
                                <Button
                                    id="sales-inquiry-selection-address-overview"
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    className="text-foreground hover:bg-card/80"
                                    disabled={disabled}
                                    onClick={() => {
                                        setWorkspaceTab("overview")
                                        setActiveLineId(
                                            activeLineId ??
                                                lines[0]?.line_id ??
                                                null,
                                        )
                                        setWorkspaceOpen(true)
                                    }}
                                >
                                    <TruckIcon
                                        aria-hidden="true"
                                        data-icon="inline-start"
                                        className="size-3.5"
                                    />
                                    地址总览
                                </Button>
                                {onOpenPaste ? (
                                    <Button
                                        id="sales-inquiry-selection-paste"
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        className="text-foreground hover:bg-card/80"
                                        disabled={disabled}
                                        onClick={() =>
                                            onOpenPaste(
                                                filteredLines,
                                                isFiltered,
                                            )
                                        }
                                    >
                                        <ClipboardPasteIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                            className="size-3.5"
                                        />
                                        批量粘贴
                                    </Button>
                                ) : null}
                                <Button
                                    id="sales-inquiry-batch-remove-selected"
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    className={
                                        detailWorkspaceStyles.quietDangerButton
                                    }
                                    disabled={disabled}
                                    onClick={() => removeSelected(lines)}
                                >
                                    <Trash2Icon
                                        aria-hidden="true"
                                        data-icon="inline-start"
                                    />
                                    移除所选
                                </Button>
                            </div>
                            <Button
                                id="sales-inquiry-batch-due-date-clear-selection"
                                type="button"
                                variant="ghost"
                                size="xs"
                                disabled={disabled}
                                onClick={() => onSelectedIdsChange(new Set())}
                            >
                                清空选择
                            </Button>
                        </div>
                    )}

                    {removed.length > 0 && (
                        <div
                            className="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-muted/50 px-3.5 py-2 text-body-compact"
                            role="status"
                        >
                            <span>
                                {removed.length === 1
                                    ? `已移除「${removed[0]!.line.product_name}」`
                                    : `已移除 ${removed.length} 项商品`}
                            </span>
                            <Button
                                id="sales-inquiry-undo-remove"
                                type="button"
                                size="xs"
                                variant="ghost"
                                className={
                                    detailWorkspaceStyles.inlineLinkButton
                                }
                                disabled={disabled}
                                onClick={() => {
                                    const current = [
                                        ...form.getFieldValue("draft.lines"),
                                    ]
                                    for (const entry of removed) {
                                        current.splice(
                                            Math.min(
                                                entry.index,
                                                current.length,
                                            ),
                                            0,
                                            entry.line,
                                        )
                                    }
                                    form.setFieldValue("draft.lines", current)
                                    setRemoved([])
                                }}
                            >
                                撤销
                            </Button>
                        </div>
                    )}

                    {lines.length === 0 ? (
                        <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-12 text-center">
                            <div className="flex size-10 items-center justify-center rounded-full bg-muted text-muted-foreground">
                                <PackageIcon
                                    aria-hidden="true"
                                    className="size-5"
                                />
                            </div>
                            <div className="space-y-1">
                                <p className="text-body-compact font-medium text-foreground">
                                    尚未添加询价商品
                                </p>
                                <p className="max-w-md text-xs text-muted-foreground">
                                    {onImport
                                        ? "从公司商品池选择商品，或直接导入客户选品工作簿。"
                                        : "从公司商品池选择商品，填写数量、交付日与配送地址。"}
                                </p>
                            </div>
                            <div className="mt-1 flex flex-wrap items-center justify-center gap-2">
                                <Button
                                    id="sales-inquiry-empty-add-products"
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={disabled}
                                    onClick={onAddProducts}
                                >
                                    <PlusIcon
                                        aria-hidden="true"
                                        data-icon="inline-start"
                                    />
                                    添加商品
                                </Button>
                                {onImport && (
                                    <Button
                                        id="sales-inquiry-empty-import"
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className={
                                            detailWorkspaceStyles.subtleButton
                                        }
                                        disabled={disabled}
                                        onClick={onImport}
                                    >
                                        <UploadIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                        />
                                        导入客户选品
                                    </Button>
                                )}
                            </div>
                        </div>
                    ) : (
                        <DetailInlineTable
                            frame="none"
                            className={cn(
                                "min-w-0 border-t border-border/70",
                                useBoundedScroll &&
                                    "[&>[data-slot=table-container]]:max-h-[calc(100dvh-20rem)] [&>[data-slot=table-container]]:min-h-64 [&>[data-slot=table-container]]:overflow-y-auto",
                            )}
                        >
                            <Table className="min-w-[1000px] table-fixed">
                                <TableHeader className="sticky top-0 z-10 bg-card">
                                    <TableRow>
                                        <TableHead className="w-10">
                                            <NativeCheckbox
                                                id="sales-inquiry-lines-select-all"
                                                aria-label="全选当前页"
                                                checked={allOnPageSelected}
                                                indeterminate={
                                                    someOnPageSelected
                                                }
                                                disabled={
                                                    disabled ||
                                                    pageLineIds.length === 0
                                                }
                                                onCheckedChange={(checked) => {
                                                    const next = new Set(
                                                        selectedIds,
                                                    )
                                                    for (const id of pageLineIds) {
                                                        if (checked)
                                                            next.add(id)
                                                        else next.delete(id)
                                                    }
                                                    onSelectedIdsChange(next)
                                                }}
                                            />
                                        </TableHead>
                                        <TableHead>商品 / 规格</TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-32"
                                        >
                                            需求数量
                                            <RequiredMark />
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="w-36"
                                        >
                                            销售价（选填）
                                        </TableHead>
                                        <TableHead className="w-48">
                                            要求交付日
                                        </TableHead>
                                        <TableHead className="w-44">
                                            配送 / 交付
                                        </TableHead>
                                        <TableHead className="sticky right-0 z-20 w-36 text-right">
                                            操作
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {pageEntries.length === 0 ? (
                                        <TableRow>
                                            <TableCell
                                                colSpan={7}
                                                className="py-10 text-center text-muted-foreground"
                                            >
                                                当前筛选条件下没有匹配的商品。
                                                <Button
                                                    id="sales-inquiry-lines-reset-filter"
                                                    type="button"
                                                    variant="ghost"
                                                    size="xs"
                                                    className={cn(
                                                        "ml-1",
                                                        detailWorkspaceStyles.inlineLinkButton,
                                                    )}
                                                    onClick={() => {
                                                        setSearchQuery("")
                                                        setFilter("all")
                                                    }}
                                                >
                                                    查看全部商品
                                                </Button>
                                            </TableCell>
                                        </TableRow>
                                    ) : (
                                        pageEntries.map(
                                            ({ line, index }, visibleIndex) => (
                                                <DemandLineRow
                                                    key={line.line_id}
                                                    form={form}
                                                    line={line}
                                                    index={index}
                                                    visibleIndex={visibleIndex}
                                                    unit={unitLabel(
                                                        line.unit_code,
                                                    )}
                                                    imageAssetId={skuDetails.images.get(
                                                        line.sku_id,
                                                    )}
                                                    selected={selectedIds.has(
                                                        line.line_id,
                                                    )}
                                                    disabled={disabled}
                                                    onToggleSelect={
                                                        handleToggleSelect
                                                    }
                                                    onOpenDelivery={
                                                        handleOpenDelivery
                                                    }
                                                    onDuplicate={
                                                        handleDuplicate
                                                    }
                                                    onRemove={handleRemoveLine}
                                                    onVerticalNavigate={
                                                        handleVerticalNavigate
                                                    }
                                                />
                                            ),
                                        )
                                    )}
                                </TableBody>
                            </Table>
                            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border/70 py-2">
                                <div className="flex flex-wrap items-center gap-3">
                                    <Button
                                        id="sales-inquiry-lines-inline-add"
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className={
                                            detailWorkspaceStyles.inlineLinkButton
                                        }
                                        disabled={disabled}
                                        onClick={onAddProducts}
                                    >
                                        <PlusIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                        />
                                        继续添加商品
                                    </Button>

                                    <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
                                        <span>
                                            共{" "}
                                            <span className="num font-medium text-foreground">
                                                {summary.lineCount}
                                            </span>{" "}
                                            项商品
                                        </span>
                                        {summary.referenceTotal !== null ? (
                                            <span>
                                                销售参考合计{" "}
                                                <MoneyValue
                                                    value={
                                                        summary.referenceTotal
                                                    }
                                                    display="exact"
                                                    showHint={false}
                                                />
                                            </span>
                                        ) : null}
                                    </div>
                                </div>

                                {showPagination ? (
                                    <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                                        <div className="inline-flex items-center gap-1">
                                            <span>每页</span>
                                            <div className="inline-flex items-center rounded-md bg-muted/65 p-0.5">
                                                {PAGE_SIZE_OPTIONS.map(
                                                    (size) => (
                                                        <button
                                                            key={size}
                                                            id={`sales-inquiry-lines-pagesize-${size}`}
                                                            type="button"
                                                            aria-pressed={
                                                                pageSize ===
                                                                size
                                                            }
                                                            onClick={() =>
                                                                setPageSize(
                                                                    size,
                                                                )
                                                            }
                                                            className={cn(
                                                                "num cursor-pointer rounded-sm px-2 py-0.5 text-xs transition-colors",
                                                                pageSize ===
                                                                    size
                                                                    ? "bg-card font-medium text-foreground shadow-2xs"
                                                                    : "text-muted-foreground hover:text-foreground",
                                                            )}
                                                        >
                                                            {size}
                                                        </button>
                                                    ),
                                                )}
                                            </div>
                                        </div>
                                        <span className="num">
                                            第 {safePage} / {totalPages} 页
                                        </span>
                                        <div className="flex items-center gap-1">
                                            <Button
                                                id="sales-inquiry-lines-page-prev"
                                                type="button"
                                                variant="outline"
                                                size="icon-sm"
                                                aria-label="上一页"
                                                disabled={safePage <= 1}
                                                onClick={() =>
                                                    setPage((current) =>
                                                        Math.max(
                                                            1,
                                                            current - 1,
                                                        ),
                                                    )
                                                }
                                            >
                                                <ChevronLeftIcon aria-hidden="true" />
                                            </Button>
                                            <Button
                                                id="sales-inquiry-lines-page-next"
                                                type="button"
                                                variant="outline"
                                                size="icon-sm"
                                                aria-label="下一页"
                                                disabled={
                                                    safePage >= totalPages
                                                }
                                                onClick={() =>
                                                    setPage((current) =>
                                                        Math.min(
                                                            totalPages,
                                                            current + 1,
                                                        ),
                                                    )
                                                }
                                            >
                                                <ChevronRightIcon aria-hidden="true" />
                                            </Button>
                                        </div>
                                    </div>
                                ) : null}
                            </div>
                        </DetailInlineTable>
                    )}

                    <Sheet
                        open={workspaceOpen}
                        onOpenChange={(open) => {
                            setWorkspaceOpen(open)
                            if (!open) setActiveLineId(null)
                        }}
                    >
                        <SheetContent
                            size="detail"
                            closeButtonId="sales-inquiry-delivery-close"
                            finalFocus={returnFocus}
                        >
                            <SheetHeader className="gap-1 bg-card pt-5 pb-1">
                                <SheetTitle>配送与交付</SheetTitle>
                                <SheetDescription className="num">
                                    {deliverySummary.physicalCount > 0 ? (
                                        <>
                                            共 {lines.length} 项商品 ·{" "}
                                            {deliverySummary.uniqueAddressCount}{" "}
                                            个去重地址 · 已完善{" "}
                                            {
                                                deliverySummary.completePhysicalCount
                                            }
                                            /{deliverySummary.physicalCount} 项
                                            {deliverySummary.pendingPhysicalCount >
                                            0 ? (
                                                <>
                                                    {" "}
                                                    ·{" "}
                                                    <span className="font-medium text-warning-soft-foreground">
                                                        {
                                                            deliverySummary.pendingPhysicalCount
                                                        }{" "}
                                                        项待完善
                                                    </span>
                                                </>
                                            ) : null}
                                        </>
                                    ) : (
                                        <>共 {lines.length} 项非实物交付商品</>
                                    )}
                                </SheetDescription>
                            </SheetHeader>
                            <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-card">
                                <InquiryDeliveryWorkspace
                                    form={form}
                                    tab={workspaceTab}
                                    onTabChange={setWorkspaceTab}
                                    activeLineId={
                                        activeLine?.line_id ??
                                        lines[0]?.line_id ??
                                        null
                                    }
                                    onActiveLineIdChange={setActiveLineId}
                                    inquiry={inquiry}
                                    disabled={disabled}
                                    unitLabel={unitLabel}
                                    skuImages={skuDetails.images}
                                    deliverySummary={deliverySummary}
                                />
                            </div>
                            <SheetFooter className="justify-between border-t border-border/60 bg-card">
                                <p className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
                                    <InfoIcon
                                        className="size-3.5 shrink-0 text-muted-foreground/70"
                                        aria-hidden="true"
                                    />
                                    <span>
                                        {inquiry
                                            ? "关闭后请在页面保存需求；已有销售占用的地址不可替换或移除。"
                                            : "关闭后点击右上角“创建询价草稿”保存。"}
                                    </span>
                                </p>
                                <Button
                                    id="sales-inquiry-delivery-done"
                                    type="button"
                                    className="min-w-20"
                                    onClick={() => setWorkspaceOpen(false)}
                                >
                                    完成
                                </Button>
                            </SheetFooter>
                        </SheetContent>
                    </Sheet>
                </TableToolbarScope>
            </div>
        )
    },
})

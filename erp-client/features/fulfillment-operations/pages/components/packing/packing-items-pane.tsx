"use client"

import { useMemo, useRef, useState } from "react"
import {
    CheckIcon,
    LayersIcon,
    PackagePlusIcon,
    ScissorsIcon,
    SearchIcon,
    SparklesIcon,
    XIcon,
} from "lucide-react"
import {
    CoverageRatioBar,
    OptionCombobox,
    sourceAccentForIndex,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type {
    DeliveryDestination,
    DeliveryPackage,
} from "../../../lib/delivery-packing"
import { packingQuantity } from "../../../lib/packing-allocation"
import { packingLineKey, type PackingIndex } from "../../../lib/packing-index"
import { positiveQuantity } from "../fulfillment-task-quantities"
import {
    PackingVirtualList,
    type PackingVirtualListHandle,
} from "./packing-virtual-list"

export type ItemFilterTab =
    | "all"
    | "unpacked"
    | "balanced"
    | "overpacked"
    | "zero"

/** 左货栏：商品数量配平、Shift 连选、包裹归属定位与批量装箱。 */
export function PackingItemsPane({
    idPrefix,
    destination,
    index,
    parcels,
    selectedLineIds,
    filterByParcelId,
    highlightedLineId,
    disabled,
    inspectorMode,
    itemName,
    itemSku,
    itemUnit,
    onSelectLineIds,
    onClearParcelFilter,
    onChangeDispatch,
    onFillSelected,
    onZeroSelected,
    onPackSelectedNew,
    onPackSelectedToExisting,
    onPackSelectedIndividually,
    onOpenSplitLine,
    onRebalanceLine,
    onFocusParcel,
}: {
    idPrefix: string
    destination: DeliveryDestination
    index: PackingIndex
    parcels: readonly DeliveryPackage[]
    selectedLineIds: ReadonlySet<string>
    filterByParcelId: string | null
    highlightedLineId: string | null
    disabled: boolean
    inspectorMode: boolean
    itemName: (lineId: string, idx?: number) => string
    itemSku: (lineId: string) => string
    itemUnit: (lineId: string) => string
    onSelectLineIds: (next: Set<string>) => void
    onClearParcelFilter: () => void
    onChangeDispatch: (lineId: string, quantity: string) => void
    onFillSelected: (lineIds: readonly string[]) => void
    onZeroSelected: (lineIds: readonly string[]) => void
    onPackSelectedNew: (lineIds: readonly string[]) => void
    onPackSelectedToExisting: (
        parcelId: string,
        lineIds: readonly string[],
    ) => void
    onPackSelectedIndividually: (lineIds: readonly string[]) => void
    onOpenSplitLine: (
        lineId: string,
        totalQty: string,
        sourceParcelId?: string,
    ) => void
    onRebalanceLine: (lineId: string) => void
    onFocusParcel: (parcelId: string, lineId: string) => void
}) {
    const [tab, setTab] = useState<ItemFilterTab>("all")
    const [search, setSearch] = useState("")
    const lastAnchorIndex = useRef<number | null>(null)
    const listRef = useRef<PackingVirtualListHandle>(null)

    const destSeg = toAutomationIdSegment(destination.key)
    const summary = index.destSummary.get(destination.key)

    const filterParcel = filterByParcelId
        ? parcels.find((p) => p.id === filterByParcelId)
        : undefined
    const filterParcelNo = filterParcel
        ? (index.parcelGlobalIndex.get(filterParcel.id) ?? 1)
        : 0
    const filterParcelLineIds = useMemo(() => {
        if (!filterParcel) return null
        return new Set(
            filterParcel.items.map((entry) => entry.delivery_line_id),
        )
    }, [filterParcel])

    const normalizedSearch = search.trim().toLocaleLowerCase()
    const visibleItems = useMemo(() => {
        return destination.items.filter((item, itemIdx) => {
            if (
                filterParcelLineIds &&
                !filterParcelLineIds.has(item.delivery_line_id)
            ) {
                return false
            }
            const bal = index.lineBalance.get(
                packingLineKey(destination.key, item.delivery_line_id),
            )
            if (tab === "unpacked" && bal?.status !== "unpacked") return false
            if (tab === "balanced" && bal?.status !== "balanced") return false
            if (tab === "overpacked" && bal?.status !== "overpacked")
                return false
            if (tab === "zero" && bal?.status !== "zero") return false
            if (!normalizedSearch) return true
            const hay =
                `${itemName(item.delivery_line_id, itemIdx)} ${itemSku(item.delivery_line_id)}`.toLocaleLowerCase()
            return hay.includes(normalizedSearch)
        })
    }, [
        destination.items,
        destination.key,
        filterParcelLineIds,
        index.lineBalance,
        itemName,
        itemSku,
        normalizedSearch,
        tab,
    ])

    const visibleIdSet = useMemo(
        () => new Set(visibleItems.map((entry) => entry.delivery_line_id)),
        [visibleItems],
    )
    const visibleSelectedCount = useMemo(
        () =>
            visibleItems.filter((entry) =>
                selectedLineIds.has(entry.delivery_line_id),
            ).length,
        [selectedLineIds, visibleItems],
    )

    const selectedList = useMemo(
        () =>
            destination.items
                .map((entry) => entry.delivery_line_id)
                .filter((id) => selectedLineIds.has(id)),
        [destination.items, selectedLineIds],
    )

    const existingParcelOptions = useMemo(
        () =>
            parcels.map((parcel, idx) => {
                const no = index.parcelGlobalIndex.get(parcel.id) ?? idx + 1
                const tracking = parcel.tracking_no.trim()
                return {
                    value: parcel.id,
                    label: `包裹 #${no}${tracking ? ` (${tracking})` : ` (${parcel.items.length}种)`}`,
                }
            }),
        [index.parcelGlobalIndex, parcels],
    )

    const toggleRow = (lineId: string, rowIdx: number, shiftKey: boolean) => {
        const next = new Set(selectedLineIds)
        const shouldSelect = !next.has(lineId)
        if (
            shiftKey &&
            lastAnchorIndex.current != null &&
            lastAnchorIndex.current !== rowIdx
        ) {
            const start = Math.min(lastAnchorIndex.current, rowIdx)
            const end = Math.max(lastAnchorIndex.current, rowIdx)
            for (let i = start; i <= end; i += 1) {
                const target = visibleItems[i]
                if (!target) continue
                if (shouldSelect) next.add(target.delivery_line_id)
                else next.delete(target.delivery_line_id)
            }
        } else {
            if (shouldSelect) next.add(lineId)
            else next.delete(lineId)
        }
        lastAnchorIndex.current = rowIdx
        onSelectLineIds(next)
    }

    const shiftPressedRef = useRef(false)

    const activeTotal = summary?.activeItems ?? 0
    const balancedCount = summary?.balancedItems ?? 0
    const showFilterTabs =
        destination.items.length > 8 ||
        (summary?.unpackedItems ?? 0) > 0 ||
        (summary?.overpackedItems ?? 0) > 0 ||
        (summary?.zeroItems ?? 0) > 0 ||
        tab !== "all"
    const showSearch = destination.items.length > 8 || Boolean(search.trim())
    const showFooterBar =
        destination.items.length > 5 ||
        (summary?.unpackedItems ?? 0) > 0 ||
        (summary?.overpackedItems ?? 0) > 0

    return (
        <div
            aria-label="商品配平清单"
            className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-card"
        >
            {/* 单行原地变形工具栏 */}
            <div
                className={cn(
                    "flex min-h-10 shrink-0 flex-wrap items-center justify-between gap-2 border-b px-4 py-2 transition-colors",
                    selectedList.length > 0
                        ? "border-info-border/70 bg-info-soft/50"
                        : "border-border/60 bg-surface-sunken/20",
                )}
            >
                {selectedList.length > 0 ? (
                    <>
                        <div className="flex flex-wrap items-center gap-1.5">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已选 {selectedList.length} 项
                            </span>
                            {visibleSelectedCount < visibleItems.length ? (
                                <Button
                                    id={`${idPrefix}-items-select-visible`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() => {
                                        const next = new Set(selectedLineIds)
                                        for (const entry of visibleItems) {
                                            next.add(entry.delivery_line_id)
                                        }
                                        onSelectLineIds(next)
                                    }}
                                >
                                    全选当前 ({visibleItems.length})
                                </Button>
                            ) : null}
                            <Button
                                id={`${idPrefix}-items-clear-selection`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                onClick={() => onSelectLineIds(new Set())}
                            >
                                取消
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                            {!inspectorMode ? (
                                <>
                                    <Button
                                        id={`${idPrefix}-items-pack-new`}
                                        type="button"
                                        size="xs"
                                        variant="secondary"
                                        disabled={disabled}
                                        onClick={() =>
                                            onPackSelectedNew(selectedList)
                                        }
                                    >
                                        <PackagePlusIcon aria-hidden="true" />
                                        打成 1 个新包
                                    </Button>
                                    {existingParcelOptions.length > 0 ? (
                                        <OptionCombobox
                                            id={`${idPrefix}-items-pack-into`}
                                            size="sm"
                                            options={existingParcelOptions}
                                            value={null}
                                            allowClear={false}
                                            disabled={disabled}
                                            placeholder="装入已有包"
                                            aria-label="将所选商品装入已有包裹"
                                            className="w-36"
                                            onValueChange={(value) => {
                                                if (value) {
                                                    onPackSelectedToExisting(
                                                        value,
                                                        selectedList,
                                                    )
                                                }
                                            }}
                                        />
                                    ) : null}
                                    <Button
                                        id={`${idPrefix}-items-pack-individual`}
                                        type="button"
                                        size="xs"
                                        variant="outline"
                                        disabled={disabled}
                                        onClick={() =>
                                            onPackSelectedIndividually(
                                                selectedList,
                                            )
                                        }
                                    >
                                        各自成包
                                    </Button>
                                </>
                            ) : null}
                            <Button
                                id={`${idPrefix}-items-fill-selected`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                disabled={disabled}
                                onClick={() => onFillSelected(selectedList)}
                            >
                                填余量
                            </Button>
                            <Button
                                id={`${idPrefix}-items-zero-selected`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                disabled={disabled}
                                onClick={() => onZeroSelected(selectedList)}
                            >
                                设 0 不发
                            </Button>
                        </div>
                    </>
                ) : (
                    <>
                        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                            <span className="text-xs font-semibold text-foreground">
                                ① 待发商品
                            </span>
                            {!showFilterTabs ? (
                                (summary?.overpackedItems ?? 0) > 0 ? (
                                    <span className="num text-tiny text-destructive">
                                        · 超装 {summary!.overpackedItems} 种
                                    </span>
                                ) : (summary?.unpackedItems ?? 0) > 0 ? (
                                    <span className="num text-tiny text-warning-soft-foreground">
                                        · 未装 {summary!.unpackedItems} 种
                                    </span>
                                ) : activeTotal > 0 &&
                                  balancedCount === activeTotal ? (
                                    <span className="num text-tiny text-success">
                                        · {destination.items.length}{" "}
                                        种（全配平）
                                    </span>
                                ) : (
                                    <span className="num text-tiny text-muted-foreground">
                                        · {destination.items.length} 种
                                    </span>
                                )
                            ) : null}
                            {showFilterTabs
                                ? (
                                      [
                                          {
                                              key: "all",
                                              label: `全部 ${destination.items.length}`,
                                              show: true,
                                          },
                                          {
                                              key: "unpacked",
                                              label: `未装完 ${summary?.unpackedItems ?? 0}`,
                                              show: true,
                                          },
                                          {
                                              key: "balanced",
                                              label: `已配平 ${summary?.balancedItems ?? 0}`,
                                              show: true,
                                          },
                                          {
                                              key: "overpacked",
                                              label: `超装 ${summary?.overpackedItems ?? 0}`,
                                              show:
                                                  (summary?.overpackedItems ??
                                                      0) > 0 ||
                                                  tab === "overpacked",
                                          },
                                          {
                                              key: "zero",
                                              label: `不发 ${summary?.zeroItems ?? 0}`,
                                              show:
                                                  (summary?.zeroItems ?? 0) >
                                                      0 || tab === "zero",
                                          },
                                      ] as const
                                  )
                                      .filter((item) => item.show)
                                      .map((item) => (
                                          <Button
                                              key={item.key}
                                              id={`${idPrefix}-items-tab-${item.key}`}
                                              type="button"
                                              size="xs"
                                              variant={
                                                  tab === item.key
                                                      ? "secondary"
                                                      : "ghost"
                                              }
                                              aria-pressed={tab === item.key}
                                              onClick={() => setTab(item.key)}
                                          >
                                              {item.label}
                                          </Button>
                                      ))
                                : null}
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            {showSearch ? (
                                <div className="relative min-w-28 max-w-52 flex-[1_1_9rem]">
                                    <SearchIcon
                                        aria-hidden="true"
                                        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                                    />
                                    <Input
                                        id={`${idPrefix}-items-search`}
                                        type="search"
                                        size="sm"
                                        aria-label="搜索当前地址商品或SKU"
                                        placeholder="搜商品名 / SKU"
                                        value={search}
                                        onChange={(event) =>
                                            setSearch(event.target.value)
                                        }
                                        className="pl-7"
                                    />
                                </div>
                            ) : null}
                            {visibleItems.length > 1 ? (
                                <label
                                    htmlFor={`${idPrefix}-items-check-all`}
                                    className="inline-flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground select-none hover:text-foreground"
                                >
                                    <NativeCheckbox
                                        id={`${idPrefix}-items-check-all`}
                                        aria-label="勾选当前筛选商品"
                                        checked={
                                            visibleItems.length > 0 &&
                                            visibleSelectedCount ===
                                                visibleItems.length
                                        }
                                        indeterminate={
                                            visibleSelectedCount > 0 &&
                                            visibleSelectedCount <
                                                visibleItems.length
                                        }
                                        disabled={
                                            disabled ||
                                            visibleItems.length === 0
                                        }
                                        onCheckedChange={(checked) => {
                                            const next = new Set(
                                                selectedLineIds,
                                            )
                                            for (const entry of visibleItems) {
                                                if (checked) {
                                                    next.add(
                                                        entry.delivery_line_id,
                                                    )
                                                } else {
                                                    next.delete(
                                                        entry.delivery_line_id,
                                                    )
                                                }
                                            }
                                            onSelectLineIds(next)
                                        }}
                                    />
                                    全选
                                </label>
                            ) : null}
                        </div>
                    </>
                )}
            </div>

            {filterParcel ? (
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-info-border/50 bg-info-soft/40 px-3 py-1.5 text-xs">
                    <span>
                        当前仅看{" "}
                        <strong className="num font-medium">
                            包裹 #{filterParcelNo}
                        </strong>{" "}
                        内商品（{filterParcel.items.length} 项）
                    </span>
                    <Button
                        id={`${idPrefix}-items-clear-parcel-filter`}
                        type="button"
                        size="xs"
                        variant="ghost"
                        onClick={onClearParcelFilter}
                    >
                        <XIcon aria-hidden="true" />
                        显示全部
                    </Button>
                </div>
            ) : null}

            <PackingVirtualList
                ref={listRef}
                items={visibleItems}
                estimateRowHeight={76}
                getKey={(item) => item.delivery_line_id}
                renderRow={(item, rowIdx) => {
                    const lineId = item.delivery_line_id
                    const lineSeg = toAutomationIdSegment(lineId)
                    const key = packingLineKey(destination.key, lineId)
                    const balance = index.lineBalance.get(key)
                    const assignments = index.lineAssignments.get(key) ?? []
                    const name = itemName(lineId, rowIdx)
                    const sku = itemSku(lineId)
                    const unitLabel = itemUnit(lineId)
                    const checked = selectedLineIds.has(lineId)
                    const inputId = `fulfillment-packing-${destSeg}-${lineSeg}-quantity`
                    const isZero = balance?.status === "zero"
                    const isHighlighted = highlightedLineId === lineId
                    const singleAssignment =
                        assignments.length === 1 ? assignments[0] : undefined
                    const singleParcel = singleAssignment
                        ? parcels.find(
                              (p) => p.id === singleAssignment.parcelId,
                          )
                        : undefined
                    const canSplitUnpacked =
                        balance?.status === "unpacked" &&
                        compareDecimal(balance.remaining, "1", 6) > 0
                    const canSplitSingleParcel =
                        balance?.status === "balanced" &&
                        singleParcel &&
                        singleParcel.items.length === 1 &&
                        compareDecimal(singleAssignment!.quantity, "1", 6) > 0

                    return (
                        <div
                            id={`fulfillment-packing-item-row-${destSeg}-${lineSeg}`}
                            className={cn(
                                "flex flex-wrap items-start gap-2.5 px-4 py-3 transition-colors",
                                checked && "bg-info-soft/35",
                                isZero && "opacity-60",
                                isHighlighted &&
                                    "bg-info-soft/50 ring-1 ring-inset ring-info-border motion-safe:animate-pulse",
                            )}
                        >
                            <div className="pt-0.5">
                                <NativeCheckbox
                                    id={`${idPrefix}-item-check-${lineSeg}`}
                                    aria-label={`选择商品 ${name}`}
                                    checked={checked}
                                    disabled={disabled}
                                    onPointerDown={(event) => {
                                        shiftPressedRef.current = event.shiftKey
                                    }}
                                    onKeyDown={(event) => {
                                        shiftPressedRef.current = event.shiftKey
                                    }}
                                    onCheckedChange={() => {
                                        const isShift = shiftPressedRef.current
                                        shiftPressedRef.current = false
                                        toggleRow(lineId, rowIdx, isShift)
                                    }}
                                />
                            </div>
                            <div className="min-w-36 flex-1 space-y-0.5">
                                <p className="wrap-anywhere text-body-compact font-medium text-foreground">
                                    {name}
                                </p>
                                {sku ? (
                                    <p className="num text-xs text-muted-foreground">
                                        {sku}
                                    </p>
                                ) : null}
                                {assignments.length > 0 ? (
                                    <div className="flex flex-wrap items-center gap-1 pt-1">
                                        {assignments
                                            .slice(0, 3)
                                            .map((entry) => {
                                                const accent =
                                                    sourceAccentForIndex(
                                                        entry.parcelNo - 1,
                                                    )
                                                return (
                                                    <button
                                                        key={entry.parcelId}
                                                        id={`${idPrefix}-line-${lineSeg}-parcel-${toAutomationIdSegment(entry.parcelId)}`}
                                                        type="button"
                                                        onClick={() =>
                                                            onFocusParcel(
                                                                entry.parcelId,
                                                                lineId,
                                                            )
                                                        }
                                                        className={cn(
                                                            "num inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-tiny transition-opacity hover:opacity-85",
                                                            accent.chipClass,
                                                        )}
                                                    >
                                                        包裹 {entry.parcelNo} ×
                                                        {packingQuantity(
                                                            entry.quantity,
                                                        )}
                                                    </button>
                                                )
                                            })}
                                        {assignments.length > 3 ? (
                                            <span className="num text-tiny text-muted-foreground">
                                                +{assignments.length - 3} 包
                                            </span>
                                        ) : null}
                                    </div>
                                ) : null}
                            </div>

                            <div className="flex flex-col items-end gap-1">
                                <div className="flex items-center gap-1.5">
                                    <Input
                                        id={inputId}
                                        size="sm"
                                        aria-label={`${name} · ${destination.recipient || "收货地址"} · 本次发货`}
                                        inputMode="decimal"
                                        disabled={
                                            disabled ||
                                            destination.pending_address
                                        }
                                        value={balance?.dispatch ?? "0"}
                                        className="num w-16 border-input/85 bg-surface-control px-2 text-right shadow-none"
                                        onFocus={(event) =>
                                            event.currentTarget.select()
                                        }
                                        onChange={(event) =>
                                            onChangeDispatch(
                                                lineId,
                                                event.target.value,
                                            )
                                        }
                                    />
                                    <span className="num text-tiny text-muted-foreground">
                                        / {packingQuantity(item.quantity)}{" "}
                                        {unitLabel}
                                    </span>
                                    {!destination.pending_address &&
                                    positiveQuantity(item.quantity) &&
                                    balance?.dispatch !== item.quantity ? (
                                        <Button
                                            id={`${inputId}-fill`}
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                            className="h-auto px-1"
                                            disabled={disabled}
                                            onClick={() =>
                                                onChangeDispatch(
                                                    lineId,
                                                    item.quantity,
                                                )
                                            }
                                        >
                                            全发
                                        </Button>
                                    ) : null}
                                </div>

                                <div className="flex flex-wrap items-center justify-end gap-1 text-tiny">
                                    {balance?.status === "balanced" ? (
                                        <>
                                            <span className="inline-flex items-center gap-0.5 text-success">
                                                <CheckIcon
                                                    aria-hidden="true"
                                                    className="size-3"
                                                />
                                                已配平
                                            </span>
                                            {!inspectorMode &&
                                            canSplitSingleParcel ? (
                                                <Button
                                                    id={`${idPrefix}-line-${lineSeg}-split`}
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    className="h-5 px-1 text-tiny"
                                                    disabled={disabled}
                                                    onClick={() =>
                                                        onOpenSplitLine(
                                                            lineId,
                                                            singleAssignment!
                                                                .quantity,
                                                            singleAssignment!
                                                                .parcelId,
                                                        )
                                                    }
                                                >
                                                    <ScissorsIcon aria-hidden="true" />
                                                    拆箱
                                                </Button>
                                            ) : null}
                                        </>
                                    ) : balance?.status === "unpacked" ? (
                                        <>
                                            <span className="num text-warning-soft-foreground">
                                                未装{" "}
                                                {packingQuantity(
                                                    balance.remaining,
                                                )}
                                            </span>
                                            {!inspectorMode ? (
                                                <>
                                                    <Button
                                                        id={`${idPrefix}-line-${lineSeg}-quick-pack`}
                                                        type="button"
                                                        size="xs"
                                                        variant="outline"
                                                        className="h-5 px-1.5 text-tiny"
                                                        disabled={disabled}
                                                        onClick={() =>
                                                            onPackSelectedNew([
                                                                lineId,
                                                            ])
                                                        }
                                                    >
                                                        <LayersIcon aria-hidden="true" />
                                                        打新包
                                                    </Button>
                                                    {canSplitUnpacked ? (
                                                        <Button
                                                            id={`${idPrefix}-line-${lineSeg}-split`}
                                                            type="button"
                                                            size="xs"
                                                            variant="ghost"
                                                            className="h-5 px-1 text-tiny"
                                                            disabled={disabled}
                                                            onClick={() =>
                                                                onOpenSplitLine(
                                                                    lineId,
                                                                    balance.remaining,
                                                                )
                                                            }
                                                        >
                                                            <ScissorsIcon aria-hidden="true" />
                                                            拆多箱
                                                        </Button>
                                                    ) : null}
                                                </>
                                            ) : null}
                                        </>
                                    ) : balance?.status === "overpacked" ? (
                                        <>
                                            <span className="num text-destructive">
                                                超装{" "}
                                                {packingQuantity(
                                                    balance.remaining,
                                                ).replace("-", "")}
                                            </span>
                                            {!inspectorMode ? (
                                                <Button
                                                    id={`${idPrefix}-line-${lineSeg}-rebalance`}
                                                    type="button"
                                                    size="xs"
                                                    variant="outline"
                                                    className="h-5 px-1.5 text-tiny"
                                                    disabled={disabled}
                                                    onClick={() =>
                                                        onRebalanceLine(lineId)
                                                    }
                                                >
                                                    <SparklesIcon aria-hidden="true" />
                                                    自动扣减
                                                </Button>
                                            ) : null}
                                        </>
                                    ) : balance?.status === "zero" ? (
                                        <span className="text-muted-foreground">
                                            本次不发
                                        </span>
                                    ) : (
                                        <span className="text-destructive">
                                            数量无效
                                        </span>
                                    )}
                                </div>
                            </div>
                        </div>
                    )
                }}
            />

            {!visibleItems.length ? (
                <p className="py-8 text-center text-xs text-muted-foreground">
                    当前筛选下没有商品
                </p>
            ) : null}

            {showFooterBar ? (
                <div className="flex shrink-0 items-center justify-between gap-3 border-t border-border/60 bg-surface-sunken/35 px-4 py-2 text-xs">
                    <span className="num text-muted-foreground">
                        配平进度 {balancedCount} / {activeTotal} 种
                        {visibleIdSet.size !== destination.items.length
                            ? ` · 当前显示 ${visibleIdSet.size} 项`
                            : ""}
                    </span>
                    <CoverageRatioBar
                        full={summary?.balancedItems ?? 0}
                        over={summary?.overpackedItems ?? 0}
                        uncovered={summary?.unpackedItems ?? 0}
                        labels={{
                            full: "已配平",
                            over: "超装",
                            uncovered: "未装完",
                        }}
                        showLegend={false}
                        height="default"
                        ariaLabel="商品装箱配平进度"
                        className="w-32"
                    />
                </div>
            ) : null}
        </div>
    )
}

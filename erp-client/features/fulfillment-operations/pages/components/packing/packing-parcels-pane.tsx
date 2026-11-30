"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import {
    CheckIcon,
    ChevronDownIcon,
    ChevronRightIcon,
    ClipboardPasteIcon,
    EllipsisIcon,
    FilterIcon,
    LayersIcon,
    PackagePlusIcon,
    PlusIcon,
    ScissorsIcon,
    SearchIcon,
    Trash2Icon,
    XIcon,
} from "lucide-react"
import {
    BusinessStatusBadge,
    OptionCombobox,
    sourceAccentForIndex,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import { compactFixed } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import {
    packingSum,
    type DeliveryDestination,
    type DeliveryPackage,
} from "../../../lib/delivery-packing"
import {
    guessCarrierFromTrackingNo,
    normalizePackingQuantity,
    packingQuantity,
} from "../../../lib/packing-allocation"
import { packingLineKey, type PackingIndex } from "../../../lib/packing-index"

/** 右箱栏：独立包裹列表、默认折叠商品明细、扫码回车跨地址连打单号与未装箱收尾。 */
export function PackingParcelsPane({
    idPrefix,
    destination,
    index,
    parcels,
    selectedLineIds,
    filterByParcelId,
    highlightedParcelId,
    highlightedItemLineId,
    forceExpandParcelId,
    multiAddress = false,
    disabled,
    inspectorMode,
    itemName,
    itemUnit,
    onPatchParcel,
    onChangeParcelItemQty,
    onRemoveParcelItem,
    onMoveParcelItem,
    onRemoveParcel,
    onMergeParcels,
    onAddEmptyParcel,
    onAddSelectedToParcel,
    onPackRemainingMerged,
    onPackRemainingIndividually,
    onOpenPasteTracking,
    onOpenSplitParcel,
    onToggleFilterByParcel,
    onAdvanceAfterLastTracking,
}: {
    idPrefix: string
    destination: DeliveryDestination
    index: PackingIndex
    parcels: readonly DeliveryPackage[]
    selectedLineIds: ReadonlySet<string>
    filterByParcelId: string | null
    highlightedParcelId: string | null
    highlightedItemLineId: string | null
    forceExpandParcelId?: string | null
    lastCarrierUsed?: string
    multiAddress?: boolean
    disabled: boolean
    inspectorMode: boolean
    itemName: (lineId: string) => string
    itemUnit: (lineId: string) => string
    onPatchParcel: (
        parcelId: string,
        updater: (parcel: DeliveryPackage) => DeliveryPackage,
    ) => void
    onChangeParcelItemQty: (
        parcelId: string,
        lineId: string,
        quantity: string,
    ) => void
    onRemoveParcelItem: (parcelId: string, lineId: string) => void
    onMoveParcelItem: (
        fromParcelId: string,
        toParcelId: string,
        lineId: string,
    ) => void
    onRemoveParcel: (parcelId: string) => void
    onMergeParcels: (
        parcelIds: readonly string[],
        preferredPrimaryId?: string,
    ) => void
    onAddEmptyParcel: () => void
    onAddSelectedToParcel: (parcelId: string) => void
    onPackRemainingMerged: () => void
    onPackRemainingIndividually: () => void
    onOpenPasteTracking: () => void
    onOpenSplitParcel: (parcelId: string) => void
    onToggleFilterByParcel: (parcelId: string) => void
    onAdvanceAfterLastTracking?: () => void
}) {
    const [tab, setTab] = useState<"all" | "missing">("all")
    const [expandedMap, setExpandedMap] = useState<Record<string, boolean>>({})
    const [parcelSearchMap, setParcelSearchMap] = useState<
        Record<string, string>
    >({})
    const listRef = useRef<HTMLDivElement>(null)

    const summary = index.destSummary.get(destination.key)
    const missingCount = summary?.missingLogisticsCount ?? 0

    const visibleParcels = useMemo(() => {
        if (tab === "missing") {
            return parcels.filter(
                (parcel) =>
                    !parcel.carrier.trim() || !parcel.tracking_no.trim(),
            )
        }
        return parcels
    }, [parcels, tab])

    useEffect(() => {
        if (!highlightedParcelId) return
        setExpandedMap((current) => ({
            ...current,
            [highlightedParcelId]: true,
        }))
        requestAnimationFrame(() => {
            const node = document.getElementById(
                `fulfillment-packing-parcel-card-${toAutomationIdSegment(highlightedParcelId)}`,
            )
            node?.scrollIntoView({ block: "nearest", behavior: "smooth" })
        })
    }, [highlightedParcelId])

    useEffect(() => {
        if (!forceExpandParcelId) return
        setExpandedMap((current) => ({
            ...current,
            [forceExpandParcelId]: true,
        }))
    }, [forceExpandParcelId])

    const isExpanded = (parcel: DeliveryPackage) => {
        if (Object.hasOwn(expandedMap, parcel.id)) {
            return Boolean(expandedMap[parcel.id])
        }
        if (forceExpandParcelId === parcel.id) return true
        if (highlightedParcelId === parcel.id) return true
        if (parcel.items.length === 0) return true
        return parcel.items.some((entry) => {
            const bal = index.lineBalance.get(
                packingLineKey(destination.key, entry.delivery_line_id),
            )
            return bal?.status === "overpacked" || bal?.status === "invalid"
        })
    }

    const focusNextEmptyTracking = (currentParcelId: string): boolean => {
        const currentIdx = parcels.findIndex((p) => p.id === currentParcelId)
        const ordered = [
            ...parcels.slice(currentIdx + 1),
            ...parcels.slice(0, Math.max(0, currentIdx)),
        ]
        const nextEmpty = ordered.find((p) => !p.tracking_no.trim())
        if (!nextEmpty) return false
        const nextSeg = toAutomationIdSegment(nextEmpty.id)
        const target = document.getElementById(
            `fulfillment-packing-package-${nextSeg}-tracking`,
        ) as HTMLInputElement | null
        if (!target) return false
        target.focus()
        target.select()
        return true
    }

    const allCollapsed =
        visibleParcels.length > 0 &&
        visibleParcels.every((parcel) => !isExpanded(parcel))

    return (
        <div
            aria-label="包裹与物流单号"
            className="@container/parcels flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-surface-sunken/30"
        >
            {/* 栏头 */}
            <div className="flex min-h-10 shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border/60 bg-surface-sunken/45 px-4 py-2">
                <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-xs font-semibold text-foreground">
                        ② 包裹与物流
                    </span>
                    <span className="num text-tiny text-muted-foreground">
                        · {parcels.length} 包
                    </span>
                    {missingCount > 0 || tab === "missing" ? (
                        parcels.length > 1 ? (
                            <Button
                                id={`${idPrefix}-parcels-tab-missing`}
                                type="button"
                                size="xs"
                                variant={
                                    tab === "missing" ? "secondary" : "ghost"
                                }
                                className="h-5 px-1.5 text-tiny text-warning-soft-foreground hover:text-warning-soft-foreground"
                                aria-pressed={tab === "missing"}
                                onClick={() =>
                                    setTab(
                                        tab === "missing" ? "all" : "missing",
                                    )
                                }
                            >
                                （缺 <span className="num">{missingCount}</span>
                                ）
                            </Button>
                        ) : (
                            <span className="num text-tiny text-warning-soft-foreground">
                                （缺 {missingCount}）
                            </span>
                        )
                    ) : parcels.length > 0 ? (
                        <span className="inline-flex items-center gap-1 text-tiny text-success">
                            <CheckIcon aria-hidden="true" className="size-3" />
                            已齐
                        </span>
                    ) : null}
                </div>

                <div className="flex flex-wrap items-center gap-1">
                    {multiAddress && parcels.length > 1 ? (
                        <Button
                            id={`${idPrefix}-parcels-paste-tracking`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            disabled={disabled}
                            onClick={onOpenPasteTracking}
                        >
                            <ClipboardPasteIcon aria-hidden="true" />
                            粘贴本地址
                        </Button>
                    ) : null}
                    {!inspectorMode ? (
                        <Button
                            id={`${idPrefix}-parcels-add-empty`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            disabled={disabled}
                            onClick={onAddEmptyParcel}
                        >
                            <PlusIcon aria-hidden="true" />
                            新增包裹
                        </Button>
                    ) : null}
                    {visibleParcels.length > 1 ? (
                        <Button
                            id={`${idPrefix}-parcels-toggle-expand`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            onClick={() => {
                                const nextValue = allCollapsed
                                const nextMap: Record<string, boolean> = {}
                                for (const parcel of parcels) {
                                    nextMap[parcel.id] = nextValue
                                }
                                setExpandedMap(nextMap)
                            }}
                        >
                            {allCollapsed ? "展开明细" : "收起明细"}
                        </Button>
                    ) : null}
                </div>
            </div>

            <div
                ref={listRef}
                className="min-h-0 flex-1 space-y-2.5 overflow-y-auto overscroll-contain p-4"
            >
                {visibleParcels.map((parcel, idx) => {
                    const parcelNo =
                        index.parcelGlobalIndex.get(parcel.id) ?? idx + 1
                    const parcelSeg = toAutomationIdSegment(parcel.id)
                    const fieldPrefix = `fulfillment-packing-package-${parcelSeg}`
                    const accent = sourceAccentForIndex(parcelNo - 1)
                    const expanded = isExpanded(parcel)
                    const isDup = index.duplicateParcelIds.has(parcel.id)
                    const sameDestPeer = index.sameDestDuplicatePeer.get(
                        parcel.id,
                    )
                    const isFilled =
                        Boolean(parcel.carrier.trim()) &&
                        Boolean(parcel.tracking_no.trim())
                    const totalQty = parcel.items.length
                        ? compactFixed(
                              packingSum(
                                  parcel.items.map((entry) => entry.quantity),
                              ),
                          )
                        : "0"
                    const isHighlighted = highlightedParcelId === parcel.id
                    const isFiltering = filterByParcelId === parcel.id
                    const searchQuery = (parcelSearchMap[parcel.id] ?? "")
                        .trim()
                        .toLocaleLowerCase()
                    const displayedItems = searchQuery
                        ? parcel.items.filter((entry) =>
                              itemName(entry.delivery_line_id)
                                  .toLocaleLowerCase()
                                  .includes(searchQuery),
                          )
                        : parcel.items
                    const peerOptions = parcels
                        .filter((other) => other.id !== parcel.id)
                        .map((other, otherIdx) => ({
                            id: other.id,
                            label: `包裹 #${index.parcelGlobalIndex.get(other.id) ?? otherIdx + 1}`,
                        }))

                    return (
                        <section
                            key={parcel.id}
                            id={`fulfillment-packing-parcel-card-${parcelSeg}`}
                            aria-label={`包裹 #${parcelNo}`}
                            className={cn(
                                "space-y-2 rounded-lg border border-border/70 border-l-4 bg-card p-3 transition-colors",
                                isDup
                                    ? "border-l-destructive bg-destructive-soft/20"
                                    : isFilled
                                      ? "border-l-success"
                                      : "border-l-warning",
                                isHighlighted &&
                                    "ring-2 ring-info-border motion-safe:animate-pulse",
                            )}
                        >
                            {/* 卡片顶栏 */}
                            <div className="flex items-center justify-between gap-1.5">
                                <div className="flex min-w-0 items-center gap-1.5">
                                    <span
                                        className={cn(
                                            "num rounded border px-1.5 py-0.5 text-tiny whitespace-nowrap",
                                            accent.chipClass,
                                        )}
                                    >
                                        包裹 #{parcelNo}
                                    </span>
                                    <span className="num truncate text-tiny text-muted-foreground">
                                        {parcel.items.length} 种共 {totalQty}
                                    </span>
                                    {isDup ? (
                                        <BusinessStatusBadge
                                            tone="destructive"
                                            label="单号重复"
                                        />
                                    ) : isFilled ? (
                                        <span className="inline-flex items-center gap-0.5 text-tiny text-success">
                                            <CheckIcon
                                                aria-hidden="true"
                                                className="size-3"
                                            />
                                        </span>
                                    ) : null}
                                </div>

                                <div className="flex shrink-0 items-center gap-0.5">
                                    <Button
                                        id={`${idPrefix}-parcel-toggle-${parcelSeg}`}
                                        type="button"
                                        size="xs"
                                        variant={
                                            expanded ? "secondary" : "ghost"
                                        }
                                        aria-expanded={expanded}
                                        onClick={() =>
                                            setExpandedMap((current) => ({
                                                ...current,
                                                [parcel.id]: !expanded,
                                            }))
                                        }
                                    >
                                        {expanded ? "收起" : "明细"}
                                        {expanded ? (
                                            <ChevronDownIcon aria-hidden="true" />
                                        ) : (
                                            <ChevronRightIcon aria-hidden="true" />
                                        )}
                                    </Button>
                                    {!inspectorMode ||
                                    (parcel.items.length > 0 &&
                                        parcels.length > 1) ? (
                                        <DropdownMenu>
                                            <DropdownMenuTrigger
                                                id={`${idPrefix}-parcel-more-${parcelSeg}`}
                                                render={
                                                    <Button
                                                        type="button"
                                                        size="icon-xs"
                                                        variant="ghost"
                                                        aria-label={`包裹 ${parcelNo} 更多操作`}
                                                        disabled={disabled}
                                                    />
                                                }
                                            >
                                                <EllipsisIcon aria-hidden="true" />
                                            </DropdownMenuTrigger>
                                            <DropdownMenuContent align="end">
                                                {parcel.items.length > 0 &&
                                                parcels.length > 1 ? (
                                                    <DropdownMenuItem
                                                        id={`${idPrefix}-parcel-filter-${parcelSeg}`}
                                                        onClick={() =>
                                                            onToggleFilterByParcel(
                                                                parcel.id,
                                                            )
                                                        }
                                                    >
                                                        <FilterIcon aria-hidden="true" />
                                                        {isFiltering
                                                            ? "取消左侧商品筛选"
                                                            : "在左侧筛出此包商品"}
                                                    </DropdownMenuItem>
                                                ) : null}
                                                {!inspectorMode &&
                                                parcel.items.length > 0 ? (
                                                    <DropdownMenuItem
                                                        id={`${fieldPrefix}-split`}
                                                        onClick={() =>
                                                            onOpenSplitParcel(
                                                                parcel.id,
                                                            )
                                                        }
                                                    >
                                                        <ScissorsIcon aria-hidden="true" />
                                                        拆分包裹
                                                    </DropdownMenuItem>
                                                ) : null}
                                                {!inspectorMode
                                                    ? peerOptions.map(
                                                          (peer) => (
                                                              <DropdownMenuItem
                                                                  key={peer.id}
                                                                  id={`${idPrefix}-parcel-${parcelSeg}-merge-into-${toAutomationIdSegment(peer.id)}`}
                                                                  onClick={() =>
                                                                      onMergeParcels(
                                                                          [
                                                                              peer.id,
                                                                              parcel.id,
                                                                          ],
                                                                          peer.id,
                                                                      )
                                                                  }
                                                              >
                                                                  <LayersIcon aria-hidden="true" />
                                                                  合并到{" "}
                                                                  {peer.label}
                                                              </DropdownMenuItem>
                                                          ),
                                                      )
                                                    : null}
                                                {!inspectorMode ? (
                                                    <DropdownMenuItem
                                                        id={`${idPrefix}-parcel-${parcelSeg}-remove`}
                                                        onClick={() =>
                                                            onRemoveParcel(
                                                                parcel.id,
                                                            )
                                                        }
                                                    >
                                                        <Trash2Icon aria-hidden="true" />
                                                        移除此包裹
                                                    </DropdownMenuItem>
                                                ) : null}
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    ) : null}
                                </div>
                            </div>

                            {/* 物流公司 + 单号（回车跳下一个空单号 + 跨地址连打 + 智能识别承运商） */}
                            <div className="flex flex-col gap-1.5 @[340px]/parcels:flex-row @[340px]/parcels:items-center">
                                <OptionCombobox
                                    id={`${fieldPrefix}-carrier`}
                                    size="sm"
                                    options={CARRIER_OPTIONS}
                                    value={parcel.carrier || null}
                                    disabled={disabled}
                                    placeholder="物流公司"
                                    aria-label={`包裹${parcelNo}物流公司`}
                                    inputClassName="border-input/85 bg-surface-control shadow-none"
                                    className="w-full @[340px]/parcels:w-32 @[340px]/parcels:shrink-0"
                                    onValueChange={(value) =>
                                        onPatchParcel(parcel.id, (row) => ({
                                            ...row,
                                            carrier: value ?? "",
                                        }))
                                    }
                                />
                                <Input
                                    id={`${fieldPrefix}-tracking`}
                                    size="sm"
                                    aria-label={`包裹${parcelNo}物流单号`}
                                    placeholder="输入或扫码单号（回车跳下一包）"
                                    disabled={disabled}
                                    value={parcel.tracking_no}
                                    className="num min-w-0 flex-1 border-input/85 bg-surface-control shadow-none"
                                    onChange={(event) => {
                                        const val = event.target.value
                                        onPatchParcel(parcel.id, (row) => {
                                            const guessed =
                                                !row.carrier.trim() &&
                                                val.trim()
                                                    ? guessCarrierFromTrackingNo(
                                                          val,
                                                      )
                                                    : null
                                            return {
                                                ...row,
                                                tracking_no: val,
                                                carrier: guessed ?? row.carrier,
                                            }
                                        })
                                    }}
                                    onBlur={(event) => {
                                        const trimmed =
                                            event.target.value.trim()
                                        if (trimmed !== parcel.tracking_no) {
                                            onPatchParcel(parcel.id, (row) => ({
                                                ...row,
                                                tracking_no: trimmed,
                                            }))
                                        }
                                    }}
                                    onKeyDown={(event) => {
                                        if (event.key !== "Enter") return
                                        event.preventDefault()
                                        const trimmed =
                                            parcel.tracking_no.trim()
                                        const guessed =
                                            !parcel.carrier.trim() && trimmed
                                                ? guessCarrierFromTrackingNo(
                                                      trimmed,
                                                  )
                                                : null
                                        if (
                                            trimmed !== parcel.tracking_no ||
                                            guessed
                                        ) {
                                            onPatchParcel(parcel.id, (row) => ({
                                                ...row,
                                                tracking_no: trimmed,
                                                carrier: guessed ?? row.carrier,
                                            }))
                                        }
                                        requestAnimationFrame(() => {
                                            const moved =
                                                focusNextEmptyTracking(
                                                    parcel.id,
                                                )
                                            if (!moved) {
                                                onAdvanceAfterLastTracking?.()
                                            }
                                        })
                                    }}
                                />
                            </div>

                            {sameDestPeer && !inspectorMode ? (
                                <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-destructive-soft/50 px-2.5 py-1.5 text-xs text-destructive-soft-foreground">
                                    <span>
                                        与{" "}
                                        <strong className="num">
                                            包裹 #{sameDestPeer.peerParcelNo}
                                        </strong>{" "}
                                        物流单号相同
                                    </span>
                                    <Button
                                        id={`${idPrefix}-parcel-merge-dup-${parcelSeg}`}
                                        type="button"
                                        size="xs"
                                        variant="outline"
                                        disabled={disabled}
                                        onClick={() =>
                                            onMergeParcels(
                                                [
                                                    sameDestPeer.peerParcelId,
                                                    parcel.id,
                                                ],
                                                sameDestPeer.peerParcelId,
                                            )
                                        }
                                    >
                                        <LayersIcon aria-hidden="true" />
                                        合并为同一包裹
                                    </Button>
                                </div>
                            ) : null}

                            {!inspectorMode && selectedLineIds.size > 0 ? (
                                <Button
                                    id={`${idPrefix}-parcel-add-selected-${parcelSeg}`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    className="w-full border-dashed"
                                    disabled={disabled}
                                    onClick={() =>
                                        onAddSelectedToParcel(parcel.id)
                                    }
                                >
                                    <PackagePlusIcon aria-hidden="true" />
                                    将左侧已选 {selectedLineIds.size}{" "}
                                    项剩余量装入此包裹
                                </Button>
                            ) : null}

                            {/* 箱内商品明细 */}
                            {expanded ? (
                                parcel.items.length === 0 ? (
                                    <p className="rounded bg-surface-sunken px-2.5 py-2 text-xs text-muted-foreground">
                                        空包裹：可在左侧勾选商品后点击上方「装入此包裹」，或移除此空包。
                                    </p>
                                ) : (
                                    <div className="space-y-1.5 border-t border-border/50 pt-2">
                                        {parcel.items.length > 8 ? (
                                            <div className="relative">
                                                <SearchIcon
                                                    aria-hidden="true"
                                                    className="pointer-events-none absolute top-1/2 left-2 size-3 -translate-y-1/2 text-muted-foreground"
                                                />
                                                <Input
                                                    id={`${idPrefix}-parcel-search-${parcelSeg}`}
                                                    size="sm"
                                                    type="search"
                                                    aria-label={`搜索包裹 ${parcelNo} 内商品`}
                                                    placeholder="搜箱内商品"
                                                    value={
                                                        parcelSearchMap[
                                                            parcel.id
                                                        ] ?? ""
                                                    }
                                                    onChange={(event) =>
                                                        setParcelSearchMap(
                                                            (current) => ({
                                                                ...current,
                                                                [parcel.id]:
                                                                    event.target
                                                                        .value,
                                                            }),
                                                        )
                                                    }
                                                    className="pl-7"
                                                />
                                            </div>
                                        ) : null}
                                        <div className="max-h-60 divide-y divide-border/40 overflow-y-auto overscroll-contain">
                                            {displayedItems.map((entry) => {
                                                const lineSeg =
                                                    toAutomationIdSegment(
                                                        entry.delivery_line_id,
                                                    )
                                                const lineFocus =
                                                    isHighlighted &&
                                                    highlightedItemLineId ===
                                                        entry.delivery_line_id
                                                return (
                                                    <div
                                                        key={
                                                            entry.delivery_line_id
                                                        }
                                                        className={cn(
                                                            "flex flex-wrap items-center justify-between gap-2 py-1.5 text-xs",
                                                            lineFocus &&
                                                                "rounded bg-info-soft/50 px-1.5",
                                                        )}
                                                    >
                                                        <span className="min-w-28 flex-1 truncate text-foreground">
                                                            {itemName(
                                                                entry.delivery_line_id,
                                                            )}
                                                        </span>
                                                        <div className="flex items-center gap-1">
                                                            <Input
                                                                id={`${fieldPrefix}-item-${lineSeg}-quantity`}
                                                                size="sm"
                                                                aria-label={`包裹${parcelNo}中${itemName(entry.delivery_line_id)}数量`}
                                                                inputMode="decimal"
                                                                disabled={
                                                                    disabled ||
                                                                    inspectorMode
                                                                }
                                                                value={
                                                                    entry.quantity
                                                                }
                                                                className="num w-16 border-input/85 bg-surface-control px-1.5 text-right shadow-none"
                                                                onFocus={(
                                                                    event,
                                                                ) =>
                                                                    event.currentTarget.select()
                                                                }
                                                                onChange={(
                                                                    event,
                                                                ) =>
                                                                    onChangeParcelItemQty(
                                                                        parcel.id,
                                                                        entry.delivery_line_id,
                                                                        event
                                                                            .target
                                                                            .value,
                                                                    )
                                                                }
                                                                onBlur={() =>
                                                                    onChangeParcelItemQty(
                                                                        parcel.id,
                                                                        entry.delivery_line_id,
                                                                        normalizePackingQuantity(
                                                                            entry.quantity,
                                                                        ),
                                                                    )
                                                                }
                                                            />
                                                            <span className="num text-tiny text-muted-foreground">
                                                                {itemUnit(
                                                                    entry.delivery_line_id,
                                                                )}
                                                            </span>
                                                            {!inspectorMode &&
                                                            peerOptions.length >
                                                                0 ? (
                                                                <DropdownMenu>
                                                                    <DropdownMenuTrigger
                                                                        id={`${idPrefix}-parcel-${parcelSeg}-move-${lineSeg}`}
                                                                        render={
                                                                            <Button
                                                                                type="button"
                                                                                size="xs"
                                                                                variant="ghost"
                                                                                className="h-6 px-1 text-tiny"
                                                                                disabled={
                                                                                    disabled
                                                                                }
                                                                            />
                                                                        }
                                                                    >
                                                                        移至
                                                                    </DropdownMenuTrigger>
                                                                    <DropdownMenuContent align="end">
                                                                        {peerOptions.map(
                                                                            (
                                                                                peer,
                                                                            ) => (
                                                                                <DropdownMenuItem
                                                                                    key={
                                                                                        peer.id
                                                                                    }
                                                                                    id={`${idPrefix}-parcel-${parcelSeg}-move-${lineSeg}-to-${toAutomationIdSegment(peer.id)}`}
                                                                                    onClick={() =>
                                                                                        onMoveParcelItem(
                                                                                            parcel.id,
                                                                                            peer.id,
                                                                                            entry.delivery_line_id,
                                                                                        )
                                                                                    }
                                                                                >
                                                                                    {
                                                                                        peer.label
                                                                                    }
                                                                                </DropdownMenuItem>
                                                                            ),
                                                                        )}
                                                                    </DropdownMenuContent>
                                                                </DropdownMenu>
                                                            ) : null}
                                                            {!inspectorMode ? (
                                                                <Button
                                                                    id={`${idPrefix}-parcel-${parcelSeg}-remove-${lineSeg}`}
                                                                    type="button"
                                                                    size="icon-xs"
                                                                    variant="ghost"
                                                                    aria-label={`从包裹 ${parcelNo} 移出 ${itemName(entry.delivery_line_id)}`}
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        onRemoveParcelItem(
                                                                            parcel.id,
                                                                            entry.delivery_line_id,
                                                                        )
                                                                    }
                                                                >
                                                                    <XIcon aria-hidden="true" />
                                                                </Button>
                                                            ) : null}
                                                        </div>
                                                    </div>
                                                )
                                            })}
                                        </div>
                                    </div>
                                )
                            ) : (
                                <p className="num truncate text-tiny text-muted-foreground">
                                    摘要：
                                    {parcel.items
                                        .map(
                                            (entry) =>
                                                `${itemName(entry.delivery_line_id)} ×${packingQuantity(entry.quantity)}`,
                                        )
                                        .join(" · ") || "空包裹"}
                                </p>
                            )}
                        </section>
                    )
                })}

                {!visibleParcels.length ? (
                    <div className="rounded-md border border-dashed border-border/70 bg-surface-sunken/30 px-4 py-8 text-center text-xs text-muted-foreground">
                        {parcels.length === 0
                            ? "尚未建立包裹：可在左侧勾选部分商品「打成 1 个新包」，或使用下方一键收尾。"
                            : "当前筛选下没有包裹。"}
                    </div>
                ) : null}
            </div>

            {/* 未装箱快速收尾条 */}
            {(summary?.unpackedItems ?? 0) > 0 && !inspectorMode ? (
                <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-border/60 bg-surface-sunken/40 px-3 py-2 text-xs">
                    <span className="num text-muted-foreground">
                        尚有{" "}
                        <strong className="font-medium text-foreground">
                            {summary?.unpackedItems}
                        </strong>{" "}
                        种商品未装箱
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5">
                        <Button
                            id={`${idPrefix}-pack-remaining-merged`}
                            type="button"
                            size="xs"
                            variant="outline"
                            disabled={disabled}
                            onClick={onPackRemainingMerged}
                        >
                            <LayersIcon aria-hidden="true" />
                            剩余合并为 1 包
                        </Button>
                        <Button
                            id={`${idPrefix}-pack-remaining-individual`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            disabled={disabled}
                            onClick={onPackRemainingIndividually}
                        >
                            <ScissorsIcon aria-hidden="true" />
                            剩余各自成包
                        </Button>
                    </div>
                </div>
            ) : null}
        </div>
    )
}

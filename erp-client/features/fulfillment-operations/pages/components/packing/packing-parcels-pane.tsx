"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import {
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
import { NativeCheckbox } from "@/components/ui/checkbox"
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
import type { PackingIndex } from "../../../lib/packing-index"

/** 右箱栏：独立包裹列表、扫码回车跳格、箱并箱、同单号合并引导与未装箱收尾。 */
export function PackingParcelsPane({
    idPrefix,
    destination,
    index,
    parcels,
    selectedLineIds,
    filterByParcelId,
    highlightedParcelId,
    highlightedItemLineId,
    lastCarrierUsed,
    disabled,
    inspectorMode,
    itemName,
    itemUnit,
    onPatchParcel,
    onChangeParcelItemQty,
    onRemoveParcelItem,
    onMoveParcelItem,
    onRemoveParcel,
    onRemoveParcels,
    onMergeParcels,
    onAddEmptyParcel,
    onAddSelectedToParcel,
    onPackRemainingMerged,
    onPackRemainingIndividually,
    onBatchSetCarrier,
    onOpenPasteTracking,
    onOpenSplitParcel,
    onToggleFilterByParcel,
}: {
    idPrefix: string
    destination: DeliveryDestination
    index: PackingIndex
    parcels: readonly DeliveryPackage[]
    selectedLineIds: ReadonlySet<string>
    filterByParcelId: string | null
    highlightedParcelId: string | null
    highlightedItemLineId: string | null
    lastCarrierUsed: string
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
    onRemoveParcels: (parcelIds: readonly string[]) => void
    onMergeParcels: (
        parcelIds: readonly string[],
        preferredPrimaryId?: string,
    ) => void
    onAddEmptyParcel: () => void
    onAddSelectedToParcel: (parcelId: string) => void
    onPackRemainingMerged: () => void
    onPackRemainingIndividually: () => void
    onBatchSetCarrier: (parcelIds: readonly string[], carrier: string) => void
    onOpenPasteTracking: () => void
    onOpenSplitParcel: (parcelId: string) => void
    onToggleFilterByParcel: (parcelId: string) => void
}) {
    const [tab, setTab] = useState<"all" | "missing">("all")
    const [selectedParcelIds, setSelectedParcelIds] = useState<Set<string>>(
        () => new Set(),
    )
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

    const validSelectedParcelIds = useMemo(() => {
        const parcelSet = new Set(parcels.map((p) => p.id))
        return [...selectedParcelIds].filter((id) => parcelSet.has(id))
    }, [parcels, selectedParcelIds])

    const emptyCarrierCount = useMemo(
        () => parcels.filter((parcel) => !parcel.carrier.trim()).length,
        [parcels],
    )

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

    const isExpanded = (parcel: DeliveryPackage) => {
        if (Object.hasOwn(expandedMap, parcel.id)) {
            return Boolean(expandedMap[parcel.id])
        }
        return !(parcels.length > 3 && parcel.items.length > 3)
    }

    const focusNextEmptyTracking = (currentParcelId: string) => {
        const currentIdx = parcels.findIndex((p) => p.id === currentParcelId)
        const ordered = [
            ...parcels.slice(currentIdx + 1),
            ...parcels.slice(0, Math.max(0, currentIdx)),
        ]
        const nextEmpty = ordered.find((p) => !p.tracking_no.trim())
        if (!nextEmpty) return
        const nextSeg = toAutomationIdSegment(nextEmpty.id)
        const target = document.getElementById(
            `fulfillment-packing-package-${nextSeg}-tracking`,
        ) as HTMLInputElement | null
        target?.focus()
        target?.select()
    }

    const allCollapsed =
        visibleParcels.length > 0 &&
        visibleParcels.every((parcel) => !isExpanded(parcel))

    return (
        <div
            aria-label="包裹与物流单号"
            className="@container/parcels flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-border/60 bg-card"
        >
            {/* 单行原地变形工具栏 */}
            <div
                className={cn(
                    "flex min-h-10 shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 transition-colors",
                    validSelectedParcelIds.length > 0
                        ? "border-info-border/70 bg-info-soft/50"
                        : "border-border/60 bg-surface-sunken/40",
                )}
            >
                {validSelectedParcelIds.length > 0 ? (
                    <>
                        <div className="flex flex-wrap items-center gap-1.5">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已选 {validSelectedParcelIds.length} 个包裹
                            </span>
                            <Button
                                id={`${idPrefix}-parcels-clear-selection`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                onClick={() => setSelectedParcelIds(new Set())}
                            >
                                取消
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                            {validSelectedParcelIds.length >= 2 &&
                            !inspectorMode ? (
                                <Button
                                    id={`${idPrefix}-parcels-merge-selected`}
                                    type="button"
                                    size="xs"
                                    variant="secondary"
                                    disabled={disabled}
                                    onClick={() => {
                                        onMergeParcels(validSelectedParcelIds)
                                        setSelectedParcelIds(new Set())
                                    }}
                                >
                                    <LayersIcon aria-hidden="true" />
                                    合并为一个包裹
                                </Button>
                            ) : null}
                            <OptionCombobox
                                id={`${idPrefix}-parcels-batch-carrier`}
                                size="sm"
                                options={CARRIER_OPTIONS}
                                value={null}
                                allowClear={false}
                                disabled={disabled}
                                placeholder="批量设物流"
                                aria-label="为所选包裹设置物流公司"
                                className="w-32"
                                onValueChange={(value) => {
                                    if (value) {
                                        onBatchSetCarrier(
                                            validSelectedParcelIds,
                                            value,
                                        )
                                    }
                                }}
                            />
                            {!inspectorMode ? (
                                <Button
                                    id={`${idPrefix}-parcels-remove-selected`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    disabled={disabled}
                                    onClick={() => {
                                        onRemoveParcels(validSelectedParcelIds)
                                        setSelectedParcelIds(new Set())
                                    }}
                                >
                                    <Trash2Icon aria-hidden="true" />
                                    移除
                                </Button>
                            ) : null}
                        </div>
                    </>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center gap-1">
                            <Button
                                id={`${idPrefix}-parcels-tab-all`}
                                type="button"
                                size="xs"
                                variant={tab === "all" ? "secondary" : "ghost"}
                                onClick={() => setTab("all")}
                            >
                                包裹{" "}
                                <span className="num">{parcels.length}</span>
                            </Button>
                            {missingCount > 0 || tab === "missing" ? (
                                <Button
                                    id={`${idPrefix}-parcels-tab-missing`}
                                    type="button"
                                    size="xs"
                                    variant={
                                        tab === "missing"
                                            ? "secondary"
                                            : "ghost"
                                    }
                                    onClick={() =>
                                        setTab(
                                            tab === "missing"
                                                ? "all"
                                                : "missing",
                                        )
                                    }
                                >
                                    缺单号{" "}
                                    <span className="num">{missingCount}</span>
                                </Button>
                            ) : null}
                            {lastCarrierUsed && emptyCarrierCount > 0 ? (
                                <Button
                                    id={`${idPrefix}-parcels-sync-carrier`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className="text-primary hover:text-primary"
                                    disabled={disabled}
                                    onClick={() =>
                                        onBatchSetCarrier(
                                            parcels
                                                .filter(
                                                    (p) => !p.carrier.trim(),
                                                )
                                                .map((p) => p.id),
                                            lastCarrierUsed,
                                        )
                                    }
                                >
                                    余 {emptyCarrierCount} 包用「
                                    {lastCarrierUsed}」
                                </Button>
                            ) : null}
                        </div>

                        <div className="flex flex-wrap items-center gap-1">
                            {parcels.length > 0 ? (
                                <Button
                                    id={`${idPrefix}-parcels-paste-tracking`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    disabled={disabled}
                                    onClick={onOpenPasteTracking}
                                >
                                    <ClipboardPasteIcon aria-hidden="true" />
                                    粘贴单号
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
                                    空包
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
                                        const nextMap: Record<string, boolean> =
                                            {}
                                        for (const parcel of parcels) {
                                            nextMap[parcel.id] = nextValue
                                        }
                                        setExpandedMap(nextMap)
                                    }}
                                >
                                    {allCollapsed ? "全展" : "全折"}
                                </Button>
                            ) : null}
                        </div>
                    </>
                )}
            </div>

            <div
                ref={listRef}
                className="min-h-0 flex-1 space-y-2.5 overflow-y-auto overscroll-contain p-3"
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
                    const cardChecked = selectedParcelIds.has(parcel.id)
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
                                "space-y-2 rounded-lg border border-border/70 border-l-2 bg-card p-2.5 transition-colors",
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
                                    <NativeCheckbox
                                        id={`${idPrefix}-parcel-check-${parcelSeg}`}
                                        aria-label={`选择包裹 ${parcelNo}`}
                                        checked={cardChecked}
                                        disabled={disabled}
                                        onCheckedChange={(checked) => {
                                            setSelectedParcelIds((current) => {
                                                const next = new Set(current)
                                                if (checked) next.add(parcel.id)
                                                else next.delete(parcel.id)
                                                return next
                                            })
                                        }}
                                    />
                                    <button
                                        id={`${idPrefix}-parcel-toggle-${parcelSeg}`}
                                        type="button"
                                        onClick={() =>
                                            setExpandedMap((current) => ({
                                                ...current,
                                                [parcel.id]: !expanded,
                                            }))
                                        }
                                        className="inline-flex shrink-0 items-center gap-1 text-xs font-medium text-foreground"
                                    >
                                        {expanded ? (
                                            <ChevronDownIcon
                                                aria-hidden="true"
                                                className="size-3.5 text-muted-foreground"
                                            />
                                        ) : (
                                            <ChevronRightIcon
                                                aria-hidden="true"
                                                className="size-3.5 text-muted-foreground"
                                            />
                                        )}
                                        <span
                                            className={cn(
                                                "num rounded border px-1.5 py-0.5 text-tiny whitespace-nowrap",
                                                accent.chipClass,
                                            )}
                                        >
                                            包裹 #{parcelNo}
                                        </span>
                                    </button>
                                    <span className="num truncate text-tiny text-muted-foreground">
                                        {parcel.items.length} 种 · 共 {totalQty}
                                    </span>
                                    {isDup ? (
                                        <BusinessStatusBadge
                                            tone="destructive"
                                            label="单号重复"
                                        />
                                    ) : null}
                                </div>

                                <div className="flex shrink-0 items-center gap-0.5">
                                    {parcel.items.length > 0 ? (
                                        <Button
                                            id={`${idPrefix}-parcel-filter-${parcelSeg}`}
                                            type="button"
                                            size="xs"
                                            variant={
                                                isFiltering
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            title="在左侧只看此包裹内商品"
                                            onClick={() =>
                                                onToggleFilterByParcel(
                                                    parcel.id,
                                                )
                                            }
                                        >
                                            <FilterIcon aria-hidden="true" />
                                            筛商品
                                        </Button>
                                    ) : null}
                                    {!inspectorMode &&
                                    parcel.items.length > 0 ? (
                                        <Button
                                            id={`${fieldPrefix}-split`}
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                            disabled={disabled}
                                            onClick={() =>
                                                onOpenSplitParcel(parcel.id)
                                            }
                                        >
                                            <ScissorsIcon aria-hidden="true" />
                                            拆出
                                        </Button>
                                    ) : null}
                                    {!inspectorMode ? (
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
                                                {peerOptions.map((peer) => (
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
                                                        合并到 {peer.label}
                                                    </DropdownMenuItem>
                                                ))}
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
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    ) : null}
                                </div>
                            </div>

                            {/* 物流公司 + 单号（回车跳下一个空单号 + 智能识别承运商） */}
                            <div className="flex flex-col gap-1.5 @[420px]/parcels:flex-row @[420px]/parcels:items-center">
                                <OptionCombobox
                                    id={`${fieldPrefix}-carrier`}
                                    size="sm"
                                    options={CARRIER_OPTIONS}
                                    value={parcel.carrier || null}
                                    disabled={disabled}
                                    placeholder="物流公司"
                                    aria-label={`包裹${parcelNo}物流公司`}
                                    inputClassName="border-input/85 bg-surface-control shadow-none"
                                    className="w-full @[420px]/parcels:w-36 @[420px]/parcels:shrink-0"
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
                                    placeholder="输入或扫码物流单号（回车跳下一包）"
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
                                        requestAnimationFrame(() =>
                                            focusNextEmptyTracking(parcel.id),
                                        )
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

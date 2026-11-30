"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import {
    CheckIcon,
    ChevronRightIcon,
    CircleAlertIcon,
    CircleIcon,
    LayersIcon,
    MapPinIcon,
    MinusIcon,
    PlusIcon,
    ScissorsIcon,
    SearchIcon,
    Trash2Icon,
} from "lucide-react"
import { BusinessStatusBadge } from "@/components/business"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import type {
    DeliveryAddressSnapshot,
    DeliveryDestination,
    DeliveryPackage,
    DeliveryPacking,
} from "../../../lib/delivery-packing"
import {
    addItemsToExistingPackage,
    changeDispatch,
    changePackageItem,
    mergeDestinationPackages,
    mergeSelectedPackages,
    movePackageItem,
    packItemsIndividually,
    packItemsIntoNewPackage,
    rebalanceOverpackedLine,
    removeItemFromPackage,
    splitDestinationByItems,
} from "../../../lib/packing-allocation"
import type { PackingIndex } from "../../../lib/packing-index"
import { PackingItemsPane } from "./packing-items-pane"
import { PackingParcelsPane } from "./packing-parcels-pane"

/** 左货右箱双栏装箱工作台；多地址时带左侧地址导航。 */
export function PackingWorkbench({
    idPrefix,
    source,
    packing,
    effectivePacking,
    index,
    activeAddressKey,
    lastCarrierUsed,
    disabled,
    inspectorMode,
    singleAddressMode = false,
    compatibleTemplateCount,
    itemName,
    itemSku,
    itemUnit,
    onSelectAddress,
    onCommitPacking,
    onSetLastCarrierUsed,
    onOpenAddressAction,
    onOpenSplitLine,
    onOpenSplitParcel,
    onOpenPasteTracking,
    onOpenApplyTemplate,
}: {
    idPrefix: string
    source: DeliveryAddressSnapshot
    packing: DeliveryPacking
    effectivePacking: DeliveryPacking
    index: PackingIndex
    activeAddressKey: string | null
    lastCarrierUsed: string
    disabled: boolean
    inspectorMode: boolean
    singleAddressMode?: boolean
    compatibleTemplateCount?: number
    itemName: (lineId: string, idx?: number) => string
    itemSku: (lineId: string) => string
    itemUnit: (lineId: string) => string
    onSelectAddress: (key: string) => void
    onCommitPacking: (next: DeliveryPacking) => void
    onSetLastCarrierUsed: (carrier: string) => void
    onOpenAddressAction: (
        action:
            | { mode: "add" }
            | { mode: "edit"; destination: DeliveryDestination }
            | { mode: "delete"; destination: DeliveryDestination },
    ) => void
    onOpenSplitLine: (
        destKey: string,
        lineId: string,
        totalQty: string,
        sourceParcelId?: string,
    ) => void
    onOpenSplitParcel: (parcelId: string) => void
    onOpenPasteTracking: (destKey: string) => void
    onOpenApplyTemplate?: (destKey: string) => void
}) {
    const [addressSearch, setAddressSearch] = useState("")
    const [onlyMissingAddr, setOnlyMissingAddr] = useState(false)
    const [selectedLineIds, setSelectedLineIds] = useState<Set<string>>(
        () => new Set(),
    )
    const [filterByParcelId, setFilterByParcelId] = useState<string | null>(
        null,
    )
    const [highlightedParcelId, setHighlightedParcelId] = useState<
        string | null
    >(null)
    const [highlightedLineId, setHighlightedLineId] = useState<string | null>(
        null,
    )
    const highlightTimer = useRef<number | null>(null)

    useEffect(
        () => () => {
            if (highlightTimer.current != null) {
                window.clearTimeout(highlightTimer.current)
            }
        },
        [],
    )

    const multiAddress = source.destinations.length > 1
    const showMultiAddressRail = multiAddress && !singleAddressMode
    const visibleDestinations = useMemo(() => {
        const q = addressSearch.trim().toLocaleLowerCase()
        return source.destinations.filter((dest) => {
            const summary = index.destSummary.get(dest.key)
            if (
                onlyMissingAddr &&
                !dest.pending_address &&
                (summary?.ready || summary?.skipped)
            ) {
                return false
            }
            if (!q) return true
            const hay =
                `${dest.recipient} ${dest.phone} ${dest.address}`.toLocaleLowerCase()
            return hay.includes(q)
        })
    }, [addressSearch, index.destSummary, onlyMissingAddr, source.destinations])

    const selectedDestination =
        source.destinations.find((dest) => dest.key === activeAddressKey) ??
        visibleDestinations[0] ??
        source.destinations[0]

    const currentDestKey = selectedDestination?.key ?? ""
    const destSeg = toAutomationIdSegment(currentDestKey)
    const destParcels = useMemo(
        () => index.parcelsByDest.get(currentDestKey) ?? [],
        [currentDestKey, index.parcelsByDest],
    )
    const destSummary = index.destSummary.get(currentDestKey)

    const currentOrder = source.destinations.findIndex(
        (dest) => dest.key === currentDestKey,
    )
    const nextIncompleteAddress = useMemo(() => {
        if (currentOrder < 0) return undefined
        const ordered = [
            ...source.destinations.slice(currentOrder + 1),
            ...source.destinations.slice(0, currentOrder),
        ]
        return ordered.find((dest) => {
            const summary = index.destSummary.get(dest.key)
            return summary && !summary.ready && !summary.skipped
        })
    }, [currentOrder, index.destSummary, source.destinations])

    useEffect(() => {
        setSelectedLineIds(new Set())
        setFilterByParcelId(null)
        setHighlightedParcelId(null)
        setHighlightedLineId(null)
    }, [currentDestKey])

    const materializeDest = (destKey: string): DeliveryPacking => {
        const hasSaved = packing.packages.some(
            (row) => row.destination_key === destKey,
        )
        if (hasSaved) return packing
        const virtuals = effectivePacking.packages.filter(
            (row) => row.destination_key === destKey,
        )
        if (!virtuals.length) return packing
        return {
            ...packing,
            packages: [...packing.packages, ...virtuals],
        }
    }

    const triggerParcelHighlight = (parcelId: string, lineId: string) => {
        if (highlightTimer.current != null) {
            window.clearTimeout(highlightTimer.current)
        }
        setHighlightedParcelId(parcelId)
        setHighlightedLineId(lineId)
        highlightTimer.current = window.setTimeout(() => {
            setHighlightedParcelId(null)
            setHighlightedLineId(null)
            highlightTimer.current = null
        }, 2200)
    }

    const completedAddressCount = useMemo(
        () =>
            source.destinations.filter(
                (dest) => index.destSummary.get(dest.key)?.ready,
            ).length,
        [index.destSummary, source.destinations],
    )

    if (!selectedDestination) {
        return (
            <p className="py-10 text-center text-xs text-muted-foreground">
                没有可展示的收货地址
            </p>
        )
    }

    const isMergedDest =
        selectedDestination.items.length > 1 &&
        destParcels.length === 1 &&
        destParcels[0]!.items.length > 1
    const isPerItemDest =
        selectedDestination.items.length > 1 &&
        destParcels.length > 0 &&
        destParcels.every((p) => p.items.length === 1)

    return (
        <div
            className={cn(
                "@container/packing-workbench grid min-h-0 min-w-0 flex-1 gap-3",
                showMultiAddressRail
                    ? "@[960px]/packing-workbench:grid-cols-[15rem_minmax(0,1fr)]"
                    : "grid-cols-1",
            )}
        >
            {/* 多地址左侧导航 */}
            {showMultiAddressRail ? (
                <aside
                    aria-label="收货地址导航"
                    className="flex min-h-0 flex-col rounded-lg border border-border/60 bg-card p-2.5 @[960px]/packing-workbench:max-h-[42rem]"
                >
                    <div className="shrink-0 space-y-2 pb-2.5">
                        <div className="flex items-center justify-between gap-2 text-xs">
                            <span className="font-medium">
                                收货地址 ·{" "}
                                <span className="num text-muted-foreground">
                                    {source.destinations.length}
                                </span>
                            </span>
                            <span className="num text-muted-foreground">
                                就绪 {completedAddressCount}/
                                {source.destinations.length}
                            </span>
                        </div>
                        <div className="relative">
                            <SearchIcon
                                aria-hidden="true"
                                className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                id={`${idPrefix}-wb-addr-search`}
                                size="sm"
                                aria-label="搜索收货地址"
                                placeholder="搜索收货人 / 地址"
                                value={addressSearch}
                                onChange={(event) =>
                                    setAddressSearch(event.target.value)
                                }
                                className="pl-7"
                            />
                        </div>
                        <div className="flex items-center justify-between gap-2">
                            <Label
                                htmlFor={`${idPrefix}-wb-addr-only-missing`}
                                className="text-xs font-normal"
                            >
                                <Checkbox
                                    id={`${idPrefix}-wb-addr-only-missing`}
                                    checked={onlyMissingAddr}
                                    onCheckedChange={setOnlyMissingAddr}
                                />
                                仅未完成
                            </Label>
                            {!inspectorMode ? (
                                <div className="flex items-center gap-0.5">
                                    <Button
                                        id={`${idPrefix}-wb-addr-add`}
                                        type="button"
                                        size="icon-xs"
                                        variant="ghost"
                                        title="新增地址"
                                        aria-label="新增收货地址"
                                        disabled={disabled}
                                        onClick={() =>
                                            onOpenAddressAction({ mode: "add" })
                                        }
                                    >
                                        <PlusIcon aria-hidden="true" />
                                    </Button>
                                    <Button
                                        id={`${idPrefix}-wb-addr-delete`}
                                        type="button"
                                        size="icon-xs"
                                        variant="ghost"
                                        title="删除选中地址"
                                        aria-label="删除选中收货地址"
                                        disabled={
                                            disabled ||
                                            selectedDestination.pending_address
                                        }
                                        onClick={() =>
                                            onOpenAddressAction({
                                                mode: "delete",
                                                destination:
                                                    selectedDestination,
                                            })
                                        }
                                    >
                                        <Trash2Icon aria-hidden="true" />
                                    </Button>
                                </div>
                            ) : null}
                        </div>
                    </div>
                    <div className="max-h-52 min-h-0 flex-1 space-y-0.5 overflow-y-auto overscroll-contain @[960px]/packing-workbench:max-h-none">
                        {visibleDestinations.map((dest) => {
                            const summary = index.destSummary.get(dest.key)
                            const selected = dest.key === currentDestKey
                            return (
                                <button
                                    key={dest.key}
                                    id={`${idPrefix}-wb-addr-${toAutomationIdSegment(dest.key)}`}
                                    type="button"
                                    aria-current={selected ? "true" : undefined}
                                    onClick={() => onSelectAddress(dest.key)}
                                    className={cn(
                                        "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors hover:bg-muted/60",
                                        selected &&
                                            "bg-muted font-medium hover:bg-muted",
                                    )}
                                >
                                    <span className="min-w-0 flex-1">
                                        <span className="block truncate">
                                            {dest.recipient || "待补收货地址"}
                                        </span>
                                        <span className="num block truncate text-tiny font-normal text-muted-foreground">
                                            {dest.pending_address
                                                ? `${dest.items.length} 种待补地址`
                                                : `配平 ${summary?.balancedItems ?? 0}/${summary?.activeItems ?? 0} · ${summary?.parcelCount ?? 0} 包`}
                                        </span>
                                    </span>
                                    <span
                                        className="shrink-0"
                                        aria-hidden="true"
                                    >
                                        {summary?.ready ? (
                                            <CheckIcon className="size-3.5 text-success" />
                                        ) : dest.pending_address ? (
                                            <CircleAlertIcon className="size-3.5 text-warning-soft-foreground" />
                                        ) : summary?.skipped ? (
                                            <MinusIcon className="size-3.5 text-muted-foreground" />
                                        ) : (
                                            <CircleIcon className="size-3 text-muted-foreground" />
                                        )}
                                    </span>
                                </button>
                            )
                        })}
                    </div>
                </aside>
            ) : null}

            {/* 主装箱工作区 */}
            <div className="flex min-h-0 min-w-0 flex-col gap-3">
                {/* 地址信息与整地址快捷操作栏 */}
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border/60 bg-surface-sunken/35 px-3 py-2 text-xs">
                    <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1">
                        <MapPinIcon
                            aria-hidden="true"
                            className="size-3.5 shrink-0 text-muted-foreground"
                        />
                        {selectedDestination.pending_address ? (
                            <BusinessStatusBadge
                                tone="warning"
                                label="待补收货地址"
                            />
                        ) : (
                            <>
                                <span className="font-semibold text-foreground">
                                    {selectedDestination.recipient}
                                </span>
                                <span className="num text-muted-foreground select-all">
                                    {selectedDestination.phone}
                                </span>
                                <span className="wrap-anywhere text-muted-foreground">
                                    {selectedDestination.address}
                                </span>
                            </>
                        )}
                        <span className="num text-tiny text-muted-foreground">
                            · {selectedDestination.items.length} 种商品
                        </span>
                    </div>

                    <div className="flex flex-wrap items-center gap-1">
                        {!inspectorMode &&
                        !selectedDestination.pending_address &&
                        (destSummary?.activeItems ?? 0) > 1 ? (
                            <>
                                {!isMergedDest ? (
                                    <Button
                                        id={`fulfillment-packing-address-${destSeg}-merge`}
                                        type="button"
                                        size="xs"
                                        variant="ghost"
                                        disabled={disabled}
                                        onClick={() =>
                                            onCommitPacking(
                                                mergeDestinationPackages(
                                                    materializeDest(
                                                        currentDestKey,
                                                    ),
                                                    currentDestKey,
                                                ),
                                            )
                                        }
                                    >
                                        <LayersIcon aria-hidden="true" />
                                        合并为一个包裹
                                    </Button>
                                ) : null}
                                {!isPerItemDest ? (
                                    <Button
                                        id={`fulfillment-packing-address-${destSeg}-split-by-item`}
                                        type="button"
                                        size="xs"
                                        variant="ghost"
                                        disabled={disabled}
                                        onClick={() =>
                                            onCommitPacking(
                                                splitDestinationByItems(
                                                    materializeDest(
                                                        currentDestKey,
                                                    ),
                                                    currentDestKey,
                                                ),
                                            )
                                        }
                                    >
                                        <ScissorsIcon aria-hidden="true" />
                                        按商品分开发
                                    </Button>
                                ) : null}
                            </>
                        ) : null}
                        {!inspectorMode &&
                        !selectedDestination.pending_address &&
                        (compatibleTemplateCount ?? 0) > 0 &&
                        onOpenApplyTemplate ? (
                            <Button
                                id={`${idPrefix}-wb-apply-template-${destSeg}`}
                                type="button"
                                size="xs"
                                variant="outline"
                                disabled={disabled}
                                onClick={() =>
                                    onOpenApplyTemplate(currentDestKey)
                                }
                            >
                                套用到其余{" "}
                                <span className="num">
                                    {compatibleTemplateCount}
                                </span>{" "}
                                个同品地址
                            </Button>
                        ) : null}
                        {!inspectorMode ? (
                            <Button
                                id={
                                    !multiAddress
                                        ? "fulfillment-packing-edit-address"
                                        : `fulfillment-packing-edit-address-${destSeg}`
                                }
                                type="button"
                                size="xs"
                                variant="ghost"
                                disabled={disabled}
                                onClick={() =>
                                    onOpenAddressAction(
                                        selectedDestination.pending_address
                                            ? { mode: "add" }
                                            : {
                                                  mode: "edit",
                                                  destination:
                                                      selectedDestination,
                                              },
                                    )
                                }
                            >
                                {selectedDestination.pending_address
                                    ? "补充地址"
                                    : "调整地址"}
                            </Button>
                        ) : null}
                        {showMultiAddressRail && nextIncompleteAddress ? (
                            <Button
                                id={`${idPrefix}-wb-next-address`}
                                type="button"
                                size="xs"
                                variant="outline"
                                onClick={() =>
                                    onSelectAddress(nextIncompleteAddress.key)
                                }
                            >
                                下一未完成
                                <ChevronRightIcon aria-hidden="true" />
                            </Button>
                        ) : null}
                    </div>
                </div>

                {selectedDestination.pending_address ? (
                    <div className="rounded-lg border border-dashed bg-surface-sunken/40 p-4 text-xs text-muted-foreground">
                        该分组商品暂无收货地址，本次发货数量固定为
                        0。点击右上角「补充地址」补齐后即可进行分箱和登记物流，其他地址的商品可先发。
                    </div>
                ) : (
                    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 @[720px]/packing-workbench:h-[38rem] @[720px]/packing-workbench:grid-cols-[minmax(0,1.18fr)_minmax(0,1fr)]">
                        <PackingItemsPane
                            idPrefix={`${idPrefix}-wb`}
                            destination={selectedDestination}
                            index={index}
                            parcels={destParcels}
                            selectedLineIds={selectedLineIds}
                            filterByParcelId={filterByParcelId}
                            highlightedLineId={highlightedLineId}
                            disabled={disabled}
                            inspectorMode={inspectorMode}
                            itemName={itemName}
                            itemSku={itemSku}
                            itemUnit={itemUnit}
                            onSelectLineIds={setSelectedLineIds}
                            onClearParcelFilter={() =>
                                setFilterByParcelId(null)
                            }
                            onChangeDispatch={(lineId, quantity) =>
                                onCommitPacking(
                                    changeDispatch(
                                        materializeDest(currentDestKey),
                                        currentDestKey,
                                        lineId,
                                        quantity,
                                    ),
                                )
                            }
                            onFillSelected={(lineIds) => {
                                let next = materializeDest(currentDestKey)
                                for (const lineId of lineIds) {
                                    const limit =
                                        selectedDestination.items.find(
                                            (entry) =>
                                                entry.delivery_line_id ===
                                                lineId,
                                        )?.quantity
                                    if (limit) {
                                        next = changeDispatch(
                                            next,
                                            currentDestKey,
                                            lineId,
                                            limit,
                                        )
                                    }
                                }
                                onCommitPacking(next)
                            }}
                            onZeroSelected={(lineIds) => {
                                let next = materializeDest(currentDestKey)
                                for (const lineId of lineIds) {
                                    next = changeDispatch(
                                        next,
                                        currentDestKey,
                                        lineId,
                                        "0",
                                    )
                                }
                                onCommitPacking(next)
                                setSelectedLineIds(new Set())
                            }}
                            onPackSelectedNew={(lineIds) => {
                                const base = materializeDest(currentDestKey)
                                const next = packItemsIntoNewPackage(
                                    base,
                                    currentDestKey,
                                    lineIds,
                                    { carrier: lastCarrierUsed },
                                )
                                if (next !== base) {
                                    onCommitPacking(next)
                                    setSelectedLineIds(new Set())
                                }
                            }}
                            onPackSelectedToExisting={(parcelId, lineIds) => {
                                const base = materializeDest(currentDestKey)
                                const next = addItemsToExistingPackage(
                                    base,
                                    currentDestKey,
                                    parcelId,
                                    lineIds,
                                )
                                if (next !== base) {
                                    onCommitPacking(next)
                                    setSelectedLineIds(new Set())
                                }
                            }}
                            onPackSelectedIndividually={(lineIds) => {
                                const base = materializeDest(currentDestKey)
                                const next = packItemsIndividually(
                                    base,
                                    currentDestKey,
                                    lineIds,
                                    { carrier: lastCarrierUsed },
                                )
                                if (next !== base) {
                                    onCommitPacking(next)
                                    setSelectedLineIds(new Set())
                                }
                            }}
                            onOpenSplitLine={(
                                lineId,
                                totalQty,
                                sourceParcelId,
                            ) =>
                                onOpenSplitLine(
                                    currentDestKey,
                                    lineId,
                                    totalQty,
                                    sourceParcelId,
                                )
                            }
                            onRebalanceLine={(lineId) =>
                                onCommitPacking(
                                    rebalanceOverpackedLine(
                                        materializeDest(currentDestKey),
                                        currentDestKey,
                                        lineId,
                                    ),
                                )
                            }
                            onFocusParcel={triggerParcelHighlight}
                        />

                        <PackingParcelsPane
                            idPrefix={`${idPrefix}-wb`}
                            destination={selectedDestination}
                            index={index}
                            parcels={destParcels}
                            selectedLineIds={selectedLineIds}
                            filterByParcelId={filterByParcelId}
                            highlightedParcelId={highlightedParcelId}
                            highlightedItemLineId={highlightedLineId}
                            lastCarrierUsed={lastCarrierUsed}
                            disabled={disabled}
                            inspectorMode={inspectorMode}
                            itemName={itemName}
                            itemUnit={itemUnit}
                            onPatchParcel={(parcelId, updater) => {
                                const base = materializeDest(currentDestKey)
                                const updated = base.packages.map((row) =>
                                    row.id === parcelId ? updater(row) : row,
                                )
                                const target = updated.find(
                                    (row) => row.id === parcelId,
                                )
                                if (target?.carrier.trim()) {
                                    onSetLastCarrierUsed(target.carrier.trim())
                                }
                                onCommitPacking({ ...base, packages: updated })
                            }}
                            onChangeParcelItemQty={(parcelId, lineId, qty) => {
                                const base = materializeDest(currentDestKey)
                                onCommitPacking({
                                    ...base,
                                    packages: base.packages.map((row) =>
                                        row.id === parcelId
                                            ? {
                                                  ...row,
                                                  items: changePackageItem(
                                                      row.items,
                                                      lineId,
                                                      qty,
                                                  ),
                                              }
                                            : row,
                                    ),
                                })
                            }}
                            onRemoveParcelItem={(parcelId, lineId) =>
                                onCommitPacking(
                                    removeItemFromPackage(
                                        materializeDest(currentDestKey),
                                        parcelId,
                                        lineId,
                                    ),
                                )
                            }
                            onMoveParcelItem={(fromId, toId, lineId) =>
                                onCommitPacking(
                                    movePackageItem(
                                        materializeDest(currentDestKey),
                                        fromId,
                                        toId,
                                        lineId,
                                    ),
                                )
                            }
                            onRemoveParcel={(parcelId) => {
                                const base = materializeDest(currentDestKey)
                                onCommitPacking({
                                    ...base,
                                    packages: base.packages.filter(
                                        (row) => row.id !== parcelId,
                                    ),
                                })
                            }}
                            onRemoveParcels={(parcelIds) => {
                                const removeSet = new Set(parcelIds)
                                const base = materializeDest(currentDestKey)
                                onCommitPacking({
                                    ...base,
                                    packages: base.packages.filter(
                                        (row) => !removeSet.has(row.id),
                                    ),
                                })
                            }}
                            onMergeParcels={(parcelIds, preferredPrimaryId) =>
                                onCommitPacking(
                                    mergeSelectedPackages(
                                        materializeDest(currentDestKey),
                                        currentDestKey,
                                        parcelIds,
                                        preferredPrimaryId,
                                    ),
                                )
                            }
                            onAddEmptyParcel={() => {
                                const base = materializeDest(currentDestKey)
                                const emptyParcel: DeliveryPackage = {
                                    id: crypto.randomUUID(),
                                    destination_key: currentDestKey,
                                    carrier: lastCarrierUsed,
                                    tracking_no: "",
                                    items: [],
                                }
                                onCommitPacking({
                                    ...base,
                                    packages: [...base.packages, emptyParcel],
                                })
                            }}
                            onAddSelectedToParcel={(parcelId) => {
                                const base = materializeDest(currentDestKey)
                                const next = addItemsToExistingPackage(
                                    base,
                                    currentDestKey,
                                    parcelId,
                                    [...selectedLineIds],
                                )
                                if (next !== base) {
                                    onCommitPacking(next)
                                    setSelectedLineIds(new Set())
                                }
                            }}
                            onPackRemainingMerged={() => {
                                const base = materializeDest(currentDestKey)
                                onCommitPacking(
                                    packItemsIntoNewPackage(
                                        base,
                                        currentDestKey,
                                        selectedDestination.items.map(
                                            (i) => i.delivery_line_id,
                                        ),
                                        { carrier: lastCarrierUsed },
                                    ),
                                )
                            }}
                            onPackRemainingIndividually={() => {
                                const base = materializeDest(currentDestKey)
                                onCommitPacking(
                                    packItemsIndividually(
                                        base,
                                        currentDestKey,
                                        selectedDestination.items.map(
                                            (i) => i.delivery_line_id,
                                        ),
                                        { carrier: lastCarrierUsed },
                                    ),
                                )
                            }}
                            onBatchSetCarrier={(parcelIds, carrier) => {
                                const targetSet = new Set(parcelIds)
                                const base = materializeDest(currentDestKey)
                                onSetLastCarrierUsed(carrier)
                                onCommitPacking({
                                    ...base,
                                    packages: base.packages.map((row) =>
                                        targetSet.has(row.id)
                                            ? { ...row, carrier }
                                            : row,
                                    ),
                                })
                            }}
                            onOpenPasteTracking={() =>
                                onOpenPasteTracking(currentDestKey)
                            }
                            onOpenSplitParcel={(parcelId) => {
                                materializeDest(currentDestKey)
                                onOpenSplitParcel(parcelId)
                            }}
                            onToggleFilterByParcel={(parcelId) =>
                                setFilterByParcelId((current) =>
                                    current === parcelId ? null : parcelId,
                                )
                            }
                        />
                    </div>
                )}
            </div>
        </div>
    )
}

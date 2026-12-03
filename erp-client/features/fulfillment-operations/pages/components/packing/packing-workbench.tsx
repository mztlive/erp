"use client"

import {
    useEffect,
    useImperativeHandle,
    useMemo,
    useRef,
    useState,
    type Ref,
} from "react"
import {
    CheckIcon,
    ChevronRightIcon,
    CircleAlertIcon,
    CircleIcon,
    LayersIcon,
    MapPinIcon,
    MinusIcon,
    ScissorsIcon,
    SearchIcon,
} from "lucide-react"
import { BusinessStatusBadge } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { toast } from "@/components/ui/toast"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { isWorkspaceFrame } from "@/lib/workspace-tabs"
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
import {
    PackingVirtualList,
    type PackingVirtualListHandle,
} from "./packing-virtual-list"

export type PackingWorkbenchHandle = {
    revealTarget: (destKey: string, targetId?: string) => void
    getVisibleDestKeys: () => string[]
}

type AddressQueueFilter = "all" | "pending" | "issue" | "ready"

/** 三区满屏装箱工作台：左地址队列（虚拟滚动+多选） / 中待发商品 / 右包裹物流（支持跨地址回车连打）。 */
export function PackingWorkbench({
    idPrefix,
    source,
    packing,
    effectivePacking,
    index,
    activeAddressKey,
    checkedDestKeys,
    lastCarrierUsed,
    disabled,
    inspectorMode,
    singleAddressMode = false,
    compatibleTemplateCount,
    itemName,
    itemSku,
    itemUnit,
    onSelectAddress,
    onCheckedDestKeysChange,
    onCommitPacking,
    onSetLastCarrierUsed,
    onOpenAddressAction,
    onOpenSplitLine,
    onOpenSplitParcel,
    onOpenPasteTracking,
    onOpenApplyTemplate,
    ref,
}: {
    idPrefix: string
    source: DeliveryAddressSnapshot
    packing: DeliveryPacking
    effectivePacking: DeliveryPacking
    index: PackingIndex
    activeAddressKey: string | null
    checkedDestKeys?: ReadonlySet<string>
    lastCarrierUsed: string
    disabled: boolean
    inspectorMode: boolean
    singleAddressMode?: boolean
    compatibleTemplateCount?: number
    itemName: (lineId: string, idx?: number) => string
    itemSku: (lineId: string) => string
    itemUnit: (lineId: string) => string
    onSelectAddress: (key: string) => void
    onCheckedDestKeysChange?: (next: Set<string>) => void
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
    ref?: Ref<PackingWorkbenchHandle>
}) {
    const [addressSearch, setAddressSearch] = useState("")
    const [addrFilter, setAddrFilter] = useState<AddressQueueFilter>("all")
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
    const [forceExpandParcelId, setForceExpandParcelId] = useState<
        string | null
    >(null)
    const [advanceNotice, setAdvanceNotice] = useState<string | null>(null)
    const highlightTimer = useRef<number | null>(null)
    const advanceTimer = useRef<number | null>(null)
    const addrListRef = useRef<PackingVirtualListHandle>(null)
    const lastAddrAnchorRef = useRef<number | null>(null)
    const addrShiftPressedRef = useRef(false)
    const pendingAutoFocusDestKeyRef = useRef<string | null>(null)

    useEffect(
        () => () => {
            if (highlightTimer.current != null) {
                window.clearTimeout(highlightTimer.current)
            }
            if (advanceTimer.current != null) {
                window.clearTimeout(advanceTimer.current)
            }
        },
        [],
    )

    const multiAddress = source.destinations.length > 1
    const showMultiAddressRail = multiAddress && !singleAddressMode

    const addressStats = useMemo(() => {
        let readyCount = 0
        let pendingCount = 0
        let issueCount = 0
        const hasIssueSet = new Set<string>()
        for (const dest of source.destinations) {
            const summary = index.destSummary.get(dest.key)
            const hasIssue =
                Boolean(dest.pending_address) ||
                Boolean(
                    summary &&
                    (summary.unpackedItems > 0 ||
                        summary.overpackedItems > 0 ||
                        summary.duplicateCount > 0 ||
                        (!summary.ready &&
                            !summary.skipped &&
                            summary.parcelCount === 0 &&
                            summary.activeItems > 0)),
                )
            if (hasIssue) {
                issueCount += 1
                hasIssueSet.add(dest.key)
            }
            if (summary?.ready) readyCount += 1
            else pendingCount += 1
        }
        return { readyCount, pendingCount, issueCount, hasIssueSet }
    }, [index.destSummary, source.destinations])

    const visibleDestinations = useMemo(() => {
        const q = addressSearch.trim().toLocaleLowerCase()
        return source.destinations.filter((dest) => {
            const summary = index.destSummary.get(dest.key)
            if (addrFilter === "ready" && !summary?.ready) return false
            if (addrFilter === "pending" && summary?.ready) return false
            if (
                addrFilter === "issue" &&
                !addressStats.hasIssueSet.has(dest.key)
            ) {
                return false
            }
            if (!q) return true
            const parcels = index.parcelsByDest.get(dest.key) ?? []
            const hay = [
                dest.recipient,
                dest.phone,
                dest.address,
                ...dest.items.map(
                    (entry, idx) =>
                        `${itemName(entry.delivery_line_id, idx)} ${itemSku(entry.delivery_line_id)}`,
                ),
                ...parcels.map((p) => `${p.carrier} ${p.tracking_no}`),
            ]
                .join(" ")
                .toLocaleLowerCase()
            return hay.includes(q)
        })
    }, [
        addrFilter,
        addressSearch,
        addressStats.hasIssueSet,
        index.destSummary,
        index.parcelsByDest,
        itemName,
        itemSku,
        source.destinations,
    ])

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
            if (dest.pending_address) return false
            const summary = index.destSummary.get(dest.key)
            return summary && !summary.ready && !summary.skipped
        })
    }, [currentOrder, index.destSummary, source.destinations])

    useEffect(() => {
        setSelectedLineIds(new Set())
        setFilterByParcelId(null)
        setHighlightedParcelId(null)
        setHighlightedLineId(null)
        setForceExpandParcelId(null)
    }, [currentDestKey])

    useEffect(() => {
        if (pendingAutoFocusDestKeyRef.current !== currentDestKey) return
        pendingAutoFocusDestKeyRef.current = null
        const targetParcel =
            destParcels.find((p) => !p.tracking_no.trim()) ??
            destParcels.find((p) => !p.carrier.trim()) ??
            destParcels[0]
        if (!targetParcel) return
        const targetId = `fulfillment-packing-package-${toAutomationIdSegment(targetParcel.id)}-tracking`
        requestAnimationFrame(() => {
            const el = document.getElementById(targetId)
            if (el instanceof HTMLInputElement) {
                el.focus()
                el.select()
            }
        })
    }, [currentDestKey, destParcels])

    useImperativeHandle(
        ref,
        () => ({
            revealTarget(destKey, targetId) {
                setAddressSearch("")
                setAddrFilter("all")
                setFilterByParcelId(null)
                const idx = source.destinations.findIndex(
                    (d) => d.key === destKey,
                )
                if (idx >= 0) {
                    requestAnimationFrame(() =>
                        addrListRef.current?.scrollToIndex(idx),
                    )
                }
                if (
                    targetId &&
                    targetId.startsWith("fulfillment-packing-package-")
                ) {
                    const parcels = index.parcelsByDest.get(destKey) ?? []
                    const matched = parcels.find((p) =>
                        targetId.startsWith(
                            `fulfillment-packing-package-${toAutomationIdSegment(p.id)}-`,
                        ),
                    )
                    if (
                        matched &&
                        (targetId.includes("-item-") ||
                            targetId.endsWith("-edit-items"))
                    ) {
                        setForceExpandParcelId(matched.id)
                    }
                }
            },
            getVisibleDestKeys() {
                return visibleDestinations.map((d) => d.key)
            },
        }),
        [index.parcelsByDest, source.destinations, visibleDestinations],
    )

    useEffect(() => {
        if (!showMultiAddressRail || visibleDestinations.length < 2) return
        const handleKeyDown = (event: KeyboardEvent) => {
            if (event.defaultPrevented || event.isComposing) return
            if (
                !event.altKey ||
                event.ctrlKey ||
                event.metaKey ||
                event.shiftKey
            ) {
                return
            }
            if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return
            if (
                isWorkspaceFrame() &&
                window.frameElement?.getAttribute("data-workspace-active") !==
                    "true"
            ) {
                return
            }
            if (
                document.querySelector(
                    '[role="dialog"]:not([data-closed]):not([data-slot="toast"]):not([data-business-component="task-action-sheet"]), [role="alertdialog"]:not([data-closed])',
                )
            ) {
                return
            }
            event.preventDefault()
            const curIdx = visibleDestinations.findIndex(
                (d) => d.key === currentDestKey,
            )
            const nextIdx =
                event.key === "ArrowDown"
                    ? Math.min(visibleDestinations.length - 1, curIdx + 1)
                    : Math.max(0, (curIdx < 0 ? 1 : curIdx) - 1)
            const target = visibleDestinations[nextIdx]
            if (!target || target.key === currentDestKey) return
            onSelectAddress(target.key)
            addrListRef.current?.scrollToIndex(nextIdx)
        }
        window.addEventListener("keydown", handleKeyDown)
        return () => window.removeEventListener("keydown", handleKeyDown)
    }, [
        currentDestKey,
        onSelectAddress,
        showMultiAddressRail,
        visibleDestinations,
    ])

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

    const applyMerge = (merge: () => DeliveryPacking) => {
        try {
            onCommitPacking(merge())
        } catch (error) {
            toast.add({
                title: "合并包裹失败",
                description: error instanceof Error ? error.message : undefined,
                type: "error",
            })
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

    const visibleCheckedCount = useMemo(
        () =>
            checkedDestKeys
                ? visibleDestinations.filter((d) => checkedDestKeys.has(d.key))
                      .length
                : 0,
        [checkedDestKeys, visibleDestinations],
    )

    const toggleCheckedAddr = (
        destKey: string,
        rowIdx: number,
        shiftKey: boolean,
    ) => {
        if (!onCheckedDestKeysChange) return
        const next = new Set(checkedDestKeys)
        const shouldSelect = !next.has(destKey)
        if (
            shiftKey &&
            lastAddrAnchorRef.current != null &&
            lastAddrAnchorRef.current !== rowIdx
        ) {
            const start = Math.min(lastAddrAnchorRef.current, rowIdx)
            const end = Math.max(lastAddrAnchorRef.current, rowIdx)
            for (let i = start; i <= end; i += 1) {
                const target = visibleDestinations[i]
                if (!target) continue
                if (shouldSelect) next.add(target.key)
                else next.delete(target.key)
            }
        } else {
            if (shouldSelect) next.add(destKey)
            else next.delete(destKey)
        }
        lastAddrAnchorRef.current = rowIdx
        onCheckedDestKeysChange(next)
    }

    const handleAdvanceAfterLastTracking = () => {
        if (!showMultiAddressRail || !nextIncompleteAddress) return
        pendingAutoFocusDestKeyRef.current = nextIncompleteAddress.key
        onSelectAddress(nextIncompleteAddress.key)
        const nextVisibleIdx = visibleDestinations.findIndex(
            (d) => d.key === nextIncompleteAddress.key,
        )
        if (nextVisibleIdx >= 0) {
            requestAnimationFrame(() =>
                addrListRef.current?.scrollToIndex(nextVisibleIdx),
            )
        }
        if (advanceTimer.current != null) {
            window.clearTimeout(advanceTimer.current)
        }
        setAdvanceNotice(
            `已自动切至下一待填地址：${nextIncompleteAddress.recipient || "收货地址"}`,
        )
        advanceTimer.current = window.setTimeout(() => {
            setAdvanceNotice(null)
            advanceTimer.current = null
        }, 2500)
    }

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
        <div className="@container/packing-workbench flex min-h-0 min-w-0 flex-1 flex-col">
            <div
                className={cn(
                    "grid min-h-0 min-w-0 flex-1 gap-0",
                    showMultiAddressRail
                        ? "grid-cols-1 @[840px]/packing-workbench:grid-cols-[17.5rem_minmax(0,1fr)]"
                        : "grid-cols-1",
                )}
            >
                {/* 区域 3A：左侧地址队列（独立整列侧栏 + 虚拟滚动 + 多选批处理） */}
                {showMultiAddressRail ? (
                    <aside
                        aria-label="收货地址队列"
                        className="flex max-h-60 min-h-0 flex-col border-b border-border/60 bg-surface-sunken/25 @[840px]/packing-workbench:max-h-none @[840px]/packing-workbench:border-r @[840px]/packing-workbench:border-b-0"
                    >
                        <div className="shrink-0 space-y-2 border-b border-border/60 p-2.5">
                            <div className="relative">
                                <SearchIcon
                                    aria-hidden="true"
                                    className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                                />
                                <Input
                                    id={`${idPrefix}-wb-addr-search`}
                                    type="search"
                                    size="sm"
                                    aria-label="搜索收货地址、单号或商品"
                                    placeholder="搜收货人 / 手机 / 地址 / 单号"
                                    value={addressSearch}
                                    onChange={(event) =>
                                        setAddressSearch(event.target.value)
                                    }
                                    className="bg-card pl-7"
                                />
                            </div>

                            <div className="flex flex-wrap items-center gap-1">
                                {(
                                    [
                                        {
                                            key: "all",
                                            label: `全部 ${source.destinations.length}`,
                                            show: true,
                                        },
                                        {
                                            key: "pending",
                                            label: `待填 ${addressStats.pendingCount}`,
                                            show: true,
                                        },
                                        {
                                            key: "issue",
                                            label: `异常 ${addressStats.issueCount}`,
                                            show: addressStats.issueCount > 0,
                                        },
                                        {
                                            key: "ready",
                                            label: `就绪 ${addressStats.readyCount}`,
                                            show: true,
                                        },
                                    ] as const
                                )
                                    .filter((item) => item.show)
                                    .map((item) => (
                                        <Button
                                            key={item.key}
                                            id={`${idPrefix}-wb-addr-filter-${item.key}`}
                                            type="button"
                                            size="xs"
                                            variant={
                                                addrFilter === item.key
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            aria-pressed={
                                                addrFilter === item.key
                                            }
                                            className="h-6 px-1.5 text-tiny"
                                            onClick={() =>
                                                setAddrFilter(item.key)
                                            }
                                        >
                                            {item.label}
                                        </Button>
                                    ))}
                            </div>
                        </div>

                        {onCheckedDestKeysChange ? (
                            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-surface-sunken/40 px-3 py-1.5 text-tiny text-muted-foreground">
                                <label className="inline-flex cursor-pointer items-center gap-1.5 text-xs text-foreground">
                                    <NativeCheckbox
                                        id={`${idPrefix}-wb-addr-check-all`}
                                        aria-label="全选当前筛选地址"
                                        checked={
                                            visibleDestinations.length > 0 &&
                                            visibleCheckedCount ===
                                                visibleDestinations.length
                                        }
                                        indeterminate={
                                            visibleCheckedCount > 0 &&
                                            visibleCheckedCount <
                                                visibleDestinations.length
                                        }
                                        disabled={
                                            disabled ||
                                            visibleDestinations.length === 0
                                        }
                                        onCheckedChange={(checked) => {
                                            const next = new Set(
                                                checkedDestKeys,
                                            )
                                            for (const dest of visibleDestinations) {
                                                if (checked) next.add(dest.key)
                                                else next.delete(dest.key)
                                            }
                                            onCheckedDestKeysChange(next)
                                        }}
                                    />
                                    <span>
                                        {(checkedDestKeys?.size ?? 0) > 0
                                            ? `已选 ${checkedDestKeys?.size}`
                                            : "全选"}
                                    </span>
                                </label>
                                <span className="num">Alt+↑↓</span>
                            </div>
                        ) : null}

                        {visibleDestinations.length === 0 ? (
                            <p className="py-10 text-center text-xs text-muted-foreground">
                                没有匹配的地址
                            </p>
                        ) : (
                            <PackingVirtualList
                                ref={addrListRef}
                                items={visibleDestinations}
                                estimateRowHeight={58}
                                getKey={(dest) => dest.key}
                                renderRow={(dest, rowIdx) => {
                                    const summary = index.destSummary.get(
                                        dest.key,
                                    )
                                    const parcels =
                                        index.parcelsByDest.get(dest.key) ?? []
                                    const selected = dest.key === currentDestKey
                                    const checked = Boolean(
                                        checkedDestKeys?.has(dest.key),
                                    )
                                    const hasIssue =
                                        addressStats.hasIssueSet.has(dest.key)
                                    const firstParcel = parcels[0]
                                    const subText = dest.pending_address
                                        ? `待补收货地址 · ${dest.items.length} 种`
                                        : summary && summary.duplicateCount > 0
                                          ? "存在重复单号"
                                          : summary &&
                                              summary.overpackedItems > 0
                                            ? `超装 ${summary.overpackedItems} 种`
                                            : summary &&
                                                summary.unpackedItems > 0
                                              ? `尚有 ${summary.unpackedItems} 种未装箱`
                                              : summary?.ready &&
                                                  firstParcel?.tracking_no.trim()
                                                ? `${firstParcel.carrier ? `${firstParcel.carrier} ` : ""}${firstParcel.tracking_no}${parcels.length > 1 ? ` 等${parcels.length}包` : ""}`
                                                : `${dest.address || "—"} · ${dest.items.length}种`

                                    return (
                                        <div
                                            className={cn(
                                                "flex items-center gap-2 border-l-2 py-2 pr-2.5 pl-3 transition-colors",
                                                selected
                                                    ? "border-l-primary bg-card font-medium"
                                                    : "border-l-transparent hover:bg-card/70",
                                                checked && "bg-info-soft/35",
                                            )}
                                        >
                                            {onCheckedDestKeysChange ? (
                                                <NativeCheckbox
                                                    id={`${idPrefix}-wb-addr-check-${toAutomationIdSegment(dest.key)}`}
                                                    aria-label={`勾选地址 ${dest.recipient || "待补地址"}`}
                                                    checked={checked}
                                                    disabled={disabled}
                                                    onPointerDown={(event) => {
                                                        addrShiftPressedRef.current =
                                                            event.shiftKey
                                                    }}
                                                    onKeyDown={(event) => {
                                                        addrShiftPressedRef.current =
                                                            event.shiftKey
                                                    }}
                                                    onCheckedChange={() => {
                                                        const isShift =
                                                            addrShiftPressedRef.current
                                                        addrShiftPressedRef.current = false
                                                        toggleCheckedAddr(
                                                            dest.key,
                                                            rowIdx,
                                                            isShift,
                                                        )
                                                    }}
                                                />
                                            ) : null}
                                            <button
                                                id={`${idPrefix}-wb-addr-${toAutomationIdSegment(dest.key)}`}
                                                type="button"
                                                aria-current={
                                                    selected
                                                        ? "true"
                                                        : undefined
                                                }
                                                onClick={() =>
                                                    onSelectAddress(dest.key)
                                                }
                                                className="flex min-w-0 flex-1 items-center gap-2 text-left text-xs"
                                            >
                                                <span className="min-w-0 flex-1 space-y-0.5">
                                                    <span className="flex items-center justify-between gap-1.5">
                                                        <span className="truncate text-foreground">
                                                            {dest.recipient ||
                                                                "待补收货地址"}
                                                        </span>
                                                        <span className="num shrink-0 text-tiny font-normal text-muted-foreground">
                                                            {summary?.parcelCount ??
                                                                0}
                                                            包
                                                        </span>
                                                    </span>
                                                    <span
                                                        className={cn(
                                                            "num block truncate text-tiny font-normal",
                                                            hasIssue
                                                                ? "text-warning-soft-foreground"
                                                                : "text-muted-foreground",
                                                        )}
                                                    >
                                                        {subText}
                                                    </span>
                                                </span>
                                                <span
                                                    className="shrink-0"
                                                    aria-hidden="true"
                                                >
                                                    {summary?.ready ? (
                                                        <CheckIcon className="size-3.5 text-success" />
                                                    ) : hasIssue ? (
                                                        <CircleAlertIcon className="size-3.5 text-warning-soft-foreground" />
                                                    ) : summary?.skipped ? (
                                                        <MinusIcon className="size-3.5 text-muted-foreground" />
                                                    ) : (
                                                        <CircleIcon className="size-3 text-warning-soft-foreground" />
                                                    )}
                                                </span>
                                            </button>
                                        </div>
                                    )
                                }}
                            />
                        )}
                    </aside>
                ) : null}

                {/* 区域 3B：右侧当前地址作业区（通栏一体化子顶栏 + 笔直 1px 分栏双区） */}
                <div className="@container/address-stage flex min-h-0 min-w-0 flex-1 flex-col gap-0">
                    {/* 当前地址信息与分箱模式栏 */}
                    <div className="flex shrink-0 flex-wrap items-center justify-between gap-x-4 gap-y-2 border-b border-border/60 bg-card px-4 py-2.5 text-xs">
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
                                    <span className="text-body-compact font-semibold text-foreground">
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
                                {multiAddress
                                    ? ` · 第 ${currentOrder + 1}/${source.destinations.length}`
                                    : ""}
                            </span>
                            {advanceNotice ? (
                                <span
                                    role="status"
                                    className="rounded bg-info-soft px-1.5 py-0.5 text-tiny text-info-soft-foreground"
                                >
                                    {advanceNotice}
                                </span>
                            ) : null}
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                            {!inspectorMode &&
                            !selectedDestination.pending_address &&
                            (destSummary?.activeItems ?? 0) > 1 ? (
                                <div className="flex items-center gap-1.5">
                                    <span className="text-xs text-muted-foreground">
                                        分箱：
                                    </span>
                                    <div
                                        role="group"
                                        aria-label="当前地址分箱方式"
                                        className="inline-flex items-center rounded-md border border-border/70 bg-surface-sunken p-0.5"
                                    >
                                        <Button
                                            id={`fulfillment-packing-address-${destSeg}-merge`}
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                            className={cn(
                                                "h-6 rounded-sm px-2 text-tiny",
                                                isMergedDest
                                                    ? "bg-card font-semibold text-primary ring-1 ring-inset ring-primary/30 shadow-xs hover:bg-card hover:text-primary"
                                                    : "text-muted-foreground hover:text-foreground",
                                            )}
                                            disabled={disabled}
                                            aria-pressed={isMergedDest}
                                            onClick={() => {
                                                if (!isMergedDest) {
                                                    applyMerge(() =>
                                                        mergeDestinationPackages(
                                                            materializeDest(
                                                                currentDestKey,
                                                            ),
                                                            currentDestKey,
                                                        ),
                                                    )
                                                }
                                            }}
                                        >
                                            <LayersIcon aria-hidden="true" />
                                            合发 1 包
                                        </Button>
                                        <Button
                                            id={`fulfillment-packing-address-${destSeg}-split-by-item`}
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                            className={cn(
                                                "h-6 rounded-sm px-2 text-tiny",
                                                isPerItemDest
                                                    ? "bg-card font-semibold text-primary ring-1 ring-inset ring-primary/30 shadow-xs hover:bg-card hover:text-primary"
                                                    : "text-muted-foreground hover:text-foreground",
                                            )}
                                            disabled={disabled}
                                            aria-pressed={isPerItemDest}
                                            onClick={() => {
                                                if (!isPerItemDest) {
                                                    onCommitPacking(
                                                        splitDestinationByItems(
                                                            materializeDest(
                                                                currentDestKey,
                                                            ),
                                                            currentDestKey,
                                                        ),
                                                    )
                                                }
                                            }}
                                        >
                                            <ScissorsIcon aria-hidden="true" />
                                            按商品分开发
                                        </Button>
                                    </div>
                                </div>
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
                                    className="border-info-border/70 bg-info-soft/45 text-info-soft-foreground hover:bg-info-soft/75"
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
                                        onSelectAddress(
                                            nextIncompleteAddress.key,
                                        )
                                    }
                                >
                                    下一未完成
                                    <ChevronRightIcon aria-hidden="true" />
                                </Button>
                            ) : null}
                        </div>
                    </div>

                    {selectedDestination.pending_address ? (
                        <div className="m-4 rounded-lg border border-dashed bg-surface-sunken/40 p-4 text-xs text-muted-foreground">
                            该分组商品暂无收货地址，本次发货数量固定为
                            0。点击右上角「补充地址」补齐后即可进行分箱和登记物流，其他地址的商品可先发。
                        </div>
                    ) : (
                        <div className="grid min-h-0 flex-1 grid-cols-1 divide-y divide-border/60 @[640px]/address-stage:grid-cols-[minmax(0,1.05fr)_minmax(0,1fr)] @[640px]/address-stage:divide-x @[640px]/address-stage:divide-y-0">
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
                                onPackSelectedToExisting={(
                                    parcelId,
                                    lineIds,
                                ) => {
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
                                forceExpandParcelId={forceExpandParcelId}
                                lastCarrierUsed={lastCarrierUsed}
                                multiAddress={multiAddress}
                                disabled={disabled}
                                inspectorMode={inspectorMode}
                                itemName={itemName}
                                itemUnit={itemUnit}
                                onAdvanceAfterLastTracking={
                                    showMultiAddressRail &&
                                    nextIncompleteAddress
                                        ? handleAdvanceAfterLastTracking
                                        : undefined
                                }
                                onPatchParcel={(parcelId, updater) => {
                                    const base = materializeDest(currentDestKey)
                                    const updated = base.packages.map((row) =>
                                        row.id === parcelId
                                            ? updater(row)
                                            : row,
                                    )
                                    const target = updated.find(
                                        (row) => row.id === parcelId,
                                    )
                                    if (target?.carrier.trim()) {
                                        onSetLastCarrierUsed(
                                            target.carrier.trim(),
                                        )
                                    }
                                    onCommitPacking({
                                        ...base,
                                        packages: updated,
                                    })
                                }}
                                onChangeParcelItemQty={(
                                    parcelId,
                                    lineId,
                                    qty,
                                ) => {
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
                                onMergeParcels={(
                                    parcelIds,
                                    preferredPrimaryId,
                                ) =>
                                    applyMerge(() =>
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
                                        packages: [
                                            ...base.packages,
                                            emptyParcel,
                                        ],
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
        </div>
    )
}

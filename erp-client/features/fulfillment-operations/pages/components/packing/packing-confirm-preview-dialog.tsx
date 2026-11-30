"use client"

import { useCallback, useMemo, useState } from "react"
import { DownloadIcon, FilterIcon, SearchIcon, XIcon } from "lucide-react"
import { BusinessStatusBadge, TaskRiskSummaryBar } from "@/components/business"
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
import { LoadingButton } from "@/components/ui/loading-button"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { downloadBlob } from "@/lib/download-blob"
import {
    compactFixed,
    compareDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import {
    packingSum,
    type DeliveryAddressSnapshot,
    type DeliveryDestination,
    type DeliveryPacking,
    type PackingItem,
} from "../../../lib/delivery-packing"
import { packingQuantity } from "../../../lib/packing-allocation"
import {
    buildPackingIndex,
    packingLineKey,
    type PackingLineAssignment,
    type PackingLineBalance,
} from "../../../lib/packing-index"
import { exportPackingListWorkbook } from "../../../lib/packing-import"
import type { FulfillmentOperation } from "../../../types"
import { PackingVirtualList } from "./packing-virtual-list"

type PreviewParcelRow = {
    parcel: DeliveryPacking["packages"][number]
    parcelNo: number
    dest: DeliveryDestination | undefined
    totalQty: string
    itemSummaryText: string
    flagged: boolean
    searchText: string
}

type PreviewItemRow = {
    key: string
    dest: DeliveryDestination
    item: PackingItem
    name: string
    sku: string
    unit: string
    bal: PackingLineBalance | undefined
    assigns: PackingLineAssignment[]
    unshipped: string
    flagged: boolean
    searchText: string
}

/** L3 发货核对预览：同层双视角切换（按包裹 / 按商品），异常项一键「回改」。 */
export function PackingConfirmPreviewDialog({
    open,
    onOpenChange,
    operation,
    packing,
    source,
    pending,
    actionLabel,
    onLocateTarget,
    onConfirmPost,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    operation: FulfillmentOperation
    packing: DeliveryPacking
    source: DeliveryAddressSnapshot
    pending: boolean
    actionLabel: string
    onLocateTarget: (targetId: string) => void
    onConfirmPost: () => void
}) {
    const [view, setView] = useState<"parcels" | "items">("parcels")
    const [search, setSearch] = useState("")
    const [onlyFlagged, setOnlyFlagged] = useState(false)
    const [exporting, setExporting] = useState(false)

    const prefix = "fulfillment-packing-confirm-preview"
    const index = useMemo(
        () => buildPackingIndex(packing, source),
        [packing, source],
    )

    const destByKey = useMemo(
        () => new Map(source.destinations.map((dest) => [dest.key, dest])),
        [source.destinations],
    )

    const itemMap = useMemo(
        () => new Map(operation.lines.map((line) => [line.lineId, line])),
        [operation.lines],
    )
    const itemName = useCallback(
        (lineId: string) => itemMap.get(lineId)?.itemName || "商品名称未提供",
        [itemMap],
    )
    const itemSku = useCallback(
        (lineId: string) => itemMap.get(lineId)?.skuCode || "",
        [itemMap],
    )
    const itemUnit = useCallback(
        (lineId: string) => itemMap.get(lineId)?.unitName || "",
        [itemMap],
    )

    const { allItemRows, flaggedLineKeys } = useMemo(() => {
        const parcelById = new Map(packing.packages.map((p) => [p.id, p]))
        const rows: PreviewItemRow[] = []
        const flaggedKeys = new Set<string>()
        for (const dest of source.destinations) {
            for (const item of dest.items) {
                const key = packingLineKey(dest.key, item.delivery_line_id)
                const bal = index.lineBalance.get(key)
                const assigns = index.lineAssignments.get(key) ?? []
                const name = itemName(item.delivery_line_id)
                const sku = itemSku(item.delivery_line_id)
                const unit = itemUnit(item.delivery_line_id)

                let unshipped = "0"
                try {
                    unshipped = compactFixed(
                        subtractFixed(item.quantity, bal?.dispatch ?? "0", {
                            maxScale: 6,
                            outputScale: 6,
                        }),
                    )
                } catch {
                    unshipped = "—"
                }

                let isPartial = false
                if (bal) {
                    try {
                        isPartial =
                            compareDecimal(bal.dispatch, bal.limit, 6) < 0
                    } catch {
                        isPartial = false
                    }
                }
                const flagged =
                    bal?.status === "zero" || isPartial || assigns.length >= 2
                if (flagged) flaggedKeys.add(key)

                const trackingList = assigns
                    .map((a) => parcelById.get(a.parcelId)?.tracking_no ?? "")
                    .join(" ")
                const searchText =
                    `${name} ${sku} ${dest.recipient} ${dest.phone} ${dest.address} ${trackingList}`.toLocaleLowerCase()

                rows.push({
                    key,
                    dest,
                    item,
                    name,
                    sku,
                    unit,
                    bal,
                    assigns,
                    unshipped,
                    flagged,
                    searchText,
                })
            }
        }
        return { allItemRows: rows, flaggedLineKeys: flaggedKeys }
    }, [
        index.lineAssignments,
        index.lineBalance,
        itemName,
        itemSku,
        itemUnit,
        packing.packages,
        source.destinations,
    ])

    const allParcelRows = useMemo<PreviewParcelRow[]>(() => {
        return packing.packages.map((parcel, idx) => {
            const parcelNo = index.parcelGlobalIndex.get(parcel.id) ?? idx + 1
            const dest = destByKey.get(parcel.destination_key)
            const totalQty = parcel.items.length
                ? compactFixed(
                      packingSum(parcel.items.map((entry) => entry.quantity)),
                  )
                : "0"
            const previewItems = parcel.items
                .slice(0, 6)
                .map(
                    (entry) =>
                        `${itemName(entry.delivery_line_id)} ×${packingQuantity(entry.quantity)}`,
                )
                .join("、")
            const itemSummaryText =
                parcel.items.length > 6
                    ? `${previewItems} … 等 ${parcel.items.length} 项`
                    : previewItems
            const destParcelCount =
                index.parcelsByDest.get(parcel.destination_key)?.length ?? 0
            const hasFlaggedItem = parcel.items.some((entry) =>
                flaggedLineKeys.has(
                    packingLineKey(
                        parcel.destination_key,
                        entry.delivery_line_id,
                    ),
                ),
            )
            const flagged =
                parcel.items.length > 20 ||
                destParcelCount >= 2 ||
                hasFlaggedItem
            const itemsSearch = parcel.items
                .map(
                    (entry) =>
                        `${itemName(entry.delivery_line_id)} ${itemSku(entry.delivery_line_id)}`,
                )
                .join(" ")
            const searchText =
                `${dest?.recipient ?? ""} ${dest?.phone ?? ""} ${dest?.address ?? ""} ${parcel.carrier} ${parcel.tracking_no} #${parcelNo} ${itemsSearch}`.toLocaleLowerCase()
            return {
                parcel,
                parcelNo,
                dest,
                totalQty,
                itemSummaryText,
                flagged,
                searchText,
            }
        })
    }, [
        destByKey,
        flaggedLineKeys,
        index.parcelGlobalIndex,
        index.parcelsByDest,
        itemName,
        itemSku,
        packing.packages,
    ])

    const normalizedSearch = search.trim().toLocaleLowerCase()
    const isFiltered = normalizedSearch.length > 0 || onlyFlagged

    const filteredParcels = useMemo(() => {
        if (!isFiltered) return allParcelRows
        return allParcelRows.filter((row) => {
            if (onlyFlagged && !row.flagged) return false
            if (
                normalizedSearch &&
                !row.searchText.includes(normalizedSearch)
            ) {
                return false
            }
            return true
        })
    }, [allParcelRows, isFiltered, normalizedSearch, onlyFlagged])

    const filteredItemRows = useMemo(() => {
        if (!isFiltered) return allItemRows
        return allItemRows.filter((row) => {
            if (onlyFlagged && !row.flagged) return false
            if (
                normalizedSearch &&
                !row.searchText.includes(normalizedSearch)
            ) {
                return false
            }
            return true
        })
    }, [allItemRows, isFiltered, normalizedSearch, onlyFlagged])

    const resetFilters = () => {
        setSearch("")
        setOnlyFlagged(false)
    }

    const summary = useMemo(() => {
        let activeAddresses = 0
        let totalSkus = 0
        let activeSkus = 0
        let zeroSkus = 0
        let partialSkus = 0
        const multiParcelSkus: Array<{
            name: string
            parcelCount: number
            targetId: string
        }> = []
        const denseParcels: Array<{
            parcelNo: number
            itemCount: number
            targetId: string
        }> = []

        for (const dest of source.destinations) {
            const destSum = index.destSummary.get(dest.key)
            if (destSum && destSum.activeItems > 0) activeAddresses += 1
            for (const item of dest.items) {
                totalSkus += 1
                const key = packingLineKey(dest.key, item.delivery_line_id)
                const bal = index.lineBalance.get(key)
                if (!bal) continue
                if (bal.status === "zero") {
                    zeroSkus += 1
                } else {
                    activeSkus += 1
                    try {
                        if (compareDecimal(bal.dispatch, bal.limit, 6) < 0) {
                            partialSkus += 1
                        }
                    } catch {
                        /* ignore */
                    }
                }
                const assigns = index.lineAssignments.get(key) ?? []
                if (assigns.length >= 3) {
                    multiParcelSkus.push({
                        name:
                            itemMap.get(item.delivery_line_id)?.itemName ||
                            "商品名称未提供",
                        parcelCount: assigns.length,
                        targetId: `fulfillment-packing-${toAutomationIdSegment(dest.key)}-${toAutomationIdSegment(item.delivery_line_id)}-quantity`,
                    })
                }
            }
        }

        for (const parcel of packing.packages) {
            if (parcel.items.length > 20) {
                denseParcels.push({
                    parcelNo: index.parcelGlobalIndex.get(parcel.id) ?? 1,
                    itemCount: parcel.items.length,
                    targetId: `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-tracking`,
                })
            }
        }

        return {
            activeAddresses,
            totalSkus,
            activeSkus,
            zeroSkus,
            partialSkus,
            multiParcelSkus,
            denseParcels,
        }
    }, [index, itemMap, packing.packages, source.destinations])

    const handleExport = async () => {
        setExporting(true)
        try {
            const blob = await exportPackingListWorkbook({
                operationId: operation.operationId,
                source,
                packing,
                itemName,
                itemSku,
                unit: itemUnit,
            })
            downloadBlob(blob, "履约装箱单.xlsx", {
                linkId: `${prefix}-export-link`,
                revokeDelayMs: 1000,
            })
        } finally {
            setExporting(false)
        }
    }

    const handleEditBack = (targetId: string) => {
        onOpenChange(false)
        requestAnimationFrame(() => onLocateTarget(targetId))
    }

    const hasSoftReminders =
        summary.zeroSkus > 0 ||
        summary.partialSkus > 0 ||
        summary.multiParcelSkus.length > 0 ||
        summary.denseParcels.length > 0 ||
        operation.gate.state === "BLOCKED"

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                size="2xl"
                scroll="body"
                closeButtonId={`${prefix}-close`}
            >
                <DialogHeader>
                    <DialogTitle>提交前发货核对预览</DialogTitle>
                    <DialogDescription>
                        本次向{" "}
                        <span className="num font-medium text-foreground">
                            {summary.activeAddresses}
                        </span>{" "}
                        个地址发出{" "}
                        <span className="num font-medium text-foreground">
                            {packing.packages.length}
                        </span>{" "}
                        个包裹（涵盖{" "}
                        <span className="num font-medium text-foreground">
                            {summary.activeSkus}/{summary.totalSkus}
                        </span>{" "}
                        项商品）；未发数量保留为后续待办。
                    </DialogDescription>
                </DialogHeader>
                <DialogBody className="space-y-4">
                    {hasSoftReminders ? (
                        <TaskRiskSummaryBar
                            id={`${prefix}-reminders`}
                            severity="warning"
                            leadLabel="核对提醒"
                            summary={
                                <span className="inline-flex flex-col gap-0.5">
                                    {summary.zeroSkus > 0 ||
                                    summary.partialSkus > 0 ? (
                                        <span>
                                            部分发货：{summary.zeroSkus}{" "}
                                            项本次不发、
                                            {summary.partialSkus}{" "}
                                            项减量发货，余量将生成后续发货任务。
                                        </span>
                                    ) : null}
                                    {summary.multiParcelSkus.length > 0 ? (
                                        <span>
                                            {summary.multiParcelSkus.length}{" "}
                                            项商品被拆入 3 个及以上包裹（如{" "}
                                            {summary.multiParcelSkus[0]!.name}
                                            ）。
                                        </span>
                                    ) : null}
                                    {summary.denseParcels.length > 0 ? (
                                        <span>
                                            包裹 #
                                            {summary.denseParcels[0]!.parcelNo}{" "}
                                            装入{" "}
                                            {summary.denseParcels[0]!.itemCount}{" "}
                                            种商品，请确认无需分箱。
                                        </span>
                                    ) : null}
                                    {operation.gate.state === "BLOCKED" ? (
                                        <span>
                                            采购预付尚待核对（不阻断按实际发货情况确认）。
                                        </span>
                                    ) : null}
                                </span>
                            }
                            actions={
                                summary.multiParcelSkus[0]
                                    ? [
                                          {
                                              id: "back-to-split",
                                              buttonId: `${prefix}-locate-split`,
                                              label: "回改多包商品",
                                              onClick: () =>
                                                  handleEditBack(
                                                      summary
                                                          .multiParcelSkus[0]!
                                                          .targetId,
                                                  ),
                                          },
                                      ]
                                    : summary.denseParcels[0]
                                      ? [
                                            {
                                                id: "back-to-dense",
                                                buttonId: `${prefix}-locate-dense`,
                                                label: "回改大包裹",
                                                onClick: () =>
                                                    handleEditBack(
                                                        summary.denseParcels[0]!
                                                            .targetId,
                                                    ),
                                            },
                                        ]
                                      : undefined
                            }
                        />
                    ) : null}

                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div
                            role="tablist"
                            aria-label="预览视角"
                            className="flex items-center gap-1 rounded-md bg-surface-sunken p-1"
                        >
                            <Button
                                id={`${prefix}-tab-parcels`}
                                type="button"
                                role="tab"
                                aria-selected={view === "parcels"}
                                size="xs"
                                variant={
                                    view === "parcels" ? "secondary" : "ghost"
                                }
                                onClick={() => setView("parcels")}
                            >
                                按包裹核对 ({allParcelRows.length})
                            </Button>
                            <Button
                                id={`${prefix}-tab-items`}
                                type="button"
                                role="tab"
                                aria-selected={view === "items"}
                                size="xs"
                                variant={
                                    view === "items" ? "secondary" : "ghost"
                                }
                                onClick={() => setView("items")}
                            >
                                按商品核对 ({allItemRows.length})
                            </Button>
                        </div>
                        <span className="num text-xs text-muted-foreground">
                            {isFiltered
                                ? view === "parcels"
                                    ? `已筛出 ${filteredParcels.length} / ${allParcelRows.length} 个包裹`
                                    : `已筛出 ${filteredItemRows.length} / ${allItemRows.length} 项商品`
                                : `涉及 ${source.destinations.length} 个地址 · 共 ${index.totalPackageItemLinks} 条箱内明细`}
                        </span>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        <div className="relative min-w-56 flex-1">
                            <SearchIcon
                                aria-hidden="true"
                                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                id={`${prefix}-search`}
                                size="sm"
                                aria-label="搜索核对明细"
                                placeholder="搜索收货人、手机号、商品或单号"
                                value={search}
                                onChange={(event) =>
                                    setSearch(event.target.value)
                                }
                                className={cn("pl-8", search && "pr-8")}
                            />
                            {search ? (
                                <Button
                                    id={`${prefix}-search-clear`}
                                    type="button"
                                    size="icon-xs"
                                    variant="ghost"
                                    aria-label="清空搜索"
                                    onClick={() => setSearch("")}
                                    className="absolute top-1/2 right-1 -translate-y-1/2 text-muted-foreground"
                                >
                                    <XIcon aria-hidden="true" />
                                </Button>
                            ) : null}
                        </div>
                        <Button
                            id={`${prefix}-only-flagged`}
                            type="button"
                            size="sm"
                            variant={onlyFlagged ? "secondary" : "outline"}
                            aria-pressed={onlyFlagged}
                            className={cn(
                                onlyFlagged &&
                                    "border-warning-border bg-warning-soft text-warning-soft-foreground hover:bg-warning-soft/80",
                            )}
                            onClick={() => setOnlyFlagged((prev) => !prev)}
                        >
                            <FilterIcon aria-hidden="true" />
                            仅看关注项
                        </Button>
                    </div>

                    {view === "parcels" ? (
                        <div className="flex h-[46dvh] flex-col overflow-hidden rounded-md border">
                            <div className="grid shrink-0 grid-cols-[5.5rem_minmax(9rem,1.1fr)_minmax(8.5rem,1fr)_minmax(12rem,1.6fr)_4rem] items-center gap-3 border-b bg-surface-sunken px-3 py-2 text-xs font-medium text-muted-foreground">
                                <span>包裹</span>
                                <span>收货地址</span>
                                <span>承运商与单号</span>
                                <span>箱内商品明细</span>
                                <span className="text-right">操作</span>
                            </div>
                            {filteredParcels.length === 0 ? (
                                <div className="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center text-xs text-muted-foreground">
                                    <p>
                                        {isFiltered
                                            ? "没有符合当前筛选条件的包裹"
                                            : "暂无待核对的包裹"}
                                    </p>
                                    {isFiltered ? (
                                        <Button
                                            id={`${prefix}-reset-filters`}
                                            type="button"
                                            size="xs"
                                            variant="outline"
                                            onClick={resetFilters}
                                        >
                                            清除筛选条件
                                        </Button>
                                    ) : null}
                                </div>
                            ) : (
                                <PackingVirtualList
                                    items={filteredParcels}
                                    estimateRowHeight={68}
                                    getKey={(row) => row.parcel.id}
                                    renderRow={(row) => {
                                        const parcelSeg = toAutomationIdSegment(
                                            row.parcel.id,
                                        )
                                        return (
                                            <div className="grid grid-cols-[5.5rem_minmax(9rem,1.1fr)_minmax(8.5rem,1fr)_minmax(12rem,1.6fr)_4rem] items-start gap-3 px-3 py-2.5 text-body-compact transition-colors hover:bg-muted/40">
                                                <div className="min-w-0">
                                                    <p className="num font-medium whitespace-nowrap">
                                                        包裹 #{row.parcelNo}
                                                    </p>
                                                    {row.parcel.items.length >
                                                    20 ? (
                                                        <span className="mt-0.5 inline-block text-tiny text-warning-soft-foreground">
                                                            {
                                                                row.parcel.items
                                                                    .length
                                                            }{" "}
                                                            种待核
                                                        </span>
                                                    ) : null}
                                                </div>
                                                <div className="min-w-0">
                                                    <p className="truncate font-medium">
                                                        {row.dest?.recipient ||
                                                            "待补地址"}
                                                        {row.dest?.phone ? (
                                                            <span className="num ml-1.5 text-xs font-normal text-muted-foreground">
                                                                {row.dest.phone}
                                                            </span>
                                                        ) : null}
                                                    </p>
                                                    <p className="truncate text-xs text-muted-foreground">
                                                        {row.dest?.address ||
                                                            "—"}
                                                    </p>
                                                </div>
                                                <div className="min-w-0">
                                                    <p className="truncate">
                                                        {row.parcel.carrier ||
                                                            "未填承运商"}
                                                    </p>
                                                    <p className="num truncate text-xs text-muted-foreground">
                                                        {row.parcel
                                                            .tracking_no ||
                                                            "未填单号"}
                                                    </p>
                                                </div>
                                                <div className="min-w-0">
                                                    <p className="num line-clamp-2 text-xs">
                                                        {
                                                            row.parcel.items
                                                                .length
                                                        }{" "}
                                                        种 · 共 {row.totalQty}{" "}
                                                        件：
                                                        {row.itemSummaryText}
                                                    </p>
                                                </div>
                                                <div className="flex justify-end">
                                                    <Button
                                                        id={`${prefix}-edit-parcel-${parcelSeg}`}
                                                        type="button"
                                                        size="xs"
                                                        variant="ghost"
                                                        onClick={() =>
                                                            handleEditBack(
                                                                `fulfillment-packing-package-${parcelSeg}-tracking`,
                                                            )
                                                        }
                                                    >
                                                        回改
                                                    </Button>
                                                </div>
                                            </div>
                                        )
                                    }}
                                />
                            )}
                        </div>
                    ) : (
                        <div className="flex h-[46dvh] flex-col overflow-hidden rounded-md border">
                            <div className="grid shrink-0 grid-cols-[minmax(10rem,1.4fr)_minmax(6.5rem,0.8fr)_5rem_minmax(9rem,1.1fr)_4rem] items-center gap-3 border-b bg-surface-sunken px-3 py-2 text-xs font-medium text-muted-foreground">
                                <span>商品 / 收货人</span>
                                <span>本次 / 应发</span>
                                <span>剩余待发</span>
                                <span>所属包裹</span>
                                <span className="text-right">操作</span>
                            </div>
                            {filteredItemRows.length === 0 ? (
                                <div className="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center text-xs text-muted-foreground">
                                    <p>
                                        {isFiltered
                                            ? "没有符合当前筛选条件的商品明细"
                                            : "暂无待核对的商品明细"}
                                    </p>
                                    {isFiltered ? (
                                        <Button
                                            id={`${prefix}-reset-filters`}
                                            type="button"
                                            size="xs"
                                            variant="outline"
                                            onClick={resetFilters}
                                        >
                                            清除筛选条件
                                        </Button>
                                    ) : null}
                                </div>
                            ) : (
                                <PackingVirtualList
                                    items={filteredItemRows}
                                    estimateRowHeight={68}
                                    getKey={(row) => row.key}
                                    renderRow={(row) => {
                                        const destSeg = toAutomationIdSegment(
                                            row.dest.key,
                                        )
                                        const lineSeg = toAutomationIdSegment(
                                            row.item.delivery_line_id,
                                        )
                                        return (
                                            <div className="grid grid-cols-[minmax(10rem,1.4fr)_minmax(6.5rem,0.8fr)_5rem_minmax(9rem,1.1fr)_4rem] items-start gap-3 px-3 py-2.5 text-body-compact transition-colors hover:bg-muted/40">
                                                <div className="min-w-0">
                                                    <p className="truncate font-medium">
                                                        {row.name}
                                                    </p>
                                                    <p className="truncate text-xs text-muted-foreground">
                                                        {row.dest.recipient ||
                                                            "待补地址"}
                                                        {row.sku
                                                            ? ` · ${row.sku}`
                                                            : ""}
                                                    </p>
                                                </div>
                                                <div className="num min-w-0 whitespace-nowrap">
                                                    {packingQuantity(
                                                        row.bal?.dispatch ??
                                                            "0",
                                                    )}{" "}
                                                    /{" "}
                                                    {packingQuantity(
                                                        row.item.quantity,
                                                    )}{" "}
                                                    {row.unit}
                                                </div>
                                                <div className="num min-w-0 whitespace-nowrap">
                                                    {row.unshipped !== "0" ? (
                                                        <BusinessStatusBadge
                                                            tone="warning"
                                                            label={`余 ${row.unshipped}`}
                                                        />
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            0
                                                        </span>
                                                    )}
                                                </div>
                                                <div className="min-w-0">
                                                    {row.assigns.length > 0 ? (
                                                        <p className="num line-clamp-2 text-xs">
                                                            {row.assigns
                                                                .map(
                                                                    (a) =>
                                                                        `包#${a.parcelNo} ×${packingQuantity(a.quantity)}`,
                                                                )
                                                                .join("、")}
                                                        </p>
                                                    ) : (
                                                        <span className="text-xs text-muted-foreground">
                                                            本次不发
                                                        </span>
                                                    )}
                                                </div>
                                                <div className="flex justify-end">
                                                    <Button
                                                        id={`${prefix}-edit-item-${destSeg}-${lineSeg}`}
                                                        type="button"
                                                        size="xs"
                                                        variant="ghost"
                                                        onClick={() =>
                                                            handleEditBack(
                                                                `fulfillment-packing-${destSeg}-${lineSeg}-quantity`,
                                                            )
                                                        }
                                                    >
                                                        回改
                                                    </Button>
                                                </div>
                                            </div>
                                        )
                                    }}
                                />
                            )}
                        </div>
                    )}
                </DialogBody>
                <DialogFooter className="flex flex-wrap items-center justify-between gap-2">
                    <LoadingButton
                        id={`${prefix}-export`}
                        type="button"
                        variant="outline"
                        size="sm"
                        loading={exporting}
                        onClick={() => void handleExport()}
                    >
                        <DownloadIcon aria-hidden="true" />
                        导出装箱单
                    </LoadingButton>
                    <div className="flex items-center gap-2">
                        <Button
                            id={`${prefix}-cancel`}
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={pending}
                            onClick={() => onOpenChange(false)}
                        >
                            返回修改
                        </Button>
                        <LoadingButton
                            id={`${prefix}-confirm`}
                            type="button"
                            size="sm"
                            loading={pending}
                            onClick={onConfirmPost}
                        >
                            {actionLabel}
                        </LoadingButton>
                    </div>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

"use client"

import { useImperativeHandle, useMemo, useRef, useState, type Ref } from "react"
import Link from "next/link"
import { useQueryClient } from "@tanstack/react-query"
import {
    ArrowUpRightIcon,
    CheckIcon,
    ClipboardPasteIcon,
    DownloadIcon,
    EllipsisIcon,
    LayersIcon,
    PlusIcon,
    ScissorsIcon,
    TriangleAlertIcon,
    Undo2Icon,
    UploadIcon,
    XIcon,
} from "lucide-react"
import {
    BusinessStatusBadge,
    CoverageRatioBar,
    OptionCombobox,
    type ValidationIssue,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import { downloadBlob } from "@/lib/download-blob"
import { compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { getDeliveryPackingDetail } from "../../api/packing"
import {
    FulfillmentAddressDialog,
    type AddressAction,
} from "../../components/forms/fulfillment-address-dialog"
import { FulfillmentPackageImport } from "../../components/forms/fulfillment-package-import"
import { FulfillmentPackageSplit } from "../../components/forms/fulfillment-package-split"
import { fulfillmentKeys } from "../../hooks/queries"
import {
    type DeliveryAddressSnapshot,
    type DeliveryDestination,
    type DeliveryPacking,
} from "../../lib/delivery-packing"
import {
    batchSplitDestinationsByItems,
    buildEffectivePacking,
    changeDispatch,
    findTemplateCompatibleDestinations,
    mergeDestinationPackages,
} from "../../lib/packing-allocation"
import { exportPackingListWorkbook } from "../../lib/packing-import"
import { buildPackingIndex } from "../../lib/packing-index"
import { lineItemTitle } from "../../lib/readable-label"
import type { FulfillmentDraft, FulfillmentOperation } from "../../types"
import {
    positiveQuantity,
    type fulfillmentBatchQuantities,
} from "./fulfillment-task-quantities"
import { PackingApplyTemplateDialog } from "./packing/packing-apply-template-dialog"
import { PackingPasteTrackingDialog } from "./packing/packing-paste-tracking-dialog"
import { PackingSplitLineDialog } from "./packing/packing-split-line-dialog"
import {
    PackingWorkbench,
    type PackingWorkbenchHandle,
} from "./packing/packing-workbench"

type ShippingDraft = Extract<
    FulfillmentDraft,
    { type: "WAREHOUSE_SHIP" | "SUPPLIER_DIRECT" }
>

export type FulfillmentPackingTableHandle = {
    reveal: (targetId?: string) => string | undefined
}

function isQuantityAtLimit(quantity: string, limit?: string): boolean {
    if (!limit) return false
    try {
        return compareDecimal(quantity, limit, 6) >= 0
    } catch {
        return false
    }
}

function destinationDispatchItems(
    packing: DeliveryPacking,
    destination: DeliveryDestination,
) {
    return (
        packing.dispatch.find((row) => row.destination_key === destination.key)
            ?.items ?? []
    )
}

export function FulfillmentPackingTable({
    id,
    operation,
    draft,
    packing,
    source,
    disabled,
    canUndo = false,
    onUndo,
    inspectorMode = false,
    dirty = false,
    fullPageHref,
    onChange,
    ref,
}: {
    id: string
    operation: FulfillmentOperation
    draft: ShippingDraft
    packing: DeliveryPacking
    source: DeliveryAddressSnapshot
    quantities?: ReturnType<typeof fulfillmentBatchQuantities>
    disabled: boolean
    issues: readonly ValidationIssue[]
    canUndo?: boolean
    onUndo?: () => void
    inspectorMode?: boolean
    dirty?: boolean
    fullPageHref?: string
    onChange: (draft: FulfillmentDraft) => void
    ref: Ref<FulfillmentPackingTableHandle>
}) {
    const queryClient = useQueryClient()
    const workbenchRef = useRef<PackingWorkbenchHandle>(null)
    const [checkedKeys, setCheckedKeys] = useState<Set<string>>(() => new Set())
    const [splittingParcelId, setSplittingParcelId] = useState<string | null>(
        null,
    )
    const [splitLineTarget, setSplitLineTarget] = useState<{
        destKey: string
        lineId: string
        totalQuantity: string
        sourceParcelId?: string
    } | null>(null)
    const [pasteTarget, setPasteTarget] = useState<{
        keys: string[]
        scopeLabel: string
    } | null>(null)
    const [activeAddressKey, setActiveAddressKey] = useState<string | null>(
        () => source.destinations[0]?.key ?? null,
    )
    const [templateSourceDestKey, setTemplateSourceDestKey] = useState<
        string | null
    >(null)
    const [importOpen, setImportOpen] = useState(false)
    const [batchActionError, setBatchActionError] = useState<string | null>(
        null,
    )
    const [addressAction, setAddressAction] = useState<AddressAction | null>(
        null,
    )
    const [lastCarrierUsed, setLastCarrierUsed] = useState<string>("")

    const itemName = (lineId: string, fallbackIndex = 0) =>
        lineItemTitle(
            operation.lines.find((line) => line.lineId === lineId)?.itemName,
            fallbackIndex,
        )
    const itemSku = (lineId: string) =>
        operation.lines.find((line) => line.lineId === lineId)?.skuCode ?? ""
    const itemUnit = (lineId: string) =>
        operation.lines.find((line) => line.lineId === lineId)?.unitName ?? ""

    const effectivePacking = useMemo(
        () =>
            buildEffectivePacking(
                packing,
                source,
                draft.legacyTrackingNeedsAllocation,
            ),
        [packing, source, draft.legacyTrackingNeedsAllocation],
    )

    const packingIndex = useMemo(
        () => buildPackingIndex(effectivePacking, source),
        [effectivePacking, source],
    )

    const parcelGlobalIndex = packingIndex.parcelGlobalIndex
    const multiAddress = source.destinations.length > 1

    const stats = useMemo(() => {
        let readyCount = 0
        let pendingAddressCount = 0
        let missingTrackingParcels = 0
        let emptyCarrierParcelCount = 0
        for (const destination of source.destinations) {
            if (destination.pending_address) {
                pendingAddressCount += 1
                continue
            }
            const summary = packingIndex.destSummary.get(destination.key)
            if (summary?.ready) readyCount += 1
            missingTrackingParcels += summary?.missingLogisticsCount ?? 0
            for (const parcel of packingIndex.parcelsByDest.get(
                destination.key,
            ) ?? []) {
                if (!parcel.carrier.trim()) emptyCarrierParcelCount += 1
            }
        }
        return {
            readyCount,
            pendingCount: source.destinations.length - readyCount,
            pendingAddressCount,
            missingTrackingParcels,
            emptyCarrierParcelCount:
                lastCarrierUsed && effectivePacking.packages.length > 1
                    ? emptyCarrierParcelCount
                    : 0,
        }
    }, [
        effectivePacking.packages.length,
        lastCarrierUsed,
        packingIndex.destSummary,
        packingIndex.parcelsByDest,
        source.destinations,
    ])

    const allShippableDestKeys = useMemo(
        () =>
            source.destinations
                .filter((dest) => !dest.pending_address)
                .map((dest) => dest.key),
        [source.destinations],
    )

    const hasSplittableMultiItemDest = useMemo(
        () =>
            source.destinations.some(
                (dest) => !dest.pending_address && dest.items.length > 1,
            ),
        [source.destinations],
    )

    const fillableDestinations = useMemo(
        () =>
            source.destinations.filter(
                (destination) =>
                    !destination.pending_address &&
                    destinationDispatchItems(packing, destination).some(
                        (item) => {
                            const limit = destination.items.find(
                                (entry) =>
                                    entry.delivery_line_id ===
                                    item.delivery_line_id,
                            )?.quantity
                            return (
                                limit &&
                                positiveQuantity(limit) &&
                                !isQuantityAtLimit(item.quantity, limit)
                            )
                        },
                    ),
            ),
        [packing, source.destinations],
    )

    const workbenchActiveDestKey =
        source.destinations.find((dest) => dest.key === activeAddressKey)
            ?.key ??
        source.destinations[0]?.key ??
        null

    const compatibleDestinationsByDest = useMemo(() => {
        const map = new Map<string, DeliveryDestination[]>()
        if (!multiAddress || inspectorMode) return map
        const keys = new Set<string>()
        if (workbenchActiveDestKey) keys.add(workbenchActiveDestKey)
        if (templateSourceDestKey) keys.add(templateSourceDestKey)
        for (const key of keys) {
            map.set(
                key,
                findTemplateCompatibleDestinations(
                    effectivePacking,
                    source,
                    key,
                ),
            )
        }
        return map
    }, [
        effectivePacking,
        inspectorMode,
        multiAddress,
        source,
        templateSourceDestKey,
        workbenchActiveDestKey,
    ])

    function applyPacking(nextPacking: DeliveryPacking) {
        onChange({ ...draft, packing: nextPacking })
    }

    function withMaterializedDestinations(
        destKeys: readonly string[],
        basePacking: DeliveryPacking = packing,
    ): DeliveryPacking {
        const keySet = new Set(destKeys)
        const existingDestKeys = new Set(
            basePacking.packages.map((row) => row.destination_key),
        )
        const extras = effectivePacking.packages.filter(
            (row) =>
                keySet.has(row.destination_key) &&
                !existingDestKeys.has(row.destination_key),
        )
        if (!extras.length) return basePacking
        return {
            ...basePacking,
            packages: [...basePacking.packages, ...extras],
        }
    }

    function applyBatchCarrier(keys: readonly string[], carrier: string) {
        if (!carrier.trim() || !keys.length) return
        const targetKeySet = new Set(keys)
        const materialized = withMaterializedDestinations(keys)
        setLastCarrierUsed(carrier)
        applyPacking({
            ...materialized,
            packages: materialized.packages.map((parcel) =>
                targetKeySet.has(parcel.destination_key)
                    ? { ...parcel, carrier }
                    : parcel,
            ),
        })
    }

    function applyCarrierToEmptyParcels(carrier: string) {
        if (!carrier.trim()) return
        const targetKeys = source.destinations
            .filter(
                (dest) =>
                    !dest.pending_address &&
                    (packingIndex.parcelsByDest.get(dest.key) ?? []).some(
                        (parcel) => !parcel.carrier.trim(),
                    ),
            )
            .map((dest) => dest.key)
        if (!targetKeys.length) return
        const materialized = withMaterializedDestinations(targetKeys)
        setLastCarrierUsed(carrier)
        applyPacking({
            ...materialized,
            packages: materialized.packages.map((parcel) =>
                !parcel.carrier.trim() ? { ...parcel, carrier } : parcel,
            ),
        })
    }

    function applyQuantitiesForDestinations(
        targetDestinations: readonly DeliveryDestination[],
        mode: "fill" | "clear",
    ) {
        let next = packing
        for (const destination of targetDestinations) {
            if (destination.pending_address) continue
            const currentItems = destinationDispatchItems(next, destination)
            for (const item of currentItems) {
                const limit =
                    destination.items.find(
                        (entry) =>
                            entry.delivery_line_id === item.delivery_line_id,
                    )?.quantity ?? "0"
                const targetQty = mode === "fill" ? limit : "0"
                if (
                    mode === "fill" &&
                    (!positiveQuantity(limit) ||
                        isQuantityAtLimit(item.quantity, limit))
                ) {
                    continue
                }
                next = changeDispatch(
                    next,
                    destination.key,
                    item.delivery_line_id,
                    targetQty,
                )
            }
        }
        if (next !== packing) applyPacking(next)
    }

    function applyBatchMerge(dests: readonly DeliveryDestination[]) {
        const targets = dests.filter(
            (dest) => !dest.pending_address && dest.items.length > 1,
        )
        if (!targets.length) return
        setBatchActionError(null)
        let addressLabel = ""
        try {
            let next = withMaterializedDestinations(targets.map((d) => d.key))
            for (const dest of targets) {
                addressLabel = [dest.recipient, dest.address]
                    .filter(Boolean)
                    .join(" · ")
                next = mergeDestinationPackages(next, dest.key)
            }
            applyPacking(next)
        } catch (error) {
            const message =
                error instanceof Error ? error.message : "批量合并包裹失败"
            setBatchActionError(
                addressLabel ? `「${addressLabel}」${message}` : message,
            )
        }
    }

    function applyBatchSplitByItems(dests: readonly DeliveryDestination[]) {
        const targets = dests.filter(
            (dest) => !dest.pending_address && dest.items.length > 1,
        )
        if (!targets.length) return
        setBatchActionError(null)
        try {
            const targetKeys = targets.map((d) => d.key)
            const materialized = withMaterializedDestinations(targetKeys)
            applyPacking(
                batchSplitDestinationsByItems(materialized, targetKeys),
            )
        } catch (error) {
            setBatchActionError(
                error instanceof Error ? error.message : "批量按商品分开发失败",
            )
        }
    }

    useImperativeHandle(ref, () => ({
        reveal(targetId) {
            const resolveTargetDest = () => {
                if (!targetId) {
                    return (
                        source.destinations.find(
                            (dest) =>
                                !packingIndex.destSummary.get(dest.key)?.ready,
                        ) ?? source.destinations[0]
                    )
                }
                const byParcel = effectivePacking.packages.find((parcel) =>
                    targetId.startsWith(
                        `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-`,
                    ),
                )
                if (byParcel) {
                    return source.destinations.find(
                        (dest) => dest.key === byParcel.destination_key,
                    )
                }
                return source.destinations.find(
                    (dest) =>
                        targetId.startsWith(
                            `fulfillment-packing-address-${toAutomationIdSegment(dest.key)}-`,
                        ) ||
                        dest.items.some(
                            (item) =>
                                targetId ===
                                `fulfillment-packing-${toAutomationIdSegment(dest.key)}-${toAutomationIdSegment(item.delivery_line_id)}-quantity`,
                        ),
                )
            }

            const targetDest = resolveTargetDest() ?? source.destinations[0]
            if (!targetDest) return undefined

            setActiveAddressKey(targetDest.key)
            workbenchRef.current?.revealTarget(targetDest.key, targetId)

            const destSeg = toAutomationIdSegment(targetDest.key)
            if (
                targetId &&
                targetId !== `fulfillment-packing-address-${destSeg}-logistics`
            ) {
                if (
                    targetId.startsWith("fulfillment-packing-package-") &&
                    targetId.endsWith("-edit-items")
                ) {
                    const matched = (
                        packingIndex.parcelsByDest.get(targetDest.key) ?? []
                    ).find(
                        (parcel) =>
                            targetId ===
                            `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-edit-items`,
                    )
                    const firstItem = matched?.items[0] ?? targetDest.items[0]
                    if (matched && firstItem) {
                        return `fulfillment-packing-package-${toAutomationIdSegment(matched.id)}-item-${toAutomationIdSegment(firstItem.delivery_line_id)}-quantity`
                    }
                }
                return targetId
            }

            const parcel =
                (packingIndex.parcelsByDest.get(targetDest.key) ?? []).find(
                    (row) => !row.carrier.trim() || !row.tracking_no.trim(),
                ) ?? (packingIndex.parcelsByDest.get(targetDest.key) ?? [])[0]
            if (parcel) {
                const parcelSeg = toAutomationIdSegment(parcel.id)
                return !parcel.carrier.trim()
                    ? `fulfillment-packing-package-${parcelSeg}-carrier`
                    : `fulfillment-packing-package-${parcelSeg}-tracking`
            }
            const firstItem = targetDest.items[0]
            return firstItem
                ? `fulfillment-packing-${destSeg}-${toAutomationIdSegment(firstItem.delivery_line_id)}-quantity`
                : undefined
        },
    }))

    const reloadAddresses = async () => {
        const fresh = await queryClient.fetchQuery({
            queryKey: fulfillmentKeys.packing(operation.operationId),
            queryFn: () => getDeliveryPackingDetail(operation.operationId),
            staleTime: 0,
        })
        onChange(fresh.operation.draft)
    }

    async function handleExportPackingList() {
        const blob = await exportPackingListWorkbook({
            operationId: operation.operationId,
            source,
            packing: effectivePacking,
            itemName: (lineId) => itemName(lineId),
            itemSku,
            unit: itemUnit,
        })
        downloadBlob(blob, "履约装箱单.xlsx", {
            linkId: `${id}-export-packing-list-link`,
            revokeDelayMs: 1000,
        })
    }

    const checkedDestinations = multiAddress
        ? source.destinations.filter((dest) => checkedKeys.has(dest.key))
        : []
    const checkedCount = checkedDestinations.length

    const splittingParcel = splittingParcelId
        ? effectivePacking.packages.find(
              (parcel) => parcel.id === splittingParcelId,
          )
        : undefined
    const splittingParcelNo = splittingParcel
        ? (parcelGlobalIndex.get(splittingParcel.id) ?? 1)
        : 1

    if (inspectorMode) {
        return (
            <section
                id="fulfillment-packing-form"
                tabIndex={-1}
                aria-label="装箱进度速览"
                className="space-y-3 rounded-lg border border-border/60 bg-surface-sunken/35 p-3.5 outline-none"
            >
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="space-y-0.5">
                        <p className="text-body-compact font-semibold text-foreground">
                            按地址分箱与单号登记
                        </p>
                        <p className="num text-xs text-muted-foreground">
                            共 {source.destinations.length} 个地址 ·{" "}
                            {effectivePacking.packages.length} 个包裹 · 就绪{" "}
                            {stats.readyCount}/{source.destinations.length}
                            {stats.missingTrackingParcels > 0
                                ? ` · 待填单号 ${stats.missingTrackingParcels} 包`
                                : ""}
                        </p>
                    </div>
                    {fullPageHref ? (
                        <Button
                            id="fulfillment-packing-open-full"
                            size="sm"
                            variant="outline"
                            render={<Link href={fullPageHref} />}
                        >
                            打开完整装箱工作台
                            <ArrowUpRightIcon
                                aria-hidden="true"
                                data-icon="inline-end"
                            />
                        </Button>
                    ) : null}
                </div>
                <div className="divide-y divide-border/60 rounded-md border border-border/60 bg-card">
                    {source.destinations.slice(0, 4).map((dest) => {
                        const summary = packingIndex.destSummary.get(dest.key)
                        return (
                            <div
                                key={dest.key}
                                className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                            >
                                <div className="min-w-0">
                                    <p className="truncate font-medium text-foreground">
                                        {dest.recipient || "待补收货地址"}
                                        <span className="num ml-1.5 font-normal text-muted-foreground">
                                            {dest.items.length} 种商品 ·{" "}
                                            {summary?.parcelCount ?? 0} 包
                                        </span>
                                    </p>
                                    <p className="truncate text-tiny text-muted-foreground">
                                        {dest.address || "暂无收货地址"}
                                    </p>
                                </div>
                                <BusinessStatusBadge
                                    tone={
                                        summary?.ready
                                            ? "success"
                                            : dest.pending_address
                                              ? "warning"
                                              : "neutral"
                                    }
                                    label={
                                        summary?.ready
                                            ? "已就绪"
                                            : dest.pending_address
                                              ? "待补地址"
                                              : "待完善"
                                    }
                                />
                            </div>
                        )
                    })}
                    {source.destinations.length > 4 ? (
                        <p className="num px-3 py-2 text-tiny text-muted-foreground">
                            其余 {source.destinations.length - 4}{" "}
                            个地址请在完整装箱工作台处理
                        </p>
                    ) : null}
                </div>
            </section>
        )
    }

    return (
        <section
            id="fulfillment-packing-form"
            tabIndex={-1}
            className="@container/packing-table flex min-h-0 min-w-0 flex-1 flex-col gap-0 outline-none"
            aria-label="按地址登记发货包裹"
        >
            {draft.legacyTrackingNeedsAllocation ? (
                <div className="flex shrink-0 flex-wrap items-baseline gap-x-4 gap-y-1 border-b border-border/60 bg-surface-sunken px-3 py-2 text-xs">
                    <p>
                        原物流记录尚未关联收货地址，请核对后录入对应包裹。保存后以地址包裹为准。
                    </p>
                    <p className="num text-muted-foreground">
                        {(draft.trackingEntries ?? [])
                            .map(
                                (entry) =>
                                    `${entry.carrier ?? ""} ${entry.trackingNo}`,
                            )
                            .join(" · ")}
                    </p>
                </div>
            ) : null}

            {/* 区域 2：工作台全局操作条（44px 独立通栏，勾选地址时原地变形为跨地址批处理栏） */}
            <div
                className={cn(
                    "flex min-h-11 shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 transition-colors",
                    checkedCount > 0
                        ? "border-info-border/70 bg-info-soft/50"
                        : "border-border/60 bg-surface-sunken/35",
                )}
            >
                {checkedCount > 0 ? (
                    <>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已选 {checkedCount} 个地址
                            </span>
                            {checkedCount < source.destinations.length ? (
                                <Button
                                    id={`${id}-check-all`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() => {
                                        const visibleKeys =
                                            workbenchRef.current?.getVisibleDestKeys() ??
                                            source.destinations.map(
                                                (d) => d.key,
                                            )
                                        setCheckedKeys(new Set(visibleKeys))
                                    }}
                                >
                                    全选当前筛选
                                </Button>
                            ) : null}
                            <Button
                                id={`${id}-uncheck`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                onClick={() => setCheckedKeys(new Set())}
                            >
                                取消勾选
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5">
                            <OptionCombobox
                                id={`${id}-batch-carrier`}
                                size="sm"
                                options={CARRIER_OPTIONS}
                                value={null}
                                disabled={disabled}
                                allowClear={false}
                                placeholder="批量设物流"
                                aria-label="为已勾选地址批量设置物流公司"
                                className="w-36"
                                onValueChange={(carrier) => {
                                    if (carrier) {
                                        applyBatchCarrier(
                                            checkedDestinations.map(
                                                (dest) => dest.key,
                                            ),
                                            carrier,
                                        )
                                    }
                                }}
                            />
                            <Button
                                id={`${id}-paste-checked`}
                                type="button"
                                size="xs"
                                variant="outline"
                                disabled={disabled}
                                onClick={() => {
                                    const keys = checkedDestinations
                                        .filter((d) => !d.pending_address)
                                        .map((d) => d.key)
                                    setPasteTarget({
                                        keys,
                                        scopeLabel: `已选的 ${keys.length} 个地址`,
                                    })
                                }}
                            >
                                <ClipboardPasteIcon aria-hidden="true" />
                                批量粘贴单号
                            </Button>
                            <Button
                                id={`${id}-merge-checked`}
                                type="button"
                                size="xs"
                                variant="outline"
                                disabled={
                                    disabled ||
                                    !checkedDestinations.some(
                                        (d) =>
                                            !d.pending_address &&
                                            d.items.length > 1,
                                    )
                                }
                                onClick={() =>
                                    applyBatchMerge(checkedDestinations)
                                }
                            >
                                <LayersIcon aria-hidden="true" />
                                合发 1 包
                            </Button>
                            <Button
                                id={`${id}-split-checked`}
                                type="button"
                                size="xs"
                                variant="outline"
                                disabled={
                                    disabled ||
                                    !checkedDestinations.some(
                                        (d) =>
                                            !d.pending_address &&
                                            d.items.length > 1,
                                    )
                                }
                                onClick={() =>
                                    applyBatchSplitByItems(checkedDestinations)
                                }
                            >
                                <ScissorsIcon aria-hidden="true" />
                                按品分开
                            </Button>
                            <Button
                                id={`${id}-fill-checked`}
                                type="button"
                                size="xs"
                                variant="secondary"
                                disabled={disabled}
                                onClick={() =>
                                    applyQuantitiesForDestinations(
                                        checkedDestinations,
                                        "fill",
                                    )
                                }
                            >
                                填余量
                            </Button>
                            <Button
                                id={`${id}-clear-checked`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                disabled={disabled}
                                onClick={() =>
                                    applyQuantitiesForDestinations(
                                        checkedDestinations,
                                        "clear",
                                    )
                                }
                            >
                                设 0 不发
                            </Button>
                        </div>
                    </>
                ) : (
                    <>
                        <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1 text-xs">
                            <span className="num text-muted-foreground">
                                已就绪{" "}
                                <strong className="font-medium text-foreground">
                                    {stats.readyCount} /{" "}
                                    {source.destinations.length}
                                </strong>{" "}
                                地址
                            </span>
                            <CoverageRatioBar
                                full={stats.readyCount}
                                uncovered={stats.pendingCount}
                                labels={{
                                    full: "已就绪",
                                    uncovered: "待完善",
                                }}
                                showLegend={false}
                                height="sm"
                                ariaLabel="地址物流就绪进度"
                                className="w-20"
                            />
                            <span
                                aria-hidden="true"
                                className="select-none text-muted-foreground/40"
                            >
                                ·
                            </span>
                            {stats.missingTrackingParcels > 0 ? (
                                <span className="num text-warning-soft-foreground">
                                    {stats.missingTrackingParcels}{" "}
                                    个包裹待填单号
                                </span>
                            ) : effectivePacking.packages.length > 0 ? (
                                <span className="inline-flex items-center gap-1 text-success">
                                    <CheckIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                    单号已齐
                                </span>
                            ) : (
                                <span className="text-muted-foreground">
                                    待建包裹
                                </span>
                            )}
                            {stats.pendingAddressCount > 0 ? (
                                <BusinessStatusBadge
                                    tone="warning"
                                    label={`待补地址 ${stats.pendingAddressCount}`}
                                />
                            ) : null}
                        </div>

                        <div className="flex flex-wrap items-center gap-1.5">
                            {stats.emptyCarrierParcelCount > 0 ? (
                                <Button
                                    id={`${id}-sync-carrier`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className="text-primary hover:text-primary"
                                    disabled={disabled}
                                    onClick={() =>
                                        applyCarrierToEmptyParcels(
                                            lastCarrierUsed,
                                        )
                                    }
                                >
                                    其余{" "}
                                    <span className="num">
                                        {stats.emptyCarrierParcelCount}
                                    </span>{" "}
                                    包同用「{lastCarrierUsed}」
                                </Button>
                            ) : null}
                            <Button
                                id={`${id}-paste-tracking`}
                                type="button"
                                size="xs"
                                variant="outline"
                                disabled={
                                    disabled ||
                                    allShippableDestKeys.length === 0
                                }
                                onClick={() =>
                                    setPasteTarget({
                                        keys: allShippableDestKeys,
                                        scopeLabel: multiAddress
                                            ? `全部 ${allShippableDestKeys.length} 个地址`
                                            : source.destinations[0]
                                                  ?.recipient || "当前地址",
                                    })
                                }
                            >
                                <ClipboardPasteIcon aria-hidden="true" />
                                批量粘贴单号
                            </Button>
                            {allShippableDestKeys.length > 0 &&
                            effectivePacking.packages.length > 0 ? (
                                <OptionCombobox
                                    id={`${id}-global-carrier`}
                                    size="sm"
                                    options={CARRIER_OPTIONS}
                                    value={null}
                                    disabled={disabled}
                                    allowClear={false}
                                    placeholder="全局设物流"
                                    aria-label="为全单所有包裹设置统一物流公司"
                                    className="w-32"
                                    onValueChange={(carrier) => {
                                        if (carrier) {
                                            applyBatchCarrier(
                                                allShippableDestKeys,
                                                carrier,
                                            )
                                        }
                                    }}
                                />
                            ) : null}
                            <DropdownMenu>
                                <DropdownMenuTrigger
                                    id={`${id}-more-tools`}
                                    render={
                                        <Button
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                        />
                                    }
                                >
                                    <EllipsisIcon aria-hidden="true" />
                                    更多
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="end">
                                    {canUndo && onUndo ? (
                                        <DropdownMenuItem
                                            id={`${id}-undo`}
                                            disabled={disabled}
                                            onClick={onUndo}
                                        >
                                            <Undo2Icon aria-hidden="true" />
                                            撤销上一步
                                        </DropdownMenuItem>
                                    ) : null}
                                    {multiAddress &&
                                    hasSplittableMultiItemDest ? (
                                        <>
                                            <DropdownMenuItem
                                                id={`${id}-merge-all`}
                                                disabled={disabled}
                                                onClick={() =>
                                                    applyBatchMerge(
                                                        source.destinations,
                                                    )
                                                }
                                            >
                                                <LayersIcon aria-hidden="true" />
                                                全部地址合发为 1 包
                                            </DropdownMenuItem>
                                            <DropdownMenuItem
                                                id={`${id}-split-all`}
                                                disabled={disabled}
                                                onClick={() =>
                                                    applyBatchSplitByItems(
                                                        source.destinations,
                                                    )
                                                }
                                            >
                                                <ScissorsIcon aria-hidden="true" />
                                                全部地址按商品分开发
                                            </DropdownMenuItem>
                                        </>
                                    ) : null}
                                    {fillableDestinations.length > 0 ? (
                                        <DropdownMenuItem
                                            id={`${id}-fill-all`}
                                            disabled={disabled}
                                            onClick={() =>
                                                applyQuantitiesForDestinations(
                                                    fillableDestinations,
                                                    "fill",
                                                )
                                            }
                                        >
                                            <CheckIcon aria-hidden="true" />
                                            全部填入应发余量
                                        </DropdownMenuItem>
                                    ) : null}
                                    {(canUndo && onUndo) ||
                                    (multiAddress &&
                                        hasSplittableMultiItemDest) ||
                                    fillableDestinations.length > 0 ? (
                                        <DropdownMenuSeparator />
                                    ) : null}
                                    <DropdownMenuItem
                                        id="fulfillment-packing-add-address"
                                        disabled={disabled}
                                        onClick={() =>
                                            setAddressAction({ mode: "add" })
                                        }
                                    >
                                        <PlusIcon aria-hidden="true" />
                                        新增收货地址
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        id="fulfillment-packing-import-open"
                                        disabled={disabled}
                                        onClick={() => setImportOpen(true)}
                                    >
                                        <UploadIcon aria-hidden="true" />
                                        Excel 批量覆盖包裹
                                    </DropdownMenuItem>
                                    {effectivePacking.packages.length > 0 ? (
                                        <DropdownMenuItem
                                            id={`${id}-export-packing-list`}
                                            onClick={() =>
                                                void handleExportPackingList()
                                            }
                                        >
                                            <DownloadIcon aria-hidden="true" />
                                            导出装箱单
                                        </DropdownMenuItem>
                                    ) : null}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        </div>
                    </>
                )}
            </div>

            {batchActionError ? (
                <div
                    id={`${id}-batch-error`}
                    role="alert"
                    className="flex shrink-0 items-center justify-between gap-2 border-b border-destructive/40 bg-destructive-soft/50 px-3 py-2 text-xs text-destructive-soft-foreground"
                >
                    <div className="flex min-w-0 items-center gap-1.5">
                        <TriangleAlertIcon
                            aria-hidden="true"
                            className="size-3.5 shrink-0"
                        />
                        <span className="wrap-anywhere">
                            {batchActionError}
                        </span>
                    </div>
                    <Button
                        id={`${id}-batch-error-dismiss`}
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label="关闭错误提示"
                        onClick={() => setBatchActionError(null)}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
            ) : null}

            <PackingWorkbench
                ref={workbenchRef}
                idPrefix={id}
                source={source}
                packing={packing}
                effectivePacking={effectivePacking}
                index={packingIndex}
                activeAddressKey={activeAddressKey}
                checkedDestKeys={multiAddress ? checkedKeys : undefined}
                lastCarrierUsed={lastCarrierUsed}
                disabled={disabled}
                inspectorMode={inspectorMode}
                compatibleTemplateCount={
                    workbenchActiveDestKey
                        ? (compatibleDestinationsByDest.get(
                              workbenchActiveDestKey,
                          )?.length ?? 0)
                        : 0
                }
                itemName={itemName}
                itemSku={itemSku}
                itemUnit={itemUnit}
                onSelectAddress={setActiveAddressKey}
                onCheckedDestKeysChange={
                    multiAddress ? setCheckedKeys : undefined
                }
                onCommitPacking={applyPacking}
                onSetLastCarrierUsed={setLastCarrierUsed}
                onOpenAddressAction={setAddressAction}
                onOpenSplitLine={(destKey, lineId, totalQty, sourceParcelId) =>
                    setSplitLineTarget({
                        destKey,
                        lineId,
                        totalQuantity: totalQty,
                        sourceParcelId,
                    })
                }
                onOpenSplitParcel={(parcelId) => setSplittingParcelId(parcelId)}
                onOpenPasteTracking={(destKey) => {
                    const dest = source.destinations.find(
                        (d) => d.key === destKey,
                    )
                    setPasteTarget({
                        keys: [destKey],
                        scopeLabel: dest?.recipient || "当前地址",
                    })
                }}
                onOpenApplyTemplate={(destKey) =>
                    setTemplateSourceDestKey(destKey)
                }
            />

            <FulfillmentPackageImport
                operationId={operation.operationId}
                source={source}
                packing={packing}
                itemName={(lineId) => itemName(lineId)}
                unit={itemUnit}
                disabled={disabled}
                hideTrigger
                open={importOpen}
                onOpenChange={setImportOpen}
                onApply={(next) => {
                    setSplittingParcelId(null)
                    applyPacking(next)
                }}
            />

            {addressAction ? (
                <FulfillmentAddressDialog
                    key={`${addressAction.mode}-${addressAction.mode === "add" ? "new" : addressAction.destination.key}`}
                    operationId={operation.operationId}
                    action={addressAction}
                    hasUnsavedChanges={dirty}
                    onSaved={reloadAddresses}
                    onClose={() => setAddressAction(null)}
                />
            ) : null}

            {splittingParcel ? (
                <FulfillmentPackageSplit
                    key={splittingParcel.id}
                    packing={withMaterializedDestinations([
                        splittingParcel.destination_key,
                    ])}
                    parcel={splittingParcel}
                    label={`包裹 ${splittingParcelNo}`}
                    itemName={(lineId) => itemName(lineId)}
                    unit={itemUnit}
                    destinationParcels={
                        packingIndex.parcelsByDest.get(
                            splittingParcel.destination_key,
                        ) ?? []
                    }
                    parcelNumbers={parcelGlobalIndex}
                    disabled={disabled}
                    onApply={applyPacking}
                    onClose={() => setSplittingParcelId(null)}
                />
            ) : null}

            {splitLineTarget ? (
                <PackingSplitLineDialog
                    key={`${splitLineTarget.destKey}:${splitLineTarget.lineId}`}
                    packing={withMaterializedDestinations([
                        splitLineTarget.destKey,
                    ])}
                    destKey={splitLineTarget.destKey}
                    lineId={splitLineTarget.lineId}
                    itemName={itemName(splitLineTarget.lineId)}
                    unit={itemUnit(splitLineTarget.lineId)}
                    totalQuantity={splitLineTarget.totalQuantity}
                    sourceParcelId={splitLineTarget.sourceParcelId}
                    defaultCarrier={lastCarrierUsed}
                    disabled={disabled}
                    onApply={applyPacking}
                    onClose={() => setSplitLineTarget(null)}
                />
            ) : null}

            {pasteTarget ? (
                <PackingPasteTrackingDialog
                    packing={withMaterializedDestinations(pasteTarget.keys)}
                    source={source}
                    targetDestKeys={pasteTarget.keys}
                    parcelNumbers={parcelGlobalIndex}
                    scopeLabel={pasteTarget.scopeLabel}
                    disabled={disabled}
                    onApply={applyPacking}
                    onClose={() => setPasteTarget(null)}
                />
            ) : null}

            {templateSourceDestKey ? (
                <PackingApplyTemplateDialog
                    key={templateSourceDestKey}
                    packing={withMaterializedDestinations([
                        templateSourceDestKey,
                    ])}
                    source={source}
                    templateDestKey={templateSourceDestKey}
                    compatibleDestinations={
                        compatibleDestinationsByDest.get(
                            templateSourceDestKey,
                        ) ?? []
                    }
                    itemName={(lineId) => itemName(lineId)}
                    unit={itemUnit}
                    disabled={disabled}
                    onApply={(next) => {
                        setSplittingParcelId(null)
                        applyPacking(next)
                    }}
                    onClose={() => setTemplateSourceDestKey(null)}
                />
            ) : null}
        </section>
    )
}

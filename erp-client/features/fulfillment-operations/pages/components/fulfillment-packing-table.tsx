"use client"

import {
    useEffect,
    useImperativeHandle,
    useMemo,
    useRef,
    useState,
    type Ref,
} from "react"
import Link from "next/link"
import { useQueryClient } from "@tanstack/react-query"
import {
    ArrowUpRightIcon,
    ChevronDownIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    ClipboardPasteIcon,
    CopyIcon,
    DownloadIcon,
    EllipsisIcon,
    LayoutGridIcon,
    LayersIcon,
    ListIcon,
    MapPinIcon,
    Maximize2Icon,
    PencilIcon,
    PlusIcon,
    ScissorsIcon,
    SearchIcon,
    Trash2Icon,
    TriangleAlertIcon,
    Undo2Icon,
    XIcon,
} from "lucide-react"
import {
    BusinessStatusBadge,
    OptionCombobox,
    type ValidationIssue,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import { downloadBlob } from "@/lib/download-blob"
import { compactFixed, compareDecimal } from "@/lib/fixed-decimal"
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
    MAX_PACKING_ITEM_LINKS,
    MAX_PACKING_PACKAGES,
    packingSum,
    unpackedItems,
    type DeliveryAddressSnapshot,
    type DeliveryDestination,
    type DeliveryPackage,
    type DeliveryPacking,
} from "../../lib/delivery-packing"
import {
    automaticPackage,
    batchSplitDestinationsByItems,
    changeDispatch,
    changePackageItem,
    defaultDestinationPackages,
    dispatchItems,
    findTemplateCompatibleDestinations,
    guessCarrierFromTrackingNo,
    isMergedDestination,
    isPerItemDestination,
    mergeDestinationPackages,
    mergeSelectedPackages,
    normalizePackingQuantity,
    packingQuantity,
    shouldDefaultMergedForSnapshot,
    splitDestinationByItems,
} from "../../lib/packing-allocation"
import { exportPackingListWorkbook } from "../../lib/packing-import"
import { buildPackingIndex, packingLineKey } from "../../lib/packing-index"
import { lineItemTitle } from "../../lib/readable-label"
import type { FulfillmentDraft, FulfillmentOperation } from "../../types"
import { isPendingEntryIssue } from "./fulfillment-task-overview"
import {
    positiveQuantity,
    type fulfillmentBatchQuantities,
} from "./fulfillment-task-quantities"
import { PackingApplyTemplateDialog } from "./packing/packing-apply-template-dialog"
import { PackingPasteTrackingDialog } from "./packing/packing-paste-tracking-dialog"
import { PackingSplitLineDialog } from "./packing/packing-split-line-dialog"
import { PackingWorkbench } from "./packing/packing-workbench"

type ShippingDraft = Extract<
    FulfillmentDraft,
    { type: "WAREHOUSE_SHIP" | "SUPPLIER_DIRECT" }
>

const PAGE_SIZE = 20
const inlineInputClassName =
    "num min-w-0 border-input/85 bg-surface-control px-2 text-right shadow-none hover:border-primary/55 focus-visible:border-primary"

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

function buildEffectivePacking(
    packing: DeliveryPacking,
    source: DeliveryAddressSnapshot,
    legacyTrackingNeedsAllocation?: boolean,
): DeliveryPacking {
    if (
        packing.source_version !== source.source_version ||
        legacyTrackingNeedsAllocation
    ) {
        return packing
    }
    const preferMerged = shouldDefaultMergedForSnapshot(source)
    const extraPackages: DeliveryPackage[] = []
    for (const destination of source.destinations) {
        if (destination.pending_address) continue
        if (destination.items.length > 8) continue
        if (
            packing.packages.some(
                (row) => row.destination_key === destination.key,
            )
        ) {
            continue
        }
        const budget =
            MAX_PACKING_PACKAGES -
            (packing.packages.length + extraPackages.length)
        if (budget <= 0) break
        try {
            extraPackages.push(
                ...defaultDestinationPackages(
                    packing,
                    destination.key,
                    budget,
                    {
                        preferMerged,
                    },
                ),
            )
        } catch {
            // 数量未填妥时不自动生成虚拟包裹
        }
    }
    if (!extraPackages.length) return packing
    return {
        ...packing,
        packages: [...packing.packages, ...extraPackages],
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
    quantities,
    disabled,
    issues,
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
    const [checkedKeys, setCheckedKeys] = useState<Set<string>>(() => new Set())
    const [filter, setFilter] = useState<"all" | "pending" | "ready">("all")
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(0)
    const [editingParcels, setEditingParcels] = useState<Set<string>>(
        () => new Set(),
    )
    const [splittingParcelId, setSplittingParcelId] = useState<string | null>(
        null,
    )
    const [splitLineTarget, setSplitLineTarget] = useState<{
        destKey: string
        lineId: string
        totalQuantity: string
        sourceParcelId?: string
    } | null>(null)
    const [pasteTargetKeys, setPasteTargetKeys] = useState<string[] | null>(
        null,
    )
    const [viewMode, setViewMode] = useState<"auto" | "table" | "workbench">(
        "auto",
    )
    const [activeAddressKey, setActiveAddressKey] = useState<string | null>(
        () => source.destinations[0]?.key ?? null,
    )
    const [precisionOpen, setPrecisionOpen] = useState(false)
    const [focusedWorkbenchDestKey, setFocusedWorkbenchDestKey] = useState<
        string | null
    >(null)
    const [templateSourceDestKey, setTemplateSourceDestKey] = useState<
        string | null
    >(null)
    const [allExpanded, setAllExpanded] = useState<boolean | null>(null)
    const [toggledDestKeys, setToggledDestKeys] = useState<Set<string>>(
        () => new Set(),
    )
    const [batchActionError, setBatchActionError] = useState<string | null>(
        null,
    )
    const [addressAction, setAddressAction] = useState<AddressAction | null>(
        null,
    )
    const [lastCarrierUsed, setLastCarrierUsed] = useState<string>("")
    const pendingFocusIdRef = useRef<string | null>(null)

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

    const destinationStates = useMemo(
        () =>
            new Map(
                source.destinations.map((destination) => {
                    const summary = packingIndex.destSummary.get(
                        destination.key,
                    )
                    return [
                        destination.key,
                        {
                            ready: summary?.ready ?? false,
                            skipped: summary?.skipped ?? false,
                        },
                    ]
                }),
            ),
        [packingIndex.destSummary, source.destinations],
    )

    const multiAddress = source.destinations.length > 1
    const compactByDefault = useMemo(
        () => shouldDefaultMergedForSnapshot(source),
        [source],
    )
    const isBulkCollapsed =
        allExpanded === null ? compactByDefault : !allExpanded
    const isDestinationCollapsed = (destination: DeliveryDestination) =>
        multiAddress &&
        destination.items.length > 1 &&
        isBulkCollapsed !== toggledDestKeys.has(destination.key)
    const toggleDestinationCollapsed = (destKey: string) => {
        setToggledDestKeys((current) => {
            const next = new Set(current)
            if (next.has(destKey)) next.delete(destKey)
            else next.add(destKey)
            return next
        })
    }
    const ensureDestinationExpanded = (destKey: string) => {
        const dest = source.destinations.find((d) => d.key === destKey)
        if (!dest || !isDestinationCollapsed(dest)) return
        setToggledDestKeys((current) => {
            const next = new Set(current)
            if (isBulkCollapsed) next.add(destKey)
            else next.delete(destKey)
            return next
        })
    }

    const hasLargeDestination = useMemo(
        () => source.destinations.some((dest) => dest.items.length > 8),
        [source.destinations],
    )
    const canSwitchToWorkbench = useMemo(
        () =>
            source.destinations.some((dest) => dest.items.length > 1) ||
            packingIndex.hasMixedAllocation,
        [packingIndex.hasMixedAllocation, source.destinations],
    )
    const resolvedView: "table" | "workbench" =
        viewMode === "auto"
            ? multiAddress
                ? hasLargeDestination
                    ? "workbench"
                    : "table"
                : hasLargeDestination || packingIndex.hasMixedAllocation
                  ? "workbench"
                  : "table"
            : viewMode

    const alertIssues = useMemo(
        () => issues.filter((issue) => !isPendingEntryIssue(issue)),
        [issues],
    )
    const messagesByTarget = useMemo(() => {
        const map = new Map<string, string[]>()
        for (const { targetId, message } of alertIssues) {
            if (!targetId) continue
            const list = map.get(targetId) ?? []
            list.push(message)
            map.set(targetId, list)
        }
        return map
    }, [alertIssues])

    const allIssueTargets = useMemo(() => {
        const set = new Set<string>()
        for (const { targetId } of issues) {
            if (targetId) set.add(targetId)
        }
        return set
    }, [issues])

    const addressAlertMessages = useMemo(() => {
        const map = new Map<string, string[]>()
        const destKeyBySeg = new Map<string, string>()
        const destKeyByLineTarget = new Map<string, string>()
        for (const destination of source.destinations) {
            const destSeg = toAutomationIdSegment(destination.key)
            destKeyBySeg.set(destSeg, destination.key)
            for (const item of destination.items) {
                destKeyByLineTarget.set(
                    `fulfillment-packing-${destSeg}-${toAutomationIdSegment(item.delivery_line_id)}-quantity`,
                    destination.key,
                )
            }
        }
        const destKeyByParcelSeg = new Map<string, string>()
        for (const parcel of effectivePacking.packages) {
            destKeyByParcelSeg.set(
                toAutomationIdSegment(parcel.id),
                parcel.destination_key,
            )
        }

        const resolveDestKey = (targetId: string): string | undefined => {
            const byLine = destKeyByLineTarget.get(targetId)
            if (byLine) return byLine

            if (targetId.startsWith("fulfillment-packing-package-")) {
                const rest = targetId.slice(
                    "fulfillment-packing-package-".length,
                )
                const itemIdx = rest.indexOf("-item-")
                if (itemIdx > 0) {
                    const matched = destKeyByParcelSeg.get(
                        rest.slice(0, itemIdx),
                    )
                    if (matched) return matched
                }
                for (const suffix of [
                    "-carrier",
                    "-tracking",
                    "-edit-items",
                    "-split",
                    "-remove",
                    "-merge-duplicate",
                    "-assign-remaining",
                ]) {
                    if (rest.endsWith(suffix)) {
                        const matched = destKeyByParcelSeg.get(
                            rest.slice(0, -suffix.length),
                        )
                        if (matched) return matched
                    }
                }
                for (const [seg, key] of destKeyByParcelSeg) {
                    if (rest.startsWith(`${seg}-`)) return key
                }
            }

            if (targetId.startsWith("fulfillment-packing-address-")) {
                const rest = targetId.slice(
                    "fulfillment-packing-address-".length,
                )
                const exact = destKeyBySeg.get(rest)
                if (exact) return exact
                for (const suffix of [
                    "-logistics",
                    "-add-package",
                    "-merge",
                    "-split-by-item",
                    "-split-inline",
                    "-toggle-expand",
                    "-workbench",
                    "-apply-template",
                    "-more",
                    "-issues",
                ]) {
                    if (rest.endsWith(suffix)) {
                        const matched = destKeyBySeg.get(
                            rest.slice(0, -suffix.length),
                        )
                        if (matched) return matched
                    }
                }
                for (const [seg, key] of destKeyBySeg) {
                    if (rest.startsWith(`${seg}-`)) return key
                }
            }

            return undefined
        }

        for (const { targetId, message } of alertIssues) {
            if (!targetId) continue
            const key = resolveDestKey(targetId)
            if (key) {
                const list = map.get(key) ?? []
                if (!list.includes(message)) list.push(message)
                map.set(key, list)
            }
        }
        return map
    }, [alertIssues, effectivePacking.packages, source.destinations])

    const totalItemRows = source.destinations.reduce(
        (sum, dest) => sum + dest.items.length,
        0,
    )
    const readyCount = source.destinations.filter(
        (dest) => destinationStates.get(dest.key)?.ready,
    ).length
    const pendingCount = source.destinations.length - readyCount

    const showCheckboxes = multiAddress
    const showFilterTabs =
        source.destinations.length > 8 ||
        filter !== "all" ||
        Boolean(search.trim()) ||
        (multiAddress && pendingCount > 0 && readyCount > 0)
    const showSearch =
        source.destinations.length > 6 ||
        totalItemRows > 8 ||
        Boolean(search.trim())

    const normalizedSearch = search.trim().toLocaleLowerCase()
    const filteredDestinations = source.destinations.filter((destination) => {
        const state = destinationStates.get(destination.key)
        if (filter === "pending" && state?.ready) return false
        if (filter === "ready" && !state?.ready) return false
        if (!normalizedSearch) return true
        const parcels = effectivePacking.packages.filter(
            (parcel) => parcel.destination_key === destination.key,
        )
        const haystack = [
            destination.recipient,
            destination.phone,
            destination.address,
            ...destination.items.map(
                (item) =>
                    `${itemName(item.delivery_line_id)} ${itemSku(item.delivery_line_id)}`,
            ),
            ...parcels.map(
                (parcel) => `${parcel.carrier} ${parcel.tracking_no}`,
            ),
        ]
            .join(" ")
            .toLocaleLowerCase()
        return haystack.includes(normalizedSearch)
    })

    const pageSize = isBulkCollapsed ? 50 : PAGE_SIZE
    const pageCount = Math.max(
        1,
        Math.ceil(filteredDestinations.length / pageSize),
    )
    const currentPage = Math.min(page, pageCount - 1)
    const visibleDestinations = useMemo(
        () =>
            filteredDestinations.slice(
                currentPage * pageSize,
                (currentPage + 1) * pageSize,
            ),
        [currentPage, filteredDestinations, pageSize],
    )
    const isFiltered = filteredDestinations.length < source.destinations.length
    const showPagination =
        filteredDestinations.length > pageSize && pageCount > 1
    const showFooter = isFiltered || showPagination

    const compatibleDestinationsByDest = useMemo(() => {
        const map = new Map<string, DeliveryDestination[]>()
        if (!multiAddress || inspectorMode) return map
        const keys = new Set<string>()
        if (resolvedView === "table") {
            for (const dest of visibleDestinations) {
                if (!dest.pending_address && dest.items.length > 1) {
                    keys.add(dest.key)
                }
            }
        } else {
            const wbKey = activeAddressKey ?? source.destinations[0]?.key
            if (wbKey) keys.add(wbKey)
        }
        if (precisionOpen) {
            const wbKey = activeAddressKey ?? source.destinations[0]?.key
            if (wbKey) keys.add(wbKey)
        }
        if (focusedWorkbenchDestKey) keys.add(focusedWorkbenchDestKey)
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
        activeAddressKey,
        effectivePacking,
        focusedWorkbenchDestKey,
        inspectorMode,
        multiAddress,
        precisionOpen,
        resolvedView,
        source,
        templateSourceDestKey,
        visibleDestinations,
    ])

    function applyPacking(nextPacking: DeliveryPacking) {
        onChange({ ...draft, packing: nextPacking })
    }

    function withMaterializedDestination(
        destinationKey: string,
    ): DeliveryPacking {
        const hasSaved = packing.packages.some(
            (row) => row.destination_key === destinationKey,
        )
        if (hasSaved) return packing
        return {
            ...packing,
            packages: [
                ...packing.packages,
                ...effectivePacking.packages.filter(
                    (row) => row.destination_key === destinationKey,
                ),
            ],
        }
    }

    function commitPackagePatch(
        destinationKey: string,
        parcelId: string,
        updater: (parcel: DeliveryPackage) => DeliveryPackage,
    ) {
        const base = withMaterializedDestination(destinationKey)
        const basePackages = base.packages.some((row) => row.id === parcelId)
            ? base.packages
            : [
                  ...base.packages,
                  ...effectivePacking.packages.filter(
                      (row) =>
                          row.destination_key === destinationKey &&
                          row.id === parcelId,
                  ),
              ]
        applyPacking({
            ...base,
            packages: basePackages.map((row) =>
                row.id === parcelId ? updater(row) : row,
            ),
        })
    }

    function handleMergeDestination(destinationKey: string) {
        setEditingParcels(new Set())
        setSplittingParcelId(null)
        const base = withMaterializedDestination(destinationKey)
        applyPacking(mergeDestinationPackages(base, destinationKey))
    }

    function handleSplitByItems(destinationKey: string) {
        setBatchActionError(null)
        setEditingParcels(new Set())
        setSplittingParcelId(null)
        const base = withMaterializedDestination(destinationKey)
        try {
            applyPacking(splitDestinationByItems(base, destinationKey))
        } catch (error) {
            setBatchActionError(
                error instanceof Error ? error.message : "按商品分开发失败",
            )
        }
    }

    function applyBatchCarrier(keys: readonly string[], carrier: string) {
        if (!carrier.trim() || !keys.length) return
        const targetKeySet = new Set(keys)
        const nextPackages = [...packing.packages]
        for (const destination of source.destinations) {
            if (
                !targetKeySet.has(destination.key) ||
                destination.pending_address
            ) {
                continue
            }
            const existing = nextPackages.filter(
                (parcel) => parcel.destination_key === destination.key,
            )
            if (existing.length > 0) {
                for (let index = 0; index < nextPackages.length; index += 1) {
                    if (
                        nextPackages[index].destination_key === destination.key
                    ) {
                        nextPackages[index] = {
                            ...nextPackages[index],
                            carrier,
                        }
                    }
                }
            } else {
                const virtuals = effectivePacking.packages.filter(
                    (parcel) => parcel.destination_key === destination.key,
                )
                for (const virtual of virtuals) {
                    nextPackages.push({ ...virtual, carrier })
                }
            }
        }
        setLastCarrierUsed(carrier)
        applyPacking({ ...packing, packages: nextPackages })
    }

    function applyCarrierToEmptyParcels(carrier: string) {
        if (!carrier.trim()) return
        let next = packing
        for (const destination of source.destinations) {
            if (destination.pending_address) continue
            const destParcels = effectivePacking.packages.filter(
                (parcel) => parcel.destination_key === destination.key,
            )
            if (!destParcels.some((parcel) => !parcel.carrier.trim())) continue
            const hasSaved = next.packages.some(
                (row) => row.destination_key === destination.key,
            )
            const basePackages = hasSaved
                ? next.packages
                : [...next.packages, ...destParcels]
            next = {
                ...next,
                packages: basePackages.map((parcel) =>
                    parcel.destination_key === destination.key &&
                    !parcel.carrier.trim()
                        ? { ...parcel, carrier }
                        : parcel,
                ),
            }
        }
        if (next !== packing) {
            setLastCarrierUsed(carrier)
            applyPacking(next)
        }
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

    const fillableDestinations = source.destinations.filter(
        (destination) =>
            !destination.pending_address &&
            destinationDispatchItems(packing, destination).some((item) => {
                const limit = destination.items.find(
                    (entry) => entry.delivery_line_id === item.delivery_line_id,
                )?.quantity
                return (
                    limit &&
                    positiveQuantity(limit) &&
                    !isQuantityAtLimit(item.quantity, limit)
                )
            }),
    )

    const emptyCarrierParcelCount = useMemo(() => {
        if (!lastCarrierUsed || effectivePacking.packages.length <= 1) return 0
        let count = 0
        for (const destination of source.destinations) {
            if (destination.pending_address) continue
            for (const parcel of effectivePacking.packages) {
                if (
                    parcel.destination_key === destination.key &&
                    !parcel.carrier.trim()
                ) {
                    count += 1
                }
            }
        }
        return count
    }, [effectivePacking.packages, lastCarrierUsed, source.destinations])

    useImperativeHandle(ref, () => ({
        reveal(targetId) {
            setFilter("all")
            setSearch("")

            const resolveDestIndex = () => {
                if (!targetId) {
                    return Math.max(
                        0,
                        source.destinations.findIndex(
                            (dest) => !destinationStates.get(dest.key)?.ready,
                        ),
                    )
                }
                const byParcel = effectivePacking.packages.find((parcel) =>
                    targetId.startsWith(
                        `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-`,
                    ),
                )
                if (byParcel) {
                    return source.destinations.findIndex(
                        (dest) => dest.key === byParcel.destination_key,
                    )
                }
                return source.destinations.findIndex(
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

            const destIndex = Math.max(0, resolveDestIndex())
            const targetDest = source.destinations[destIndex]
            if (!targetDest) return undefined
            setPage(Math.floor(destIndex / pageSize))
            setActiveAddressKey(targetDest.key)

            const destSeg = toAutomationIdSegment(targetDest.key)
            if (isDestinationCollapsed(targetDest)) {
                const targetDestParcels =
                    packingIndex.parcelsByDest.get(targetDest.key) ?? []
                const isLineTarget = targetId
                    ? targetDest.items.some((item) =>
                          targetId.startsWith(
                              `fulfillment-packing-${destSeg}-${toAutomationIdSegment(item.delivery_line_id)}-`,
                          ),
                      )
                    : false
                const isParcelTarget = targetId
                    ? targetId.startsWith("fulfillment-packing-package-") ||
                      targetId ===
                          `fulfillment-packing-address-${destSeg}-logistics` ||
                      targetId ===
                          `fulfillment-packing-address-${destSeg}-add-package`
                    : false
                const isCollapsedVisible =
                    targetId ===
                        `fulfillment-packing-select-address-${destSeg}` ||
                    targetId ===
                        `fulfillment-packing-address-${destSeg}-toggle-expand` ||
                    targetId ===
                        `fulfillment-packing-address-${destSeg}-workbench` ||
                    targetId ===
                        `fulfillment-packing-address-${destSeg}-more` ||
                    targetId ===
                        `fulfillment-packing-address-${destSeg}-issues` ||
                    (isParcelTarget && targetDestParcels.length <= 3)

                const needsExpandNoTarget =
                    !targetId &&
                    (targetDestParcels.length > 3 ||
                        !targetDestParcels.some(
                            (row) =>
                                !row.carrier.trim() || !row.tracking_no.trim(),
                        ))

                if (
                    needsExpandNoTarget ||
                    (targetId && (isLineTarget || !isCollapsedVisible))
                ) {
                    ensureDestinationExpanded(targetDest.key)
                }
            }

            if (targetId) {
                const editParcel = effectivePacking.packages.find(
                    (parcel) =>
                        targetId ===
                        `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-edit-items`,
                )
                if (editParcel) {
                    setEditingParcels(
                        (current) => new Set([...current, editParcel.id]),
                    )
                    const firstItem = editParcel.items[0] ?? targetDest.items[0]
                    if (firstItem) {
                        return `fulfillment-packing-package-${toAutomationIdSegment(editParcel.id)}-item-${toAutomationIdSegment(firstItem.delivery_line_id)}-quantity`
                    }
                }
                if (
                    targetId ===
                    `fulfillment-packing-address-${destSeg}-logistics`
                ) {
                    const parcel =
                        effectivePacking.packages.find(
                            (row) =>
                                row.destination_key === targetDest.key &&
                                (!row.carrier.trim() ||
                                    !row.tracking_no.trim()),
                        ) ??
                        effectivePacking.packages.find(
                            (row) => row.destination_key === targetDest.key,
                        )
                    if (parcel) {
                        const parcelSeg = toAutomationIdSegment(parcel.id)
                        return !parcel.carrier.trim()
                            ? `fulfillment-packing-package-${parcelSeg}-carrier`
                            : `fulfillment-packing-package-${parcelSeg}-tracking`
                    }
                    return `fulfillment-packing-address-${destSeg}-add-package`
                }
                return targetId
            }

            const parcel = effectivePacking.packages.find(
                (row) =>
                    row.destination_key === targetDest.key &&
                    (!row.carrier.trim() || !row.tracking_no.trim()),
            )
            if (parcel) {
                const parcelSeg = toAutomationIdSegment(parcel.id)
                return !parcel.carrier.trim()
                    ? `fulfillment-packing-package-${parcelSeg}-carrier`
                    : `fulfillment-packing-package-${parcelSeg}-tracking`
            }
            const firstItem = targetDest.items[0]
            return firstItem
                ? `fulfillment-packing-${toAutomationIdSegment(targetDest.key)}-${toAutomationIdSegment(firstItem.delivery_line_id)}-quantity`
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

    const checkedDestinations = showCheckboxes
        ? source.destinations.filter((dest) => checkedKeys.has(dest.key))
        : []
    const checkedCount = checkedDestinations.length
    const visibleCheckedCount = showCheckboxes
        ? visibleDestinations.filter((dest) => checkedKeys.has(dest.key)).length
        : 0

    const setCheckedForDestinations = (
        targets: readonly DeliveryDestination[],
        next: boolean,
    ) => {
        setCheckedKeys((current) => {
            const changed = new Set(current)
            for (const target of targets) {
                if (next) changed.add(target.key)
                else changed.delete(target.key)
            }
            return changed
        })
    }

    const balanceNote = (
        _values: DeliveryPacking,
        addressKey: string,
        lineId: string,
    ) => {
        const balance = packingIndex.lineBalance.get(
            packingLineKey(addressKey, lineId),
        )
        if (!balance) return ""
        if (balance.status === "invalid") return "数量无效"
        if (balance.status === "unpacked") {
            return `未分配 ${packingQuantity(balance.remaining)}`
        }
        if (balance.status === "overpacked") {
            return `超出 ${packingQuantity(balance.remaining).replace("-", "")}`
        }
        return ""
    }

    const splittingParcel = splittingParcelId
        ? effectivePacking.packages.find(
              (parcel) => parcel.id === splittingParcelId,
          )
        : undefined
    const splittingParcelNo = splittingParcel
        ? (parcelGlobalIndex.get(splittingParcel.id) ?? 1)
        : 1

    const colSpan = (showCheckboxes ? 1 : 0) + 3 + (inspectorMode ? 0 : 1)

    useEffect(() => {
        const targetId = pendingFocusIdRef.current
        if (!targetId) return
        const target = document.getElementById(
            targetId,
        ) as HTMLInputElement | null
        if (!target) return
        pendingFocusIdRef.current = null
        target.focus()
        target.select()
        target.scrollIntoView({ block: "nearest" })
    }, [currentPage, toggledDestKeys, allExpanded, resolvedView])

    function focusNextEmptyTrackingInTable(currentParcelId: string) {
        const orderedParcels = filteredDestinations.flatMap(
            (dest) => packingIndex.parcelsByDest.get(dest.key) ?? [],
        )
        const currentIdx = orderedParcels.findIndex(
            (p) => p.id === currentParcelId,
        )
        const rotated = [
            ...orderedParcels.slice(currentIdx + 1),
            ...orderedParcels.slice(0, Math.max(0, currentIdx)),
        ]
        const nextEmpty = rotated.find((p) => !p.tracking_no.trim())
        if (!nextEmpty) return

        const targetDomId = `fulfillment-packing-package-${toAutomationIdSegment(nextEmpty.id)}-tracking`
        const nextDestIdx = filteredDestinations.findIndex(
            (d) => d.key === nextEmpty.destination_key,
        )
        const nextDest =
            nextDestIdx >= 0 ? filteredDestinations[nextDestIdx] : undefined
        const targetPage =
            nextDestIdx >= 0 ? Math.floor(nextDestIdx / pageSize) : currentPage
        const needsPageSwitch = targetPage !== currentPage
        const needsExpand = Boolean(
            nextDest &&
            isDestinationCollapsed(nextDest) &&
            (packingIndex.parcelsByDest.get(nextDest.key)?.length ?? 0) > 3,
        )

        if (needsPageSwitch || needsExpand) {
            pendingFocusIdRef.current = targetDomId
            if (needsExpand && nextDest) {
                ensureDestinationExpanded(nextDest.key)
            }
            if (needsPageSwitch) {
                setPage(targetPage)
            }
            return
        }

        const target = document.getElementById(
            targetDomId,
        ) as HTMLInputElement | null
        if (target) {
            target.focus()
            target.select()
            target.scrollIntoView({ block: "nearest" })
        }
    }

    function renderParcelInputs(
        destination: DeliveryDestination,
        parcel: DeliveryPackage,
        parcelNo: number,
        prefix: string,
    ) {
        const carrierInvalid =
            messagesByTarget.has(`${prefix}-carrier`) || undefined
        const trackingInvalid =
            messagesByTarget.has(`${prefix}-tracking`) || undefined
        const sameDestPeer = packingIndex.sameDestDuplicatePeer.get(parcel.id)
        return (
            <div className="space-y-1">
                <div className="flex max-w-md flex-col gap-1.5 @[640px]/packing-table:flex-row @[640px]/packing-table:items-center">
                    <OptionCombobox
                        id={`${prefix}-carrier`}
                        size="sm"
                        options={CARRIER_OPTIONS}
                        value={parcel.carrier || null}
                        disabled={disabled}
                        placeholder="物流公司"
                        aria-label={`包裹${parcelNo}物流公司`}
                        aria-invalid={carrierInvalid}
                        inputClassName="border-input/85 bg-surface-control shadow-none hover:border-primary/55"
                        className="w-full @[640px]/packing-table:w-36 @[640px]/packing-table:shrink-0"
                        onValueChange={(value) => {
                            const nextCarrier = value ?? ""
                            if (nextCarrier) {
                                setLastCarrierUsed(nextCarrier)
                            }
                            commitPackagePatch(
                                destination.key,
                                parcel.id,
                                (row) => ({
                                    ...row,
                                    carrier: nextCarrier,
                                }),
                            )
                        }}
                    />
                    <Input
                        id={`${prefix}-tracking`}
                        size="sm"
                        aria-label={`包裹${parcelNo}物流单号`}
                        aria-invalid={trackingInvalid}
                        placeholder="输入物流单号"
                        disabled={disabled}
                        value={parcel.tracking_no}
                        className="num min-w-0 flex-1 border-input/85 bg-surface-control shadow-none hover:border-primary/55 focus-visible:border-primary"
                        onChange={(event) => {
                            const nextTracking = event.target.value
                            commitPackagePatch(
                                destination.key,
                                parcel.id,
                                (row) => {
                                    const guessed =
                                        !row.carrier.trim() &&
                                        nextTracking.trim()
                                            ? guessCarrierFromTrackingNo(
                                                  nextTracking,
                                              )
                                            : null
                                    if (guessed) setLastCarrierUsed(guessed)
                                    return {
                                        ...row,
                                        tracking_no: nextTracking,
                                        carrier: guessed ?? row.carrier,
                                    }
                                },
                            )
                        }}
                        onBlur={(event) => {
                            const trimmed = event.target.value.trim()
                            if (trimmed !== parcel.tracking_no) {
                                commitPackagePatch(
                                    destination.key,
                                    parcel.id,
                                    (row) => ({
                                        ...row,
                                        tracking_no: trimmed,
                                    }),
                                )
                            }
                        }}
                        onKeyDown={(event) => {
                            if (event.key !== "Enter") return
                            event.preventDefault()
                            const trimmed = parcel.tracking_no.trim()
                            const guessed =
                                !parcel.carrier.trim() && trimmed
                                    ? guessCarrierFromTrackingNo(trimmed)
                                    : null
                            if (trimmed !== parcel.tracking_no || guessed) {
                                if (guessed) setLastCarrierUsed(guessed)
                                commitPackagePatch(
                                    destination.key,
                                    parcel.id,
                                    (row) => ({
                                        ...row,
                                        tracking_no: trimmed,
                                        carrier: guessed ?? row.carrier,
                                    }),
                                )
                            }
                            requestAnimationFrame(() =>
                                focusNextEmptyTrackingInTable(parcel.id),
                            )
                        }}
                    />
                </div>
                {sameDestPeer && !inspectorMode ? (
                    <div className="flex flex-wrap items-center gap-2 text-tiny text-destructive">
                        <span>
                            与包裹 #{sameDestPeer.peerParcelNo} 单号相同
                        </span>
                        <Button
                            id={`${prefix}-merge-duplicate`}
                            type="button"
                            size="xs"
                            variant="outline"
                            className="h-5 px-1.5 text-tiny"
                            disabled={disabled}
                            onClick={() => {
                                const base = withMaterializedDestination(
                                    destination.key,
                                )
                                applyPacking(
                                    mergeSelectedPackages(
                                        base,
                                        destination.key,
                                        [sameDestPeer.peerParcelId, parcel.id],
                                        sameDestPeer.peerParcelId,
                                    ),
                                )
                            }}
                        >
                            合并为同一包裹
                        </Button>
                    </div>
                ) : null}
            </div>
        )
    }

    function toggleParcelEditing(
        destination: DeliveryDestination,
        parcel: DeliveryPackage,
        editingItems: boolean,
    ) {
        if (!editingItems) {
            commitPackagePatch(destination.key, parcel.id, (row) => ({
                ...row,
                items: row.items.map((item) => ({
                    ...item,
                    quantity: normalizePackingQuantity(item.quantity),
                })),
            }))
        }
        setEditingParcels((current) => {
            const next = new Set(current)
            if (next.has(parcel.id)) {
                next.delete(parcel.id)
            } else {
                next.add(parcel.id)
            }
            return next
        })
    }

    function removeParcel(parcelId: string) {
        setSplittingParcelId(null)
        setEditingParcels((current) => {
            const next = new Set(current)
            next.delete(parcelId)
            return next
        })
        applyPacking({
            ...packing,
            packages: packing.packages.filter((row) => row.id !== parcelId),
        })
    }

    function renderLineParcelCell(
        destination: DeliveryDestination,
        destSeg: string,
        item: DeliveryDestination["items"][number],
        lineParcels: readonly DeliveryPackage[],
        isFirstItem: boolean,
    ) {
        const dispatch = destinationDispatchItems(packing, destination)
        const dispatchQty =
            dispatch.find(
                (entry) => entry.delivery_line_id === item.delivery_line_id,
            )?.quantity ?? "0"
        let lineIsZero = false
        try {
            lineIsZero = compareDecimal(dispatchQty, "0", 6) === 0
        } catch {
            lineIsZero = false
        }
        if (lineIsZero && lineParcels.length === 0) {
            return (
                <span className="text-xs text-muted-foreground">
                    本次不发货
                </span>
            )
        }

        let lineRemaining: ReturnType<typeof unpackedItems>[number] | undefined
        try {
            lineRemaining = unpackedItems(
                effectivePacking,
                destination.key,
            ).find((entry) => entry.delivery_line_id === item.delivery_line_id)
        } catch {
            lineRemaining = undefined
        }

        const itemSeg = toAutomationIdSegment(item.delivery_line_id)
        const showHeaders =
            lineParcels.length > 1 ||
            Boolean(lineRemaining) ||
            lineParcels.some((parcel) => editingParcels.has(parcel.id))
        const allDestSaved = effectivePacking.packages
            .filter((row) => row.destination_key === destination.key)
            .every((row) =>
                packing.packages.some((saved) => saved.id === row.id),
            )

        return (
            <div className="min-w-0 space-y-2">
                {lineParcels.map((parcel, idx) => {
                    const parcelSeg = toAutomationIdSegment(parcel.id)
                    const prefix = `fulfillment-packing-package-${parcelSeg}`
                    const parcelNo = parcelGlobalIndex.get(parcel.id) ?? idx + 1
                    const editingItems = editingParcels.has(parcel.id)
                    const isSaved = packing.packages.some(
                        (row) => row.id === parcel.id,
                    )
                    const qty =
                        parcel.items.find(
                            (row) =>
                                row.delivery_line_id === item.delivery_line_id,
                        )?.quantity ?? "0"
                    const note = balanceNote(
                        effectivePacking,
                        destination.key,
                        item.delivery_line_id,
                    )
                    const parcelCanSplit = canSplitParcel(destination, parcel)

                    return (
                        <div
                            key={parcel.id}
                            id={
                                isFirstItem && idx === 0
                                    ? `fulfillment-packing-address-${destSeg}-logistics`
                                    : undefined
                            }
                            tabIndex={-1}
                            className={cn(
                                "min-w-0 space-y-1.5 outline-none",
                                showHeaders &&
                                    "rounded-md border border-border/65 bg-surface-sunken/25 p-2",
                            )}
                        >
                            {showHeaders ? (
                                <div className="flex flex-wrap items-center justify-between gap-1.5 text-xs">
                                    <span className="num font-medium text-foreground">
                                        包裹 {parcelNo}
                                        <span className="ml-1.5 font-normal text-muted-foreground">
                                            ({packingQuantity(qty)}
                                            {itemUnit(item.delivery_line_id)})
                                        </span>
                                    </span>
                                    <div className="flex items-center gap-0.5">
                                        {!inspectorMode && parcelCanSplit ? (
                                            <Button
                                                id={`${prefix}-split`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() =>
                                                    setSplittingParcelId(
                                                        parcel.id,
                                                    )
                                                }
                                            >
                                                <ScissorsIcon aria-hidden="true" />
                                                拆分
                                            </Button>
                                        ) : null}
                                        {!inspectorMode ? (
                                            <Button
                                                id={`${prefix}-edit-items`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() =>
                                                    toggleParcelEditing(
                                                        destination,
                                                        parcel,
                                                        editingItems,
                                                    )
                                                }
                                            >
                                                <PencilIcon aria-hidden="true" />
                                                {editingItems
                                                    ? "完成"
                                                    : "调数量"}
                                            </Button>
                                        ) : null}
                                        {isSaved ? (
                                            <Button
                                                id={`${prefix}-remove`}
                                                type="button"
                                                size="icon-xs"
                                                variant="ghost"
                                                aria-label={`移除包裹 ${parcelNo}`}
                                                title={`移除包裹 ${parcelNo}`}
                                                disabled={disabled}
                                                onClick={() =>
                                                    removeParcel(parcel.id)
                                                }
                                            >
                                                <Trash2Icon aria-hidden="true" />
                                            </Button>
                                        ) : null}
                                    </div>
                                </div>
                            ) : null}

                            {renderParcelInputs(
                                destination,
                                parcel,
                                parcelNo,
                                prefix,
                            )}

                            {editingItems ? (
                                <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-surface-sunken p-2 text-xs">
                                    <span className="text-muted-foreground">
                                        本包裹数量
                                    </span>
                                    <div className="flex items-center gap-1.5">
                                        <Input
                                            id={`${prefix}-item-${itemSeg}-quantity`}
                                            size="sm"
                                            aria-label={`包裹${parcelNo}中${itemName(item.delivery_line_id)}数量`}
                                            inputMode="decimal"
                                            disabled={disabled}
                                            value={qty}
                                            className="num h-control-xs w-16 border-0 bg-card px-2 text-right shadow-none"
                                            onFocus={(event) =>
                                                event.currentTarget.select()
                                            }
                                            onChange={(event) =>
                                                commitPackagePatch(
                                                    destination.key,
                                                    parcel.id,
                                                    (row) => ({
                                                        ...row,
                                                        items: changePackageItem(
                                                            row.items,
                                                            item.delivery_line_id,
                                                            event.target.value,
                                                        ),
                                                    }),
                                                )
                                            }
                                            onBlur={() =>
                                                commitPackagePatch(
                                                    destination.key,
                                                    parcel.id,
                                                    (row) => {
                                                        const cur =
                                                            row.items.find(
                                                                (entry) =>
                                                                    entry.delivery_line_id ===
                                                                    item.delivery_line_id,
                                                            )
                                                        if (!cur) return row
                                                        return {
                                                            ...row,
                                                            items: changePackageItem(
                                                                row.items,
                                                                item.delivery_line_id,
                                                                normalizePackingQuantity(
                                                                    cur.quantity,
                                                                ),
                                                            ),
                                                        }
                                                    },
                                                )
                                            }
                                        />
                                        <span className="num text-tiny text-muted-foreground">
                                            {itemUnit(item.delivery_line_id)}
                                        </span>
                                        {note ? (
                                            <span className="num text-tiny text-warning-soft-foreground">
                                                {note}
                                            </span>
                                        ) : null}
                                    </div>
                                </div>
                            ) : null}
                        </div>
                    )
                })}

                {lineRemaining && allDestSaved ? (
                    <div
                        id={
                            isFirstItem && !lineParcels.length
                                ? `fulfillment-packing-address-${destSeg}-logistics`
                                : undefined
                        }
                        tabIndex={-1}
                        className="flex flex-wrap items-center gap-2 pt-0.5 outline-none"
                    >
                        <Button
                            id={
                                isFirstItem && !lineParcels.length
                                    ? `fulfillment-packing-address-${destSeg}-add-package`
                                    : `fulfillment-packing-address-${destSeg}-${itemSeg}-add-package`
                            }
                            type="button"
                            size="xs"
                            variant="outline"
                            disabled={
                                disabled ||
                                packing.packages.length >= MAX_PACKING_PACKAGES
                            }
                            onClick={() => {
                                const base = withMaterializedDestination(
                                    destination.key,
                                )
                                applyPacking({
                                    ...base,
                                    packages: [
                                        ...base.packages,
                                        {
                                            id: crypto.randomUUID(),
                                            destination_key: destination.key,
                                            carrier: "",
                                            tracking_no: "",
                                            items: [
                                                {
                                                    delivery_line_id:
                                                        item.delivery_line_id,
                                                    quantity: packingQuantity(
                                                        lineRemaining.quantity,
                                                    ),
                                                },
                                            ],
                                        },
                                    ],
                                })
                            }}
                        >
                            <PlusIcon aria-hidden="true" />
                            {lineParcels.length
                                ? `为剩余 ${packingQuantity(lineRemaining.quantity)}${itemUnit(item.delivery_line_id)} 建新包裹`
                                : "登记物流"}
                        </Button>
                    </div>
                ) : null}
            </div>
        )
    }

    function renderParcelCell(
        destination: DeliveryDestination,
        destSeg: string,
        parcels: readonly DeliveryPackage[],
    ) {
        if (destination.pending_address) {
            return (
                <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                    <BusinessStatusBadge tone="warning" label="待补收货地址" />
                    <span>补齐地址后可填物流</span>
                </div>
            )
        }

        const dispatch = destinationDispatchItems(packing, destination)
        const allZero =
            dispatch.length > 0 &&
            dispatch.every((item) => {
                try {
                    return compareDecimal(item.quantity, "0", 6) === 0
                } catch {
                    return false
                }
            })

        if (allZero && parcels.length === 0) {
            return (
                <span className="text-xs text-muted-foreground">
                    本次不发货
                </span>
            )
        }

        const automatic = automaticPackage(effectivePacking, destination.key)
        const isMergedCard =
            destination.items.length > 1 &&
            parcels.length === 1 &&
            parcels[0].items.length > 1
        const showPackageHeader =
            parcels.length > 1 || !automatic || isMergedCard
        let remaining: ReturnType<typeof unpackedItems> = []
        try {
            remaining = unpackedItems(effectivePacking, destination.key)
        } catch {
            remaining = []
        }

        return (
            <div className="min-w-0 space-y-2">
                {parcels.map((parcel, idx) => {
                    const parcelSeg = toAutomationIdSegment(parcel.id)
                    const prefix = `fulfillment-packing-package-${parcelSeg}`
                    const parcelNo = parcelGlobalIndex.get(parcel.id) ?? idx + 1
                    const editingItems = editingParcels.has(parcel.id)
                    const isSaved = packing.packages.some(
                        (row) => row.id === parcel.id,
                    )
                    const parcelCanSplit = canSplitParcel(destination, parcel)
                    const showCardFrame =
                        isMergedCard || parcels.length > 1 || !automatic

                    return (
                        <div
                            key={parcel.id}
                            id={
                                idx === 0
                                    ? `fulfillment-packing-address-${destSeg}-logistics`
                                    : undefined
                            }
                            tabIndex={-1}
                            className={cn(
                                "min-w-0 space-y-1.5 outline-none",
                                showCardFrame &&
                                    (isMergedCard
                                        ? "rounded-md border border-border/75 bg-surface-sunken/35 p-2.5"
                                        : "rounded-md border border-border/65 bg-surface-sunken/25 p-2"),
                            )}
                        >
                            {showPackageHeader ? (
                                <div className="flex flex-wrap items-center justify-between gap-1.5 text-xs">
                                    <span className="num inline-flex items-center gap-1.5 font-medium text-foreground">
                                        {isMergedCard ? (
                                            <>
                                                <LayersIcon
                                                    aria-hidden="true"
                                                    className="size-3.5 text-primary"
                                                />
                                                合包发货
                                            </>
                                        ) : (
                                            `包裹 ${parcelNo}`
                                        )}
                                        <span className="font-normal text-muted-foreground">
                                            (
                                            {destination.items.length === 1 &&
                                            parcel.items.length === 1
                                                ? `${packingQuantity(parcel.items[0].quantity)}${itemUnit(parcel.items[0].delivery_line_id)}`
                                                : `${parcel.items.length} 种商品`}
                                            )
                                        </span>
                                    </span>
                                    <div className="flex items-center gap-0.5">
                                        {!inspectorMode &&
                                        !isMergedCard &&
                                        parcelCanSplit ? (
                                            <Button
                                                id={`${prefix}-split`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() =>
                                                    setSplittingParcelId(
                                                        parcel.id,
                                                    )
                                                }
                                            >
                                                <ScissorsIcon aria-hidden="true" />
                                                拆分
                                            </Button>
                                        ) : null}
                                        {!inspectorMode ? (
                                            <Button
                                                id={`${prefix}-edit-items`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() =>
                                                    toggleParcelEditing(
                                                        destination,
                                                        parcel,
                                                        editingItems,
                                                    )
                                                }
                                            >
                                                <PencilIcon aria-hidden="true" />
                                                {editingItems
                                                    ? "完成"
                                                    : "调整商品"}
                                            </Button>
                                        ) : null}
                                        {isSaved && !isMergedCard ? (
                                            <Button
                                                id={`${prefix}-remove`}
                                                type="button"
                                                size="icon-xs"
                                                variant="ghost"
                                                aria-label={`移除包裹 ${parcelNo}`}
                                                title={`移除包裹 ${parcelNo}`}
                                                disabled={disabled}
                                                onClick={() =>
                                                    removeParcel(parcel.id)
                                                }
                                            >
                                                <Trash2Icon aria-hidden="true" />
                                            </Button>
                                        ) : null}
                                    </div>
                                </div>
                            ) : null}

                            {renderParcelInputs(
                                destination,
                                parcel,
                                parcelNo,
                                prefix,
                            )}

                            {!inspectorMode &&
                            destination.items.length === 1 &&
                            parcels.length === 1 &&
                            parcelCanSplit ? (
                                <Button
                                    id={`${prefix}-split`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className="h-6 px-1.5 text-xs text-muted-foreground hover:text-foreground"
                                    disabled={disabled}
                                    onClick={() =>
                                        setSplittingParcelId(parcel.id)
                                    }
                                >
                                    <PlusIcon aria-hidden="true" />
                                    拆出新包裹（填多个单号）
                                </Button>
                            ) : null}

                            {editingItems ? (
                                <div className="space-y-1.5 rounded-md bg-surface-sunken p-2 text-xs">
                                    {destination.items.map((destItem) => {
                                        const itemSeg = toAutomationIdSegment(
                                            destItem.delivery_line_id,
                                        )
                                        const qty =
                                            parcel.items.find(
                                                (row) =>
                                                    row.delivery_line_id ===
                                                    destItem.delivery_line_id,
                                            )?.quantity ?? "0"
                                        const note = balanceNote(
                                            effectivePacking,
                                            destination.key,
                                            destItem.delivery_line_id,
                                        )
                                        return (
                                            <div
                                                key={destItem.delivery_line_id}
                                                className="flex flex-wrap items-center justify-between gap-2"
                                            >
                                                <span className="min-w-0 flex-1 truncate text-foreground">
                                                    {itemName(
                                                        destItem.delivery_line_id,
                                                    )}
                                                </span>
                                                <div className="flex items-center gap-1.5">
                                                    <Input
                                                        id={`${prefix}-item-${itemSeg}-quantity`}
                                                        size="sm"
                                                        aria-label={`包裹${parcelNo}中${itemName(destItem.delivery_line_id)}数量`}
                                                        inputMode="decimal"
                                                        disabled={disabled}
                                                        value={qty}
                                                        className="num h-control-xs w-16 border-0 bg-card px-2 text-right shadow-none"
                                                        onFocus={(event) =>
                                                            event.currentTarget.select()
                                                        }
                                                        onChange={(event) =>
                                                            commitPackagePatch(
                                                                destination.key,
                                                                parcel.id,
                                                                (row) => ({
                                                                    ...row,
                                                                    items: changePackageItem(
                                                                        row.items,
                                                                        destItem.delivery_line_id,
                                                                        event
                                                                            .target
                                                                            .value,
                                                                    ),
                                                                }),
                                                            )
                                                        }
                                                        onBlur={() =>
                                                            commitPackagePatch(
                                                                destination.key,
                                                                parcel.id,
                                                                (row) => {
                                                                    const cur =
                                                                        row.items.find(
                                                                            (
                                                                                entry,
                                                                            ) =>
                                                                                entry.delivery_line_id ===
                                                                                destItem.delivery_line_id,
                                                                        )
                                                                    if (!cur)
                                                                        return row
                                                                    return {
                                                                        ...row,
                                                                        items: changePackageItem(
                                                                            row.items,
                                                                            destItem.delivery_line_id,
                                                                            normalizePackingQuantity(
                                                                                cur.quantity,
                                                                            ),
                                                                        ),
                                                                    }
                                                                },
                                                            )
                                                        }
                                                    />
                                                    <span className="num text-tiny text-muted-foreground">
                                                        {itemUnit(
                                                            destItem.delivery_line_id,
                                                        )}
                                                    </span>
                                                    {note ? (
                                                        <span className="num text-tiny text-warning-soft-foreground">
                                                            {note}
                                                        </span>
                                                    ) : null}
                                                </div>
                                            </div>
                                        )
                                    })}
                                </div>
                            ) : showPackageHeader && parcel.items.length > 0 ? (
                                <p className="num wrap-anywhere text-tiny text-muted-foreground">
                                    {parcel.items
                                        .map(
                                            (entry) =>
                                                `${itemName(entry.delivery_line_id)} × ${packingQuantity(entry.quantity)}${itemUnit(entry.delivery_line_id)}`,
                                        )
                                        .join(" · ")}
                                </p>
                            ) : null}
                        </div>
                    )
                })}

                {!automatic && parcels.length === 1 && !inspectorMode ? (
                    <Button
                        id={`fulfillment-packing-package-${toAutomationIdSegment(parcels[0].id)}-assign-remaining`}
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={disabled}
                        onClick={() => {
                            try {
                                const items = dispatchItems(
                                    packing,
                                    destination.key,
                                )
                                commitPackagePatch(
                                    destination.key,
                                    parcels[0].id,
                                    (row) => ({ ...row, items }),
                                )
                            } catch {
                                setEditingParcels(
                                    (current) =>
                                        new Set([...current, parcels[0].id]),
                                )
                            }
                        }}
                    >
                        将本次商品全部分配到此包裹
                    </Button>
                ) : null}

                {(!parcels.length || remaining.length > 0) &&
                parcels.every((row) =>
                    packing.packages.some((saved) => saved.id === row.id),
                ) ? (
                    <div
                        id={
                            !parcels.length
                                ? `fulfillment-packing-address-${destSeg}-logistics`
                                : undefined
                        }
                        tabIndex={-1}
                        className="flex flex-wrap items-center gap-2 pt-0.5 outline-none"
                    >
                        <Button
                            id={`fulfillment-packing-address-${destSeg}-add-package`}
                            type="button"
                            size="xs"
                            variant="outline"
                            disabled={
                                disabled ||
                                !remaining.length ||
                                packing.packages.length >= MAX_PACKING_PACKAGES
                            }
                            onClick={() =>
                                applyPacking({
                                    ...packing,
                                    packages: [
                                        ...packing.packages,
                                        {
                                            id:
                                                parcels.length === 0
                                                    ? `initial-${destination.key}`
                                                    : crypto.randomUUID(),
                                            destination_key: destination.key,
                                            carrier: "",
                                            tracking_no: "",
                                            items: remaining.map((entry) => ({
                                                ...entry,
                                                quantity: packingQuantity(
                                                    entry.quantity,
                                                ),
                                            })),
                                        },
                                    ],
                                })
                            }
                        >
                            <PlusIcon aria-hidden="true" />
                            {parcels.length
                                ? "将未分配商品装入新包裹"
                                : "登记首个包裹物流"}
                        </Button>
                    </div>
                ) : null}
            </div>
        )
    }

    function renderQuantityInput(
        destination: DeliveryDestination,
        destSeg: string,
        lineId: string,
        index: number,
    ) {
        const dispatch = destinationDispatchItems(packing, destination)
        const dispatchLine = dispatch.find(
            (entry) => entry.delivery_line_id === lineId,
        )
        const quantity = dispatchLine?.quantity ?? "0"
        const limit = destination.items.find(
            (entry) => entry.delivery_line_id === lineId,
        )?.quantity
        const editable = !destination.pending_address && limit != null
        const inputId = `fulfillment-packing-${destSeg}-${toAutomationIdSegment(lineId)}-quantity`
        const name = itemName(lineId, index)
        const unit = itemUnit(lineId)
        const showFill =
            editable &&
            limit &&
            positiveQuantity(limit) &&
            !isQuantityAtLimit(quantity, limit)

        return (
            <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
                {editable ? (
                    <Input
                        id={inputId}
                        size="sm"
                        aria-label={`${name} · ${destination.recipient || "收货地址"} · 本次发货`}
                        aria-invalid={
                            messagesByTarget.has(inputId) || undefined
                        }
                        inputMode="decimal"
                        value={quantity}
                        disabled={disabled}
                        className={cn(inlineInputClassName, "w-16 max-w-full")}
                        onFocus={(event) => event.currentTarget.select()}
                        onChange={(event) =>
                            applyPacking(
                                changeDispatch(
                                    packing,
                                    destination.key,
                                    lineId,
                                    event.target.value,
                                ),
                            )
                        }
                    />
                ) : (
                    <span
                        id={inputId}
                        tabIndex={-1}
                        className="num wrap-anywhere font-medium"
                    >
                        {quantity}
                    </span>
                )}
                <span className="num wrap-anywhere text-tiny text-muted-foreground">
                    {limit != null ? `/ ${limit}` : ""} {unit}
                </span>
                {showFill ? (
                    <Button
                        id={`${inputId}-fill`}
                        className="h-auto px-1"
                        type="button"
                        size="xs"
                        variant="ghost"
                        disabled={disabled}
                        onClick={() =>
                            applyPacking(
                                changeDispatch(
                                    packing,
                                    destination.key,
                                    lineId,
                                    limit,
                                ),
                            )
                        }
                    >
                        填余量
                    </Button>
                ) : null}
            </div>
        )
    }

    function canSplitParcel(
        destination: DeliveryDestination,
        parcel: DeliveryPackage | undefined,
    ) {
        if (!parcel || !parcel.items.length) return false
        if (effectivePacking.packages.length >= MAX_PACKING_PACKAGES) {
            return false
        }
        if (packingIndex.totalPackageItemLinks >= MAX_PACKING_ITEM_LINKS) {
            return false
        }
        if (
            destination.items.some(
                (entry) =>
                    !!balanceNote(
                        effectivePacking,
                        destination.key,
                        entry.delivery_line_id,
                    ),
            )
        ) {
            return false
        }
        if (parcel.items.length > 1) return true
        try {
            return compareDecimal(parcel.items[0].quantity, "1", 6) > 0
        } catch {
            return false
        }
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

    function applyBatchMerge(dests: readonly DeliveryDestination[]) {
        let next = packing
        for (const dest of dests) {
            if (dest.pending_address || dest.items.length <= 1) continue
            const hasSaved = next.packages.some(
                (row) => row.destination_key === dest.key,
            )
            const base = hasSaved
                ? next
                : {
                      ...next,
                      packages: [
                          ...next.packages,
                          ...effectivePacking.packages.filter(
                              (row) => row.destination_key === dest.key,
                          ),
                      ],
                  }
            next = mergeDestinationPackages(base, dest.key)
        }
        applyPacking(next)
    }

    const workbenchActiveDestKey =
        source.destinations.find((dest) => dest.key === activeAddressKey)
            ?.key ??
        source.destinations[0]?.key ??
        null

    const workbenchElement = (
        <PackingWorkbench
            idPrefix={id}
            source={source}
            packing={packing}
            effectivePacking={effectivePacking}
            index={packingIndex}
            activeAddressKey={activeAddressKey}
            lastCarrierUsed={lastCarrierUsed}
            disabled={disabled}
            inspectorMode={inspectorMode}
            compatibleTemplateCount={
                workbenchActiveDestKey
                    ? (compatibleDestinationsByDest.get(workbenchActiveDestKey)
                          ?.length ?? 0)
                    : 0
            }
            itemName={itemName}
            itemSku={itemSku}
            itemUnit={itemUnit}
            onSelectAddress={setActiveAddressKey}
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
            onOpenPasteTracking={(destKey) => setPasteTargetKeys([destKey])}
            onOpenApplyTemplate={(destKey) => setTemplateSourceDestKey(destKey)}
        />
    )

    return (
        <section
            id="fulfillment-packing-form"
            tabIndex={-1}
            className="@container/packing-table space-y-2.5 outline-none"
            aria-label="按地址登记发货包裹"
        >
            {draft.legacyTrackingNeedsAllocation ? (
                <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1 rounded-md bg-surface-sunken px-3 py-2 text-xs">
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

            <div
                className={cn(
                    "flex min-w-0 flex-wrap items-center justify-between gap-2 rounded-md border transition-colors",
                    checkedCount > 0
                        ? "min-h-9 border-info-border/70 bg-info-soft/50 px-2 py-1"
                        : "min-h-8 border-transparent px-0 py-0",
                )}
            >
                {checkedCount > 0 ? (
                    <>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已勾选 {checkedCount} 个地址
                            </span>
                            {checkedCount < filteredDestinations.length ? (
                                <Button
                                    id={`${id}-check-all`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() =>
                                        setCheckedForDestinations(
                                            filteredDestinations,
                                            true,
                                        )
                                    }
                                >
                                    全选 ({filteredDestinations.length})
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
                                placeholder="批量设物流公司"
                                aria-label="为已勾选地址批量设置物流公司"
                                className="w-40"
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
                                onClick={() =>
                                    setPasteTargetKeys(
                                        checkedDestinations.map((d) => d.key),
                                    )
                                }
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
                                批量合并包裹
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
                                onClick={() => {
                                    setBatchActionError(null)
                                    try {
                                        const materialized =
                                            checkedDestinations.reduce(
                                                (acc, dest) => {
                                                    const hasSaved =
                                                        acc.packages.some(
                                                            (row) =>
                                                                row.destination_key ===
                                                                dest.key,
                                                        )
                                                    if (hasSaved) return acc
                                                    return {
                                                        ...acc,
                                                        packages: [
                                                            ...acc.packages,
                                                            ...effectivePacking.packages.filter(
                                                                (row) =>
                                                                    row.destination_key ===
                                                                    dest.key,
                                                            ),
                                                        ],
                                                    }
                                                },
                                                packing,
                                            )
                                        const next =
                                            batchSplitDestinationsByItems(
                                                materialized,
                                                checkedDestinations.map(
                                                    (d) => d.key,
                                                ),
                                            )
                                        setEditingParcels(new Set())
                                        setSplittingParcelId(null)
                                        applyPacking(next)
                                    } catch (error) {
                                        setBatchActionError(
                                            error instanceof Error
                                                ? error.message
                                                : "批量按商品分开发失败",
                                        )
                                    }
                                }}
                            >
                                <ScissorsIcon aria-hidden="true" />
                                批量按品分开发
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
                                勾选项填余量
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
                                清空勾选项数量
                            </Button>
                        </div>
                    </>
                ) : (
                    <>
                        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                            <h3 className="text-body-compact font-semibold">
                                履约明细
                                {multiAddress && !showFilterTabs ? (
                                    <span className="num ml-1.5 text-xs font-normal text-muted-foreground">
                                        {source.destinations.length} 个地址
                                    </span>
                                ) : null}
                            </h3>
                            {showFilterTabs ? (
                                <>
                                    <Button
                                        id={`${id}-filter-all`}
                                        type="button"
                                        variant={
                                            filter === "all"
                                                ? "secondary"
                                                : "ghost"
                                        }
                                        aria-pressed={filter === "all"}
                                        size="xs"
                                        onClick={() => {
                                            setFilter("all")
                                            setPage(0)
                                        }}
                                    >
                                        全部{" "}
                                        <span className="num">
                                            {source.destinations.length}
                                        </span>
                                    </Button>
                                    <Button
                                        id={`${id}-issues`}
                                        type="button"
                                        variant={
                                            filter === "pending"
                                                ? "secondary"
                                                : "ghost"
                                        }
                                        aria-pressed={filter === "pending"}
                                        size="xs"
                                        onClick={() => {
                                            setFilter(
                                                filter === "pending"
                                                    ? "all"
                                                    : "pending",
                                            )
                                            setPage(0)
                                        }}
                                    >
                                        待填物流{" "}
                                        <span className="num">
                                            {pendingCount}
                                        </span>
                                    </Button>
                                    <Button
                                        id={`${id}-ready`}
                                        type="button"
                                        variant={
                                            filter === "ready"
                                                ? "secondary"
                                                : "ghost"
                                        }
                                        aria-pressed={filter === "ready"}
                                        size="xs"
                                        onClick={() => {
                                            setFilter(
                                                filter === "ready"
                                                    ? "all"
                                                    : "ready",
                                            )
                                            setPage(0)
                                        }}
                                    >
                                        已就绪{" "}
                                        <span className="num">
                                            {readyCount}
                                        </span>
                                    </Button>
                                </>
                            ) : null}
                            {showSearch ? (
                                <div className="relative min-w-28 flex-[1_1_11rem]">
                                    <SearchIcon
                                        aria-hidden="true"
                                        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                                    />
                                    <Input
                                        id={`${id}-search`}
                                        type="search"
                                        size="sm"
                                        aria-label="搜索商品、收货人、地址或物流单号"
                                        placeholder="搜索商品、地址或单号"
                                        className="pl-7"
                                        value={search}
                                        onChange={(event) => {
                                            setSearch(event.target.value)
                                            setPage(0)
                                        }}
                                    />
                                </div>
                            ) : null}
                        </div>

                        <div className="flex flex-wrap items-center gap-1">
                            {emptyCarrierParcelCount > 0 ? (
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
                                        {emptyCarrierParcelCount}
                                    </span>{" "}
                                    个包裹同用「{lastCarrierUsed}」
                                </Button>
                            ) : null}
                            {canUndo && onUndo ? (
                                <Button
                                    id={`${id}-undo`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    disabled={disabled}
                                    onClick={onUndo}
                                >
                                    <Undo2Icon aria-hidden="true" />
                                    撤销
                                </Button>
                            ) : null}
                            {fillableDestinations.length > 0 ? (
                                <Button
                                    id={`${id}-fill-all`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    disabled={disabled}
                                    onClick={() =>
                                        applyQuantitiesForDestinations(
                                            fillableDestinations,
                                            "fill",
                                        )
                                    }
                                >
                                    全量填入
                                </Button>
                            ) : null}
                            {!inspectorMode ? (
                                <>
                                    {resolvedView === "table" &&
                                    multiAddress &&
                                    source.destinations.some(
                                        (d) => d.items.length > 1,
                                    ) ? (
                                        <Button
                                            id={`${id}-toggle-compact`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={() => {
                                                setAllExpanded(isBulkCollapsed)
                                                setToggledDestKeys(new Set())
                                                setPage(0)
                                            }}
                                        >
                                            {isBulkCollapsed
                                                ? "展开全部商品"
                                                : "折叠为地址行"}
                                        </Button>
                                    ) : null}
                                    {canSwitchToWorkbench ? (
                                        <Button
                                            id={`${id}-toggle-view-mode`}
                                            type="button"
                                            variant={
                                                resolvedView === "workbench"
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            size="xs"
                                            onClick={() =>
                                                setViewMode(
                                                    resolvedView === "workbench"
                                                        ? "table"
                                                        : "workbench",
                                                )
                                            }
                                        >
                                            {resolvedView === "workbench" ? (
                                                <>
                                                    <ListIcon aria-hidden="true" />
                                                    列表视图
                                                </>
                                            ) : (
                                                <>
                                                    <LayoutGridIcon aria-hidden="true" />
                                                    装箱工作台
                                                </>
                                            )}
                                        </Button>
                                    ) : null}
                                    {resolvedView === "workbench" ||
                                    hasLargeDestination ? (
                                        <Button
                                            id={`${id}-open-precision`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={() =>
                                                setPrecisionOpen(true)
                                            }
                                        >
                                            <Maximize2Icon aria-hidden="true" />
                                            全屏精调
                                        </Button>
                                    ) : null}
                                    <Button
                                        id="fulfillment-packing-add-address"
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        disabled={disabled}
                                        onClick={() =>
                                            setAddressAction({ mode: "add" })
                                        }
                                    >
                                        <PlusIcon aria-hidden="true" />
                                        新增地址
                                    </Button>
                                    <FulfillmentPackageImport
                                        operationId={operation.operationId}
                                        source={source}
                                        packing={packing}
                                        itemName={(lineId) => itemName(lineId)}
                                        unit={itemUnit}
                                        disabled={disabled}
                                        size="xs"
                                        variant={
                                            multiAddress ? "outline" : "ghost"
                                        }
                                        onApply={(next) => {
                                            setEditingParcels(new Set())
                                            setSplittingParcelId(null)
                                            applyPacking(next)
                                        }}
                                    />
                                    {effectivePacking.packages.length > 0 ? (
                                        <Button
                                            id={`${id}-export-packing-list`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={() =>
                                                void handleExportPackingList()
                                            }
                                        >
                                            <DownloadIcon aria-hidden="true" />
                                            导出装箱单
                                        </Button>
                                    ) : null}
                                </>
                            ) : fullPageHref ? (
                                <Button
                                    id="fulfillment-packing-open-full"
                                    variant="ghost"
                                    size="xs"
                                    render={<Link href={fullPageHref} />}
                                >
                                    完整页调整
                                    <ArrowUpRightIcon
                                        aria-hidden="true"
                                        data-icon="inline-end"
                                    />
                                </Button>
                            ) : null}
                        </div>
                    </>
                )}
            </div>

            {batchActionError ? (
                <div
                    id={`${id}-batch-error`}
                    role="alert"
                    className="flex items-center justify-between gap-2 rounded-md border border-destructive/40 bg-destructive-soft/50 px-3 py-2 text-xs text-destructive-soft-foreground"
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

            {resolvedView === "workbench" && !precisionOpen ? (
                workbenchElement
            ) : resolvedView === "workbench" && precisionOpen ? (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-surface-sunken px-3 py-2 text-xs text-muted-foreground">
                    <span>正在全屏工作台进行装箱配平…</span>
                    <Button
                        id={`${id}-exit-precision-inline`}
                        type="button"
                        size="xs"
                        variant="outline"
                        onClick={() => setPrecisionOpen(false)}
                    >
                        返回页面视图
                    </Button>
                </div>
            ) : (
                <Table className="table-fixed [&_td]:px-2.5 [&_td]:py-3 [&_th]:bg-surface-sunken [&_th]:px-2.5 [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md">
                    <colgroup>
                        {showCheckboxes ? <col className="w-9" /> : null}
                        <col />
                        <col className="w-32 @[760px]/packing-table:w-36" />
                        <col className="w-[41%] @[900px]/packing-table:w-[39%]" />
                        {!inspectorMode ? (
                            <col className="w-28 @[760px]/packing-table:w-32" />
                        ) : null}
                    </colgroup>
                    <TableHeader className="bg-transparent [&_tr]:border-0">
                        <TableRow className="border-0 hover:bg-transparent">
                            {showCheckboxes ? (
                                <TableHead>
                                    <NativeCheckbox
                                        id={`${id}-check-visible`}
                                        aria-label="勾选当前页收货地址"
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
                                        onCheckedChange={(value) =>
                                            setCheckedForDestinations(
                                                visibleDestinations,
                                                value,
                                            )
                                        }
                                    />
                                </TableHead>
                            ) : null}
                            <TableHead>商品与收货地址</TableHead>
                            <TableHead className="whitespace-normal">
                                本次发货 / 待履约余量
                            </TableHead>
                            <TableHead>
                                物流公司与单号
                                <span
                                    className="ml-0.5 text-destructive"
                                    aria-hidden="true"
                                >
                                    *
                                </span>
                                <span className="sr-only">（必填）</span>
                            </TableHead>
                            {!inspectorMode ? (
                                <TableHead className="text-right">
                                    操作
                                </TableHead>
                            ) : null}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {visibleDestinations.flatMap((destination) => {
                            const destSeg = toAutomationIdSegment(
                                destination.key,
                            )
                            const parcels = effectivePacking.packages.filter(
                                (parcel) =>
                                    parcel.destination_key === destination.key,
                            )
                            const primaryParcel = parcels[0]
                            const splitAllowed = canSplitParcel(
                                destination,
                                primaryParcel,
                            )
                            const destAlerts =
                                addressAlertMessages.get(destination.key) ?? []
                            const hasDestError = destAlerts.length > 0
                            const dispatch = destinationDispatchItems(
                                packing,
                                destination,
                            )
                            const isZeroDestination =
                                dispatch.length > 0 &&
                                dispatch.every((entry) => {
                                    try {
                                        return (
                                            compareDecimal(
                                                entry.quantity,
                                                "0",
                                                6,
                                            ) === 0
                                        )
                                    } catch {
                                        return false
                                    }
                                })
                            const isTargetedByIssue = destination.items.some(
                                (item) =>
                                    allIssueTargets.has(
                                        `fulfillment-packing-${destSeg}-${toAutomationIdSegment(item.delivery_line_id)}-quantity`,
                                    ),
                            )
                            const singleItem = destination.items.length === 1
                            const rows: React.ReactNode[] = []

                            if (singleItem) {
                                const item = destination.items[0]
                                const name = itemName(item.delivery_line_id)
                                const sku = itemSku(item.delivery_line_id)
                                const addressLine = destination.pending_address
                                    ? "待补收货地址"
                                    : [
                                          destination.recipient,
                                          destination.phone,
                                          destination.address,
                                      ]
                                          .filter(Boolean)
                                          .join(" · ")

                                rows.push(
                                    <TableRow
                                        key={destination.key}
                                        tabIndex={-1}
                                        data-state={
                                            checkedKeys.has(destination.key)
                                                ? "selected"
                                                : undefined
                                        }
                                        className={cn(
                                            isZeroDestination && "opacity-60",
                                            hasDestError && "border-b-0",
                                        )}
                                    >
                                        {showCheckboxes ? (
                                            <TableCell className="align-top">
                                                <NativeCheckbox
                                                    id={`fulfillment-packing-select-address-${destSeg}`}
                                                    aria-label={`勾选 ${destination.recipient || "待补地址"}`}
                                                    checked={checkedKeys.has(
                                                        destination.key,
                                                    )}
                                                    disabled={disabled}
                                                    onCheckedChange={(value) =>
                                                        setCheckedForDestinations(
                                                            [destination],
                                                            value,
                                                        )
                                                    }
                                                />
                                            </TableCell>
                                        ) : null}
                                        <TableCell className="align-top whitespace-normal">
                                            <p className="wrap-anywhere font-medium text-foreground">
                                                {name}
                                            </p>
                                            {sku ? (
                                                <p className="num mt-0.5 text-xs text-muted-foreground">
                                                    {sku}
                                                </p>
                                            ) : null}
                                            <p className="mt-0.5 flex items-start gap-1 wrap-anywhere text-xs text-muted-foreground">
                                                <MapPinIcon
                                                    aria-hidden="true"
                                                    className="mt-0.5 size-3 shrink-0"
                                                />
                                                <span className="num">
                                                    {addressLine}
                                                </span>
                                            </p>
                                        </TableCell>
                                        <TableCell className="align-top whitespace-normal">
                                            {renderQuantityInput(
                                                destination,
                                                destSeg,
                                                item.delivery_line_id,
                                                0,
                                            )}
                                        </TableCell>
                                        <TableCell className="align-top whitespace-normal">
                                            {renderParcelCell(
                                                destination,
                                                destSeg,
                                                parcels,
                                            )}
                                        </TableCell>
                                        {!inspectorMode ? (
                                            <TableCell className="align-top text-right whitespace-nowrap">
                                                <div className="inline-flex items-center justify-end gap-0.5">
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
                                                            setAddressAction(
                                                                destination.pending_address
                                                                    ? {
                                                                          mode: "add",
                                                                      }
                                                                    : {
                                                                          mode: "edit",
                                                                          destination,
                                                                      },
                                                            )
                                                        }
                                                    >
                                                        {destination.pending_address
                                                            ? "补充地址"
                                                            : "调地址"}
                                                    </Button>
                                                    {multiAddress &&
                                                    !destination.pending_address ? (
                                                        <DropdownMenu>
                                                            <DropdownMenuTrigger
                                                                id={`fulfillment-packing-address-${destSeg}-more`}
                                                                render={
                                                                    <Button
                                                                        type="button"
                                                                        size="icon-xs"
                                                                        variant="ghost"
                                                                        aria-label="更多地址操作"
                                                                        disabled={
                                                                            disabled
                                                                        }
                                                                    />
                                                                }
                                                            >
                                                                <EllipsisIcon aria-hidden="true" />
                                                            </DropdownMenuTrigger>
                                                            <DropdownMenuContent align="end">
                                                                <DropdownMenuItem
                                                                    onClick={() =>
                                                                        setAddressAction(
                                                                            {
                                                                                mode: "delete",
                                                                                destination,
                                                                            },
                                                                        )
                                                                    }
                                                                >
                                                                    <Trash2Icon aria-hidden="true" />
                                                                    删除地址
                                                                </DropdownMenuItem>
                                                            </DropdownMenuContent>
                                                        </DropdownMenu>
                                                    ) : null}
                                                </div>
                                            </TableCell>
                                        ) : null}
                                    </TableRow>,
                                )
                            } else {
                                // 多品地址：默认按商品行独立填单号（水平对齐），支持一键合包与回切分开发
                                const activeDispatchCount = dispatch.filter(
                                    (entry) => {
                                        try {
                                            return (
                                                compareDecimal(
                                                    entry.quantity,
                                                    "0",
                                                    6,
                                                ) > 0
                                            )
                                        } catch {
                                            return false
                                        }
                                    },
                                ).length
                                const perItemMode =
                                    !destination.pending_address &&
                                    (parcels.length > 0
                                        ? isPerItemDestination(
                                              effectivePacking,
                                              destination.key,
                                          )
                                        : isZeroDestination)
                                const isMerged =
                                    !destination.pending_address &&
                                    isMergedDestination(
                                        effectivePacking,
                                        destination.key,
                                    )
                                const otherPackageCount =
                                    effectivePacking.packages.filter(
                                        (row) =>
                                            row.destination_key !==
                                            destination.key,
                                    ).length
                                const otherItemRows = effectivePacking.packages
                                    .filter(
                                        (row) =>
                                            row.destination_key !==
                                            destination.key,
                                    )
                                    .reduce(
                                        (sum, row) => sum + row.items.length,
                                        0,
                                    )
                                const canMerge =
                                    !destination.pending_address &&
                                    !isMerged &&
                                    activeDispatchCount > 1
                                const canSplitByItem =
                                    !destination.pending_address &&
                                    !perItemMode &&
                                    activeDispatchCount > 1 &&
                                    otherPackageCount + activeDispatchCount <=
                                        MAX_PACKING_PACKAGES &&
                                    otherItemRows + activeDispatchCount <=
                                        MAX_PACKING_ITEM_LINKS
                                const collapsed =
                                    isDestinationCollapsed(destination)
                                const compatibleCount =
                                    compatibleDestinationsByDest.get(
                                        destination.key,
                                    )?.length ?? 0

                                if (collapsed) {
                                    const totalDispatchQty = compactFixed(
                                        packingSum(
                                            dispatch.map(
                                                (entry) => entry.quantity,
                                            ),
                                        ),
                                    )
                                    const hasPartialDispatch =
                                        !isZeroDestination &&
                                        destination.items.some((item) => {
                                            const dQty =
                                                dispatch.find(
                                                    (entry) =>
                                                        entry.delivery_line_id ===
                                                        item.delivery_line_id,
                                                )?.quantity ?? "0"
                                            try {
                                                return (
                                                    compareDecimal(
                                                        dQty,
                                                        item.quantity,
                                                        6,
                                                    ) < 0
                                                )
                                            } catch {
                                                return false
                                            }
                                        })
                                    const destSummary =
                                        packingIndex.destSummary.get(
                                            destination.key,
                                        )
                                    const hasUnbalancedItems =
                                        !destination.pending_address &&
                                        destSummary != null &&
                                        destSummary.balancedItems <
                                            destSummary.activeItems
                                    const filledCount = parcels.filter((p) =>
                                        Boolean(p.tracking_no.trim()),
                                    ).length
                                    const previewLimit = 3
                                    const previewNames = destination.items
                                        .slice(0, previewLimit)
                                        .map((item, idx) =>
                                            itemName(
                                                item.delivery_line_id,
                                                idx,
                                            ),
                                        )
                                        .join("、")
                                    const itemSummaryText =
                                        destination.items.length > previewLimit
                                            ? `共 ${destination.items.length} 种：${previewNames} 等`
                                            : `共 ${destination.items.length} 种：${previewNames}`

                                    rows.push(
                                        <TableRow
                                            key={destination.key}
                                            tabIndex={-1}
                                            data-state={
                                                checkedKeys.has(destination.key)
                                                    ? "selected"
                                                    : undefined
                                            }
                                            className={cn(
                                                isZeroDestination &&
                                                    "opacity-60",
                                                hasDestError && "border-b-0",
                                            )}
                                        >
                                            {showCheckboxes ? (
                                                <TableCell className="align-top">
                                                    <NativeCheckbox
                                                        id={`fulfillment-packing-select-address-${destSeg}`}
                                                        aria-label={`勾选 ${destination.recipient || "待补地址"}`}
                                                        checked={checkedKeys.has(
                                                            destination.key,
                                                        )}
                                                        disabled={disabled}
                                                        onCheckedChange={(
                                                            value,
                                                        ) =>
                                                            setCheckedForDestinations(
                                                                [destination],
                                                                value,
                                                            )
                                                        }
                                                    />
                                                </TableCell>
                                            ) : null}
                                            <TableCell className="align-top whitespace-normal">
                                                <div className="flex items-start gap-1.5">
                                                    <Button
                                                        id={`fulfillment-packing-address-${destSeg}-toggle-expand`}
                                                        type="button"
                                                        size="icon-xs"
                                                        variant="ghost"
                                                        aria-expanded={false}
                                                        aria-label="展开商品明细"
                                                        title="展开商品明细"
                                                        className="mt-0.5 -ml-1 shrink-0"
                                                        onClick={() =>
                                                            toggleDestinationCollapsed(
                                                                destination.key,
                                                            )
                                                        }
                                                    >
                                                        <ChevronRightIcon aria-hidden="true" />
                                                    </Button>
                                                    <div className="min-w-0 flex-1 space-y-0.5">
                                                        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                                                            <span className="font-semibold text-foreground">
                                                                {destination.pending_address
                                                                    ? "待补收货地址"
                                                                    : destination.recipient}
                                                            </span>
                                                            {!destination.pending_address &&
                                                            destination.phone ? (
                                                                <span className="num text-muted-foreground select-all">
                                                                    {
                                                                        destination.phone
                                                                    }
                                                                </span>
                                                            ) : null}
                                                            {destination.pending_address ? (
                                                                <BusinessStatusBadge
                                                                    tone="warning"
                                                                    label="待补收货地址"
                                                                />
                                                            ) : isMerged ? (
                                                                <BusinessStatusBadge
                                                                    tone="info"
                                                                    label="已合包 · 1 个包裹"
                                                                />
                                                            ) : parcels.length >
                                                              1 ? (
                                                                <BusinessStatusBadge
                                                                    tone="neutral"
                                                                    label={`${parcels.length} 个包裹`}
                                                                />
                                                            ) : null}
                                                        </div>
                                                        {!destination.pending_address &&
                                                        destination.address ? (
                                                            <p className="flex items-start gap-1 wrap-anywhere text-xs text-muted-foreground">
                                                                <MapPinIcon
                                                                    aria-hidden="true"
                                                                    className="mt-0.5 size-3 shrink-0"
                                                                />
                                                                <span>
                                                                    {
                                                                        destination.address
                                                                    }
                                                                </span>
                                                            </p>
                                                        ) : null}
                                                        <p className="num wrap-anywhere text-tiny text-muted-foreground">
                                                            {itemSummaryText}
                                                        </p>
                                                    </div>
                                                </div>
                                            </TableCell>
                                            <TableCell className="align-top whitespace-normal">
                                                <div className="space-y-0.5 text-xs">
                                                    <p className="num font-medium text-foreground">
                                                        {activeDispatchCount}/
                                                        {
                                                            destination.items
                                                                .length
                                                        }{" "}
                                                        种 · 共{" "}
                                                        {totalDispatchQty} 件
                                                    </p>
                                                    {isZeroDestination ? (
                                                        <p className="text-tiny text-muted-foreground">
                                                            本次不发货
                                                        </p>
                                                    ) : hasUnbalancedItems ? (
                                                        <p className="text-tiny text-warning-soft-foreground">
                                                            分箱待配平
                                                        </p>
                                                    ) : hasPartialDispatch ? (
                                                        <p className="text-tiny text-muted-foreground">
                                                            部分发货
                                                        </p>
                                                    ) : null}
                                                </div>
                                            </TableCell>
                                            <TableCell className="align-top whitespace-normal">
                                                {parcels.length <= 3 ? (
                                                    renderParcelCell(
                                                        destination,
                                                        destSeg,
                                                        parcels,
                                                    )
                                                ) : (
                                                    <div
                                                        id={`fulfillment-packing-address-${destSeg}-logistics`}
                                                        tabIndex={-1}
                                                        className="space-y-1.5 outline-none"
                                                    >
                                                        <p className="num text-xs text-muted-foreground">
                                                            {parcels.length}{" "}
                                                            个包裹 · 已填{" "}
                                                            {filledCount}/
                                                            {parcels.length}{" "}
                                                            单号
                                                        </p>
                                                        <div className="flex flex-wrap items-center gap-1">
                                                            <Button
                                                                id={`fulfillment-packing-address-${destSeg}-expand-parcels`}
                                                                type="button"
                                                                size="xs"
                                                                variant="outline"
                                                                onClick={() =>
                                                                    ensureDestinationExpanded(
                                                                        destination.key,
                                                                    )
                                                                }
                                                            >
                                                                展开填写
                                                            </Button>
                                                            {!inspectorMode ? (
                                                                <Button
                                                                    id={`fulfillment-packing-address-${destSeg}-parcel-workbench`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="ghost"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        setFocusedWorkbenchDestKey(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    拆并装箱
                                                                </Button>
                                                            ) : null}
                                                        </div>
                                                    </div>
                                                )}
                                            </TableCell>
                                            {!inspectorMode ? (
                                                <TableCell className="align-top text-right whitespace-nowrap">
                                                    <div className="inline-flex items-center justify-end gap-0.5">
                                                        {!destination.pending_address ? (
                                                            <Button
                                                                id={`fulfillment-packing-address-${destSeg}-workbench`}
                                                                type="button"
                                                                size="xs"
                                                                variant="ghost"
                                                                disabled={
                                                                    disabled
                                                                }
                                                                onClick={() =>
                                                                    setFocusedWorkbenchDestKey(
                                                                        destination.key,
                                                                    )
                                                                }
                                                            >
                                                                拆并装箱
                                                            </Button>
                                                        ) : null}
                                                        <DropdownMenu>
                                                            <DropdownMenuTrigger
                                                                id={`fulfillment-packing-address-${destSeg}-more`}
                                                                render={
                                                                    <Button
                                                                        type="button"
                                                                        size="icon-xs"
                                                                        variant="ghost"
                                                                        aria-label="更多地址操作"
                                                                        disabled={
                                                                            disabled
                                                                        }
                                                                    />
                                                                }
                                                            >
                                                                <EllipsisIcon aria-hidden="true" />
                                                            </DropdownMenuTrigger>
                                                            <DropdownMenuContent align="end">
                                                                <DropdownMenuItem
                                                                    id={`fulfillment-packing-address-${destSeg}-more-expand`}
                                                                    onClick={() =>
                                                                        ensureDestinationExpanded(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    展开商品明细
                                                                </DropdownMenuItem>
                                                                {canMerge ? (
                                                                    <DropdownMenuItem
                                                                        id={`fulfillment-packing-address-${destSeg}-more-merge`}
                                                                        onClick={() =>
                                                                            handleMergeDestination(
                                                                                destination.key,
                                                                            )
                                                                        }
                                                                    >
                                                                        <LayersIcon aria-hidden="true" />
                                                                        合并为一个包裹
                                                                    </DropdownMenuItem>
                                                                ) : null}
                                                                {canSplitByItem ? (
                                                                    <DropdownMenuItem
                                                                        id={`fulfillment-packing-address-${destSeg}-more-split-by-item`}
                                                                        onClick={() =>
                                                                            handleSplitByItems(
                                                                                destination.key,
                                                                            )
                                                                        }
                                                                    >
                                                                        <ScissorsIcon aria-hidden="true" />
                                                                        按商品分开发
                                                                    </DropdownMenuItem>
                                                                ) : null}
                                                                {!destination.pending_address &&
                                                                compatibleCount >
                                                                    0 ? (
                                                                    <DropdownMenuItem
                                                                        id={`fulfillment-packing-address-${destSeg}-more-apply-template`}
                                                                        onClick={() =>
                                                                            setTemplateSourceDestKey(
                                                                                destination.key,
                                                                            )
                                                                        }
                                                                    >
                                                                        <CopyIcon aria-hidden="true" />
                                                                        套用分箱方案到同品地址
                                                                    </DropdownMenuItem>
                                                                ) : null}
                                                                <DropdownMenuItem
                                                                    id={`fulfillment-packing-address-${destSeg}-more-edit`}
                                                                    onClick={() =>
                                                                        setAddressAction(
                                                                            destination.pending_address
                                                                                ? {
                                                                                      mode: "add",
                                                                                  }
                                                                                : {
                                                                                      mode: "edit",
                                                                                      destination,
                                                                                  },
                                                                        )
                                                                    }
                                                                >
                                                                    {destination.pending_address
                                                                        ? "补充地址"
                                                                        : "调整地址"}
                                                                </DropdownMenuItem>
                                                                {!destination.pending_address ? (
                                                                    <DropdownMenuItem
                                                                        id={`fulfillment-packing-address-${destSeg}-more-delete`}
                                                                        onClick={() =>
                                                                            setAddressAction(
                                                                                {
                                                                                    mode: "delete",
                                                                                    destination,
                                                                                },
                                                                            )
                                                                        }
                                                                    >
                                                                        <Trash2Icon aria-hidden="true" />
                                                                        删除地址
                                                                    </DropdownMenuItem>
                                                                ) : null}
                                                            </DropdownMenuContent>
                                                        </DropdownMenu>
                                                    </div>
                                                </TableCell>
                                            ) : null}
                                        </TableRow>,
                                    )
                                } else {
                                    rows.push(
                                        <TableRow
                                            key={`${destination.key}-header`}
                                            className="bg-surface-sunken/70 hover:bg-surface-sunken/70"
                                        >
                                            {showCheckboxes ? (
                                                <TableCell className="align-middle">
                                                    <NativeCheckbox
                                                        id={`fulfillment-packing-select-address-${destSeg}`}
                                                        aria-label={`勾选 ${destination.recipient || "待补地址"}`}
                                                        checked={checkedKeys.has(
                                                            destination.key,
                                                        )}
                                                        disabled={disabled}
                                                        onCheckedChange={(
                                                            value,
                                                        ) =>
                                                            setCheckedForDestinations(
                                                                [destination],
                                                                value,
                                                            )
                                                        }
                                                    />
                                                </TableCell>
                                            ) : null}
                                            <TableCell
                                                colSpan={
                                                    colSpan -
                                                    (showCheckboxes ? 1 : 0)
                                                }
                                                className="py-2 whitespace-normal"
                                            >
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs">
                                                        {multiAddress ? (
                                                            <Button
                                                                id={`fulfillment-packing-address-${destSeg}-toggle-expand`}
                                                                type="button"
                                                                size="icon-xs"
                                                                variant="ghost"
                                                                aria-expanded={
                                                                    true
                                                                }
                                                                aria-label="折叠商品明细"
                                                                title="折叠商品明细"
                                                                className="-ml-1 shrink-0"
                                                                onClick={() =>
                                                                    toggleDestinationCollapsed(
                                                                        destination.key,
                                                                    )
                                                                }
                                                            >
                                                                <ChevronDownIcon aria-hidden="true" />
                                                            </Button>
                                                        ) : null}
                                                        <span className="inline-flex items-center gap-1 font-semibold text-foreground">
                                                            <MapPinIcon
                                                                aria-hidden="true"
                                                                className="size-3.5 shrink-0 text-muted-foreground"
                                                            />
                                                            {destination.pending_address
                                                                ? "待补收货地址"
                                                                : destination.recipient}
                                                        </span>
                                                        {!destination.pending_address &&
                                                        destination.phone ? (
                                                            <span className="num text-muted-foreground select-all">
                                                                {
                                                                    destination.phone
                                                                }
                                                            </span>
                                                        ) : null}
                                                        {!destination.pending_address &&
                                                        destination.address ? (
                                                            <span className="wrap-anywhere text-muted-foreground">
                                                                {
                                                                    destination.address
                                                                }
                                                            </span>
                                                        ) : null}
                                                        <span className="num text-tiny text-muted-foreground">
                                                            共{" "}
                                                            {
                                                                destination
                                                                    .items
                                                                    .length
                                                            }{" "}
                                                            种商品
                                                        </span>
                                                        {isMerged ? (
                                                            <BusinessStatusBadge
                                                                tone="info"
                                                                label="已合包 · 1 个包裹"
                                                            />
                                                        ) : null}
                                                    </div>
                                                    {!inspectorMode ? (
                                                        <div className="flex flex-wrap items-center gap-1">
                                                            {!destination.pending_address ? (
                                                                <Button
                                                                    id={`fulfillment-packing-address-${destSeg}-workbench`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="ghost"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        setFocusedWorkbenchDestKey(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    拆并装箱
                                                                </Button>
                                                            ) : null}
                                                            {!destination.pending_address &&
                                                            multiAddress &&
                                                            parcels.length >=
                                                                2 &&
                                                            compatibleCount >
                                                                0 ? (
                                                                <Button
                                                                    id={`fulfillment-packing-address-${destSeg}-apply-template`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="outline"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        setTemplateSourceDestKey(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    套用到同品 (
                                                                    <span className="num">
                                                                        {
                                                                            compatibleCount
                                                                        }
                                                                    </span>
                                                                    )
                                                                </Button>
                                                            ) : null}
                                                            {canMerge ? (
                                                                <Button
                                                                    id={`fulfillment-packing-address-${destSeg}-merge`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="ghost"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        handleMergeDestination(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    <LayersIcon aria-hidden="true" />
                                                                    合并为一个包裹
                                                                </Button>
                                                            ) : null}
                                                            {canSplitByItem ? (
                                                                <Button
                                                                    id={`fulfillment-packing-address-${destSeg}-split-by-item`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="ghost"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        handleSplitByItems(
                                                                            destination.key,
                                                                        )
                                                                    }
                                                                >
                                                                    <ScissorsIcon aria-hidden="true" />
                                                                    按商品分开发
                                                                </Button>
                                                            ) : null}
                                                            {isMerged &&
                                                            primaryParcel &&
                                                            splitAllowed ? (
                                                                <Button
                                                                    id={`fulfillment-packing-package-${toAutomationIdSegment(primaryParcel.id)}-split`}
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="ghost"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        setSplittingParcelId(
                                                                            primaryParcel.id,
                                                                        )
                                                                    }
                                                                >
                                                                    按数量拆分
                                                                </Button>
                                                            ) : null}
                                                            <Button
                                                                id={
                                                                    !multiAddress
                                                                        ? "fulfillment-packing-edit-address"
                                                                        : `fulfillment-packing-edit-address-${destSeg}`
                                                                }
                                                                type="button"
                                                                size="xs"
                                                                variant="ghost"
                                                                disabled={
                                                                    disabled
                                                                }
                                                                onClick={() =>
                                                                    setAddressAction(
                                                                        destination.pending_address
                                                                            ? {
                                                                                  mode: "add",
                                                                              }
                                                                            : {
                                                                                  mode: "edit",
                                                                                  destination,
                                                                              },
                                                                    )
                                                                }
                                                            >
                                                                {destination.pending_address
                                                                    ? "补充地址"
                                                                    : "调整地址"}
                                                            </Button>
                                                            {multiAddress &&
                                                            !destination.pending_address ? (
                                                                <Button
                                                                    id={`fulfillment-packing-delete-address-${destSeg}`}
                                                                    type="button"
                                                                    size="icon-xs"
                                                                    variant="ghost"
                                                                    aria-label="删除收货地址"
                                                                    title="删除收货地址"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    onClick={() =>
                                                                        setAddressAction(
                                                                            {
                                                                                mode: "delete",
                                                                                destination,
                                                                            },
                                                                        )
                                                                    }
                                                                >
                                                                    <Trash2Icon aria-hidden="true" />
                                                                </Button>
                                                            ) : null}
                                                        </div>
                                                    ) : null}
                                                </div>
                                            </TableCell>
                                        </TableRow>,
                                    )

                                    destination.items.forEach(
                                        (item, itemIdx) => {
                                            const isFirst = itemIdx === 0
                                            const isLast =
                                                itemIdx ===
                                                destination.items.length - 1
                                            const name = itemName(
                                                item.delivery_line_id,
                                                itemIdx,
                                            )
                                            const sku = itemSku(
                                                item.delivery_line_id,
                                            )
                                            const lineParcels = perItemMode
                                                ? parcels.filter(
                                                      (parcel) =>
                                                          parcel.items[0]
                                                              ?.delivery_line_id ===
                                                          item.delivery_line_id,
                                                  )
                                                : []
                                            const singleLineParcel =
                                                lineParcels.length === 1
                                                    ? lineParcels[0]
                                                    : undefined
                                            const lineCanSplit =
                                                Boolean(singleLineParcel) &&
                                                canSplitParcel(
                                                    destination,
                                                    singleLineParcel,
                                                )
                                            const lineDispatchQty =
                                                dispatch.find(
                                                    (entry) =>
                                                        entry.delivery_line_id ===
                                                        item.delivery_line_id,
                                                )?.quantity ?? "0"
                                            let lineZero = false
                                            try {
                                                lineZero =
                                                    compareDecimal(
                                                        lineDispatchQty,
                                                        "0",
                                                        6,
                                                    ) === 0
                                            } catch {
                                                lineZero = false
                                            }

                                            rows.push(
                                                <TableRow
                                                    key={`${destination.key}:${item.delivery_line_id}`}
                                                    className={cn(
                                                        (isZeroDestination ||
                                                            (perItemMode &&
                                                                lineZero)) &&
                                                            "opacity-60",
                                                        isLast &&
                                                            hasDestError &&
                                                            "border-b-0",
                                                    )}
                                                >
                                                    {showCheckboxes ? (
                                                        <TableCell />
                                                    ) : null}
                                                    <TableCell className="align-top whitespace-normal">
                                                        <p className="wrap-anywhere font-medium text-foreground">
                                                            {name}
                                                        </p>
                                                        {sku ? (
                                                            <p className="num mt-0.5 text-xs text-muted-foreground">
                                                                {sku}
                                                            </p>
                                                        ) : null}
                                                    </TableCell>
                                                    <TableCell className="align-top whitespace-normal">
                                                        {renderQuantityInput(
                                                            destination,
                                                            destSeg,
                                                            item.delivery_line_id,
                                                            itemIdx,
                                                        )}
                                                    </TableCell>
                                                    {perItemMode ? (
                                                        <TableCell className="align-top whitespace-normal">
                                                            {renderLineParcelCell(
                                                                destination,
                                                                destSeg,
                                                                item,
                                                                lineParcels,
                                                                isFirst,
                                                            )}
                                                        </TableCell>
                                                    ) : isFirst ? (
                                                        <TableCell
                                                            rowSpan={
                                                                destination
                                                                    .items
                                                                    .length
                                                            }
                                                            className="align-top whitespace-normal"
                                                        >
                                                            {renderParcelCell(
                                                                destination,
                                                                destSeg,
                                                                parcels,
                                                            )}
                                                        </TableCell>
                                                    ) : null}
                                                    {!inspectorMode ? (
                                                        perItemMode ? (
                                                            <TableCell className="align-top text-right whitespace-nowrap">
                                                                {lineCanSplit &&
                                                                singleLineParcel ? (
                                                                    <Button
                                                                        id={`fulfillment-packing-package-${toAutomationIdSegment(singleLineParcel.id)}-split`}
                                                                        type="button"
                                                                        size="xs"
                                                                        variant="ghost"
                                                                        disabled={
                                                                            disabled
                                                                        }
                                                                        onClick={() =>
                                                                            setSplitLineTarget(
                                                                                {
                                                                                    destKey:
                                                                                        destination.key,
                                                                                    lineId: item.delivery_line_id,
                                                                                    totalQuantity:
                                                                                        singleLineParcel
                                                                                            .items[0]!
                                                                                            .quantity,
                                                                                    sourceParcelId:
                                                                                        singleLineParcel.id,
                                                                                },
                                                                            )
                                                                        }
                                                                    >
                                                                        <ScissorsIcon aria-hidden="true" />
                                                                        拆多单号
                                                                    </Button>
                                                                ) : lineParcels.length >
                                                                  1 ? (
                                                                    <span className="num text-xs text-muted-foreground">
                                                                        {
                                                                            lineParcels.length
                                                                        }{" "}
                                                                        个包裹
                                                                    </span>
                                                                ) : null}
                                                            </TableCell>
                                                        ) : isFirst ? (
                                                            <TableCell
                                                                rowSpan={
                                                                    destination
                                                                        .items
                                                                        .length
                                                                }
                                                                className="align-top text-right whitespace-nowrap"
                                                            >
                                                                {isMerged &&
                                                                canSplitByItem ? (
                                                                    <Button
                                                                        id={`fulfillment-packing-address-${destSeg}-split-inline`}
                                                                        type="button"
                                                                        size="xs"
                                                                        variant="ghost"
                                                                        disabled={
                                                                            disabled
                                                                        }
                                                                        onClick={() =>
                                                                            handleSplitByItems(
                                                                                destination.key,
                                                                            )
                                                                        }
                                                                    >
                                                                        改分开发
                                                                    </Button>
                                                                ) : (
                                                                    <span className="num text-xs text-muted-foreground">
                                                                        {parcels.length >
                                                                        1
                                                                            ? `${parcels.length} 个包裹`
                                                                            : "—"}
                                                                    </span>
                                                                )}
                                                            </TableCell>
                                                        ) : null
                                                    ) : null}
                                                </TableRow>,
                                            )
                                        },
                                    )
                                }
                            }

                            if (hasDestError || isTargetedByIssue) {
                                const showErrorStrip = destAlerts.length > 0
                                if (showErrorStrip) {
                                    rows.push(
                                        <TableRow
                                            key={`${destination.key}-risk`}
                                            className="hover:bg-transparent"
                                        >
                                            <TableCell
                                                colSpan={colSpan}
                                                className="pt-0 pb-2 whitespace-normal"
                                            >
                                                <div
                                                    id={`fulfillment-packing-address-${destSeg}-issues`}
                                                    className="flex items-start gap-1.5 rounded-r-md border-l-2 border-l-destructive bg-destructive-soft/50 px-2.5 py-1.5 text-xs text-destructive-soft-foreground"
                                                >
                                                    <TriangleAlertIcon
                                                        aria-hidden="true"
                                                        className="mt-0.5 size-3.5 shrink-0"
                                                    />
                                                    <span className="wrap-anywhere">
                                                        {destAlerts.join("；")}
                                                    </span>
                                                </div>
                                            </TableCell>
                                        </TableRow>,
                                    )
                                }
                            }

                            return rows
                        })}
                        {!visibleDestinations.length ? (
                            <TableRow>
                                <TableCell
                                    colSpan={colSpan}
                                    className="py-4 text-center text-xs text-muted-foreground"
                                >
                                    没有符合条件的履约明细
                                </TableCell>
                            </TableRow>
                        ) : null}
                    </TableBody>
                    {showFooter ? (
                        <TableFooter className="border-0 bg-transparent">
                            <TableRow className="border-0 hover:bg-transparent">
                                <TableCell
                                    colSpan={colSpan}
                                    className="rounded-md bg-surface-sunken whitespace-normal"
                                >
                                    <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                        <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                                            <span>
                                                整单合计 ·{" "}
                                                <span className="num">
                                                    {quantities
                                                        ? `本次 ${quantities.lineCount} 行 · 总数量 ${quantities.total}`
                                                        : `共 ${source.destinations.length} 个地址`}
                                                </span>
                                            </span>
                                            {isFiltered ? (
                                                <span className="text-tiny text-muted-foreground">
                                                    （当前显示{" "}
                                                    <span className="num">
                                                        {
                                                            filteredDestinations.length
                                                        }{" "}
                                                        /{" "}
                                                        {
                                                            source.destinations
                                                                .length
                                                        }
                                                    </span>{" "}
                                                    个地址，合计按整单）
                                                </span>
                                            ) : null}
                                        </div>
                                        {showPagination ? (
                                            <div className="flex items-center gap-1">
                                                <Button
                                                    id={`${id}-previous`}
                                                    type="button"
                                                    size="icon-xs"
                                                    variant="ghost"
                                                    aria-label="上一页"
                                                    disabled={currentPage === 0}
                                                    onClick={() =>
                                                        setPage(currentPage - 1)
                                                    }
                                                >
                                                    <ChevronLeftIcon aria-hidden="true" />
                                                </Button>
                                                <span className="num">
                                                    {currentPage + 1} /{" "}
                                                    {pageCount}
                                                </span>
                                                <Button
                                                    id={`${id}-next`}
                                                    type="button"
                                                    size="icon-xs"
                                                    variant="ghost"
                                                    aria-label="下一页"
                                                    disabled={
                                                        currentPage + 1 >=
                                                        pageCount
                                                    }
                                                    onClick={() =>
                                                        setPage(currentPage + 1)
                                                    }
                                                >
                                                    <ChevronRightIcon aria-hidden="true" />
                                                </Button>
                                            </div>
                                        ) : null}
                                    </div>
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    ) : null}
                </Table>
            )}

            {!inspectorMode && addressAction ? (
                <FulfillmentAddressDialog
                    key={`${addressAction.mode}-${addressAction.mode === "add" ? "new" : addressAction.destination.key}`}
                    operationId={operation.operationId}
                    action={addressAction}
                    hasUnsavedChanges={dirty}
                    onSaved={reloadAddresses}
                    onClose={() => setAddressAction(null)}
                />
            ) : null}

            {!inspectorMode && splittingParcel ? (
                <FulfillmentPackageSplit
                    key={splittingParcel.id}
                    packing={withMaterializedDestination(
                        splittingParcel.destination_key,
                    )}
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
                    onApply={(next) => {
                        setEditingParcels(new Set())
                        applyPacking(next)
                    }}
                    onClose={() => setSplittingParcelId(null)}
                />
            ) : null}

            {!inspectorMode && splitLineTarget ? (
                <PackingSplitLineDialog
                    key={`${splitLineTarget.destKey}:${splitLineTarget.lineId}`}
                    packing={withMaterializedDestination(
                        splitLineTarget.destKey,
                    )}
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

            {!inspectorMode && pasteTargetKeys ? (
                <PackingPasteTrackingDialog
                    packing={pasteTargetKeys.reduce((acc, key) => {
                        const hasSaved = acc.packages.some(
                            (row) => row.destination_key === key,
                        )
                        if (hasSaved) return acc
                        return {
                            ...acc,
                            packages: [
                                ...acc.packages,
                                ...effectivePacking.packages.filter(
                                    (row) => row.destination_key === key,
                                ),
                            ],
                        }
                    }, packing)}
                    source={source}
                    targetDestKeys={pasteTargetKeys}
                    parcelNumbers={parcelGlobalIndex}
                    disabled={disabled}
                    onApply={applyPacking}
                    onClose={() => setPasteTargetKeys(null)}
                />
            ) : null}

            {precisionOpen ? (
                <Dialog open={precisionOpen} onOpenChange={setPrecisionOpen}>
                    <DialogContent
                        size="full"
                        scroll="body"
                        closeButtonId={`${id}-precision-close`}
                        className="flex flex-col"
                    >
                        <DialogHeader>
                            <DialogTitle className="num">
                                装箱配平工作台（{source.destinations.length}{" "}
                                个地址 · {packingIndex.totalItemRows} 项商品）
                            </DialogTitle>
                            <DialogDescription>
                                支持左侧勾选部分商品打成新包或装入已有包、右侧扫码回车连打单号，修改实时同步到当前任务草稿。
                            </DialogDescription>
                        </DialogHeader>
                        <DialogBody className="flex min-h-0 flex-1 flex-col">
                            {workbenchElement}
                        </DialogBody>
                        <DialogFooter>
                            <Button
                                id={`${id}-precision-done`}
                                type="button"
                                size="sm"
                                onClick={() => setPrecisionOpen(false)}
                            >
                                完成精调
                            </Button>
                        </DialogFooter>
                    </DialogContent>
                </Dialog>
            ) : null}

            {focusedWorkbenchDestKey ? (
                <Dialog
                    open={Boolean(focusedWorkbenchDestKey)}
                    onOpenChange={(open) => {
                        if (!open) setFocusedWorkbenchDestKey(null)
                    }}
                >
                    <DialogContent
                        size="full"
                        scroll="body"
                        closeButtonId={`${id}-single-wb-close`}
                        className="flex flex-col"
                    >
                        <DialogHeader>
                            <DialogTitle className="num">
                                单地址拆并装箱 ·{" "}
                                {(() => {
                                    const dest = source.destinations.find(
                                        (d) =>
                                            d.key === focusedWorkbenchDestKey,
                                    )
                                    if (!dest) return "收货地址"
                                    return dest.pending_address
                                        ? "待补收货地址"
                                        : `${dest.recipient || "收货地址"}（${dest.items.length} 种商品）`
                                })()}
                            </DialogTitle>
                            <DialogDescription>
                                支持左侧勾选部分商品打成新包或装入已有包、右侧扫码回车连打单号，修改实时同步到当前任务草稿。
                            </DialogDescription>
                        </DialogHeader>
                        <DialogBody className="flex min-h-0 flex-1 flex-col">
                            <PackingWorkbench
                                idPrefix={`${id}-single-wb`}
                                source={source}
                                packing={packing}
                                effectivePacking={effectivePacking}
                                index={packingIndex}
                                activeAddressKey={focusedWorkbenchDestKey}
                                lastCarrierUsed={lastCarrierUsed}
                                disabled={disabled}
                                inspectorMode={inspectorMode}
                                singleAddressMode={true}
                                compatibleTemplateCount={
                                    compatibleDestinationsByDest.get(
                                        focusedWorkbenchDestKey,
                                    )?.length ?? 0
                                }
                                itemName={itemName}
                                itemSku={itemSku}
                                itemUnit={itemUnit}
                                onSelectAddress={setFocusedWorkbenchDestKey}
                                onCommitPacking={applyPacking}
                                onSetLastCarrierUsed={setLastCarrierUsed}
                                onOpenAddressAction={setAddressAction}
                                onOpenSplitLine={(
                                    destKey,
                                    lineId,
                                    totalQty,
                                    sourceParcelId,
                                ) =>
                                    setSplitLineTarget({
                                        destKey,
                                        lineId,
                                        totalQuantity: totalQty,
                                        sourceParcelId,
                                    })
                                }
                                onOpenSplitParcel={(parcelId) =>
                                    setSplittingParcelId(parcelId)
                                }
                                onOpenPasteTracking={(destKey) =>
                                    setPasteTargetKeys([destKey])
                                }
                                onOpenApplyTemplate={(destKey) =>
                                    setTemplateSourceDestKey(destKey)
                                }
                            />
                        </DialogBody>
                        <DialogFooter>
                            <Button
                                id={`${id}-single-wb-done`}
                                type="button"
                                size="sm"
                                onClick={() => setFocusedWorkbenchDestKey(null)}
                            >
                                完成本地址装箱
                            </Button>
                        </DialogFooter>
                    </DialogContent>
                </Dialog>
            ) : null}

            {!inspectorMode && templateSourceDestKey ? (
                <PackingApplyTemplateDialog
                    key={templateSourceDestKey}
                    packing={withMaterializedDestination(templateSourceDestKey)}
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
                        setEditingParcels(new Set())
                        setSplittingParcelId(null)
                        applyPacking(next)
                    }}
                    onClose={() => setTemplateSourceDestKey(null)}
                />
            ) : null}
        </section>
    )
}

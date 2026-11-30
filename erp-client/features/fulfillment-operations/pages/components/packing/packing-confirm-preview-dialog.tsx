"use client"

import { useMemo, useState } from "react"
import { DownloadIcon } from "lucide-react"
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
import { LoadingButton } from "@/components/ui/loading-button"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { downloadBlob } from "@/lib/download-blob"
import {
    compactFixed,
    compareDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import {
    packingSum,
    type DeliveryAddressSnapshot,
    type DeliveryPacking,
} from "../../../lib/delivery-packing"
import { packingQuantity } from "../../../lib/packing-allocation"
import { buildPackingIndex, packingLineKey } from "../../../lib/packing-index"
import { exportPackingListWorkbook } from "../../../lib/packing-import"
import type { FulfillmentOperation } from "../../../types"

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
    const [exporting, setExporting] = useState(false)

    const prefix = "fulfillment-packing-confirm-preview"
    const index = useMemo(
        () => buildPackingIndex(packing, source),
        [packing, source],
    )

    const itemMap = useMemo(
        () => new Map(operation.lines.map((line) => [line.lineId, line])),
        [operation.lines],
    )
    const itemName = (lineId: string) =>
        itemMap.get(lineId)?.itemName || "商品名称未提供"
    const itemSku = (lineId: string) => itemMap.get(lineId)?.skuCode || ""
    const itemUnit = (lineId: string) => itemMap.get(lineId)?.unitName || ""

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
                                按包裹核对 ({packing.packages.length})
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
                                按商品核对 ({summary.totalSkus})
                            </Button>
                        </div>
                        <span className="num text-xs text-muted-foreground">
                            涉及 {source.destinations.length} 个地址 · 共{" "}
                            {index.totalPackageItemLinks} 条箱内明细
                        </span>
                    </div>

                    {view === "parcels" ? (
                        <div className="max-h-[48dvh] overflow-auto rounded-md border">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>包裹</TableHead>
                                        <TableHead>收货地址</TableHead>
                                        <TableHead>承运商与单号</TableHead>
                                        <TableHead>箱内商品明细</TableHead>
                                        <TableHead className="text-right">
                                            操作
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {packing.packages.map((parcel, idx) => {
                                        const parcelNo =
                                            index.parcelGlobalIndex.get(
                                                parcel.id,
                                            ) ?? idx + 1
                                        const dest = source.destinations.find(
                                            (row) =>
                                                row.key ===
                                                parcel.destination_key,
                                        )
                                        const totalQty = parcel.items.length
                                            ? compactFixed(
                                                  packingSum(
                                                      parcel.items.map(
                                                          (entry) =>
                                                              entry.quantity,
                                                      ),
                                                  ),
                                              )
                                            : "0"
                                        return (
                                            <TableRow key={parcel.id}>
                                                <TableCell className="num align-top whitespace-nowrap font-medium">
                                                    包裹 #{parcelNo}
                                                </TableCell>
                                                <TableCell className="min-w-40 align-top whitespace-normal">
                                                    <p className="font-medium">
                                                        {dest?.recipient ||
                                                            "待补地址"}
                                                    </p>
                                                    <p className="text-xs text-muted-foreground">
                                                        {dest?.address}
                                                    </p>
                                                </TableCell>
                                                <TableCell className="align-top whitespace-nowrap">
                                                    <p>{parcel.carrier}</p>
                                                    <p className="num text-xs text-muted-foreground">
                                                        {parcel.tracking_no}
                                                    </p>
                                                </TableCell>
                                                <TableCell className="min-w-64 align-top whitespace-normal">
                                                    <p className="num text-xs">
                                                        {parcel.items.length} 种
                                                        · 共 {totalQty} 件：
                                                        {parcel.items
                                                            .slice(0, 6)
                                                            .map(
                                                                (entry) =>
                                                                    `${itemName(entry.delivery_line_id)} ×${packingQuantity(entry.quantity)}`,
                                                            )
                                                            .join("、")}
                                                        {parcel.items.length > 6
                                                            ? ` … 等 ${parcel.items.length} 项`
                                                            : ""}
                                                    </p>
                                                </TableCell>
                                                <TableCell className="align-top text-right whitespace-nowrap">
                                                    <Button
                                                        id={`${prefix}-edit-parcel-${toAutomationIdSegment(parcel.id)}`}
                                                        type="button"
                                                        size="xs"
                                                        variant="ghost"
                                                        onClick={() =>
                                                            handleEditBack(
                                                                `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-tracking`,
                                                            )
                                                        }
                                                    >
                                                        回改
                                                    </Button>
                                                </TableCell>
                                            </TableRow>
                                        )
                                    })}
                                </TableBody>
                            </Table>
                        </div>
                    ) : (
                        <div className="max-h-[48dvh] overflow-auto rounded-md border">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>商品 / 收货人</TableHead>
                                        <TableHead>本次 / 应发</TableHead>
                                        <TableHead>剩余待发</TableHead>
                                        <TableHead>所属包裹</TableHead>
                                        <TableHead className="text-right">
                                            操作
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {source.destinations.flatMap((dest) =>
                                        dest.items.map((item) => {
                                            const key = packingLineKey(
                                                dest.key,
                                                item.delivery_line_id,
                                            )
                                            const bal =
                                                index.lineBalance.get(key)
                                            const assigns =
                                                index.lineAssignments.get(
                                                    key,
                                                ) ?? []
                                            let unshipped = "0"
                                            try {
                                                unshipped = compactFixed(
                                                    subtractFixed(
                                                        item.quantity,
                                                        bal?.dispatch ?? "0",
                                                        {
                                                            maxScale: 6,
                                                            outputScale: 6,
                                                        },
                                                    ),
                                                )
                                            } catch {
                                                unshipped = "—"
                                            }
                                            return (
                                                <TableRow key={key}>
                                                    <TableCell className="min-w-48 align-top whitespace-normal">
                                                        <p className="font-medium">
                                                            {itemName(
                                                                item.delivery_line_id,
                                                            )}
                                                        </p>
                                                        <p className="text-xs text-muted-foreground">
                                                            {dest.recipient ||
                                                                "待补地址"}
                                                            {itemSku(
                                                                item.delivery_line_id,
                                                            )
                                                                ? ` · ${itemSku(item.delivery_line_id)}`
                                                                : ""}
                                                        </p>
                                                    </TableCell>
                                                    <TableCell className="num align-top whitespace-nowrap">
                                                        {packingQuantity(
                                                            bal?.dispatch ??
                                                                "0",
                                                        )}{" "}
                                                        /{" "}
                                                        {packingQuantity(
                                                            item.quantity,
                                                        )}{" "}
                                                        {itemUnit(
                                                            item.delivery_line_id,
                                                        )}
                                                    </TableCell>
                                                    <TableCell className="num align-top whitespace-nowrap">
                                                        {unshipped !== "0" ? (
                                                            <BusinessStatusBadge
                                                                tone="warning"
                                                                label={`余 ${unshipped}`}
                                                            />
                                                        ) : (
                                                            <span className="text-muted-foreground">
                                                                0
                                                            </span>
                                                        )}
                                                    </TableCell>
                                                    <TableCell className="min-w-44 align-top whitespace-normal">
                                                        {assigns.length > 0 ? (
                                                            <span className="num text-xs">
                                                                {assigns
                                                                    .map(
                                                                        (a) =>
                                                                            `包#${a.parcelNo} ×${packingQuantity(a.quantity)}`,
                                                                    )
                                                                    .join("、")}
                                                            </span>
                                                        ) : (
                                                            <span className="text-xs text-muted-foreground">
                                                                本次不发
                                                            </span>
                                                        )}
                                                    </TableCell>
                                                    <TableCell className="align-top text-right whitespace-nowrap">
                                                        <Button
                                                            id={`${prefix}-edit-item-${toAutomationIdSegment(dest.key)}-${toAutomationIdSegment(item.delivery_line_id)}`}
                                                            type="button"
                                                            size="xs"
                                                            variant="ghost"
                                                            onClick={() =>
                                                                handleEditBack(
                                                                    `fulfillment-packing-${toAutomationIdSegment(dest.key)}-${toAutomationIdSegment(item.delivery_line_id)}-quantity`,
                                                                )
                                                            }
                                                        >
                                                            回改
                                                        </Button>
                                                    </TableCell>
                                                </TableRow>
                                            )
                                        }),
                                    )}
                                </TableBody>
                            </Table>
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

"use client"

import { useMemo, useState } from "react"
import { BusinessStatusBadge } from "@/components/business"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { Label } from "@/components/ui/label"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import type {
    DeliveryAddressSnapshot,
    DeliveryDestination,
    DeliveryPacking,
} from "../../../lib/delivery-packing"
import {
    applyPackingTemplateToDestinations,
    packingQuantity,
} from "../../../lib/packing-allocation"

/** 分箱模板批量套用弹窗：将参考地址的包裹分配按比例套用到同商品构成的其他收货地址。 */
export function PackingApplyTemplateDialog({
    packing,
    source,
    templateDestKey,
    compatibleDestinations,
    itemName,
    unit,
    disabled,
    onApply,
    onClose,
}: {
    packing: DeliveryPacking
    source: DeliveryAddressSnapshot
    templateDestKey: string
    compatibleDestinations: readonly DeliveryDestination[]
    itemName: (lineId: string) => string
    unit: (lineId: string) => string
    disabled?: boolean
    onApply: (next: DeliveryPacking) => void
    onClose: () => void
}) {
    const prefix = "fulfillment-packing-apply-template"

    const templateDest = useMemo(
        () =>
            source.destinations.find((dest) => dest.key === templateDestKey) ??
            null,
        [source.destinations, templateDestKey],
    )

    const templateParcels = useMemo(
        () =>
            packing.packages.filter(
                (parcel) =>
                    parcel.destination_key === templateDestKey &&
                    parcel.items.length > 0,
            ),
        [packing.packages, templateDestKey],
    )

    const filledTrackingCount = useMemo(
        () =>
            compatibleDestinations.filter((dest) =>
                packing.packages.some(
                    (parcel) =>
                        parcel.destination_key === dest.key &&
                        parcel.tracking_no.trim() !== "",
                ),
            ).length,
        [compatibleDestinations, packing.packages],
    )

    const [skipWithTracking, setSkipWithTracking] = useState(
        () => filledTrackingCount > 0,
    )
    const [copyCarrier, setCopyCarrier] = useState(true)
    const [submitError, setSubmitError] = useState("")

    const targetDestKeys = useMemo(
        () => compatibleDestinations.map((dest) => dest.key),
        [compatibleDestinations],
    )

    const previewOutcome = useMemo(() => {
        try {
            const result = applyPackingTemplateToDestinations(
                packing,
                source,
                templateDestKey,
                targetDestKeys,
                { skipWithTracking, copyCarrier },
            )
            return { result, error: "" }
        } catch (reason) {
            return {
                result: null,
                error:
                    reason instanceof Error
                        ? reason.message
                        : "套用分箱模板预计算失败",
            }
        }
    }, [
        copyCarrier,
        packing,
        skipWithTracking,
        source,
        targetDestKeys,
        templateDestKey,
    ])

    const targetPreviewRows = useMemo(() => {
        const nextPackagesByDest = new Map<string, number>()
        if (previewOutcome.result) {
            for (const parcel of previewOutcome.result.nextPacking.packages) {
                nextPackagesByDest.set(
                    parcel.destination_key,
                    (nextPackagesByDest.get(parcel.destination_key) ?? 0) + 1,
                )
            }
        }
        return compatibleDestinations.map((dest) => {
            const currentParcels = packing.packages.filter(
                (parcel) => parcel.destination_key === dest.key,
            )
            const hasTracking = currentParcels.some(
                (parcel) => parcel.tracking_no.trim() !== "",
            )
            const skipped = skipWithTracking && hasTracking
            const currentCount = currentParcels.length
            const nextCount = skipped
                ? currentCount
                : (nextPackagesByDest.get(dest.key) ?? templateParcels.length)
            return {
                dest,
                hasTracking,
                skipped,
                currentCount,
                nextCount,
            }
        })
    }, [
        compatibleDestinations,
        packing.packages,
        previewOutcome.result,
        skipWithTracking,
        templateParcels.length,
    ])

    const applyCount = targetPreviewRows.filter((row) => !row.skipped).length
    const displayError = submitError || previewOutcome.error

    const handleConfirm = () => {
        if (disabled || applyCount === 0) return
        try {
            const { nextPacking } = applyPackingTemplateToDestinations(
                packing,
                source,
                templateDestKey,
                targetDestKeys,
                { skipWithTracking, copyCarrier },
            )
            onApply(nextPacking)
            onClose()
        } catch (reason) {
            setSubmitError(
                reason instanceof Error ? reason.message : "套用分箱模板失败",
            )
        }
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) onClose()
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId={`${prefix}-close`}
            >
                <DialogHeader>
                    <DialogTitle>将分箱方案套用到同商品地址</DialogTitle>
                    <DialogDescription>
                        以「{templateDest?.recipient || "参考地址"}
                        」的分箱结构（共{" "}
                        <span className="num font-medium text-foreground">
                            {templateParcels.length}
                        </span>{" "}
                        个包裹）为模板，按目标地址各自发货数量等比分配。
                    </DialogDescription>
                </DialogHeader>

                <DialogBody className="space-y-4">
                    <div className="space-y-2 rounded-md bg-surface-sunken p-3 text-xs">
                        <p className="font-medium text-foreground">
                            参考模板分箱明细（{templateParcels.length} 个包裹）
                        </p>
                        <div className="max-h-36 space-y-1.5 overflow-y-auto overscroll-contain pr-1">
                            {templateParcels.map((parcel, idx) => (
                                <div
                                    key={parcel.id}
                                    className="flex flex-wrap items-baseline justify-between gap-2 text-muted-foreground"
                                >
                                    <span className="font-medium text-foreground">
                                        第 {idx + 1} 包
                                        {parcel.carrier.trim()
                                            ? `（${parcel.carrier.trim()}）`
                                            : ""}
                                    </span>
                                    <span className="num wrap-anywhere">
                                        {parcel.items
                                            .map((item) => {
                                                const u = unit(
                                                    item.delivery_line_id,
                                                )
                                                return `${itemName(item.delivery_line_id)} × ${packingQuantity(item.quantity)}${u ? ` ${u}` : ""}`
                                            })
                                            .join(" · ")}
                                    </span>
                                </div>
                            ))}
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-4">
                        <Label
                            htmlFor={`${prefix}-skip-filled`}
                            className="text-xs font-normal"
                        >
                            <Checkbox
                                id={`${prefix}-skip-filled`}
                                checked={skipWithTracking}
                                disabled={disabled}
                                onCheckedChange={(checked) => {
                                    setSkipWithTracking(Boolean(checked))
                                    setSubmitError("")
                                }}
                            />
                            跳过已填物流单号的地址（{filledTrackingCount} 个）
                        </Label>
                        <Label
                            htmlFor={`${prefix}-copy-carrier`}
                            className="text-xs font-normal"
                        >
                            <Checkbox
                                id={`${prefix}-copy-carrier`}
                                checked={copyCarrier}
                                disabled={disabled}
                                onCheckedChange={(checked) => {
                                    setCopyCarrier(Boolean(checked))
                                    setSubmitError("")
                                }}
                            />
                            同步复制模板的物流公司
                        </Label>
                    </div>

                    <div className="space-y-2">
                        <p className="num text-xs text-muted-foreground">
                            匹配地址列表（共 {compatibleDestinations.length}{" "}
                            个，本次将套用 {applyCount} 个）
                        </p>
                        <div className="max-h-60 overflow-auto rounded-md border">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>收货人</TableHead>
                                        <TableHead>联系电话</TableHead>
                                        <TableHead>包裹变化</TableHead>
                                        <TableHead>处理方式</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {targetPreviewRows.map((row) => (
                                        <TableRow key={row.dest.key}>
                                            <TableCell className="font-medium">
                                                {row.dest.recipient || "—"}
                                            </TableCell>
                                            <TableCell className="num text-muted-foreground">
                                                {row.dest.phone || "—"}
                                            </TableCell>
                                            <TableCell className="num">
                                                {row.currentCount} →{" "}
                                                {row.nextCount} 包
                                            </TableCell>
                                            <TableCell>
                                                {row.skipped ? (
                                                    <BusinessStatusBadge
                                                        tone="neutral"
                                                        label="已有单号·跳过"
                                                    />
                                                ) : (
                                                    <BusinessStatusBadge
                                                        tone="info"
                                                        label="套用模板"
                                                    />
                                                )}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </div>
                    </div>

                    {displayError ? (
                        <p role="alert" className="text-xs text-destructive">
                            {displayError}
                        </p>
                    ) : null}
                </DialogBody>

                <DialogFooter>
                    <Button
                        id={`${prefix}-cancel`}
                        type="button"
                        variant="outline"
                        onClick={onClose}
                    >
                        取消
                    </Button>
                    <Button
                        id={`${prefix}-confirm`}
                        type="button"
                        disabled={
                            disabled ||
                            applyCount === 0 ||
                            Boolean(previewOutcome.error)
                        }
                        onClick={handleConfirm}
                    >
                        确认套用（{applyCount} 个地址）
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

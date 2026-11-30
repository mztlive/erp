"use client"

import { useState } from "react"
import { useAppForm } from "@/components/form"
import { OptionCombobox } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogHeader,
    DialogTitle,
    DialogDescription,
    DialogFooter,
} from "@/components/ui/dialog"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compactFixed, compareDecimal, divideFixed } from "@/lib/fixed-decimal"
import {
    packingQuantity,
    splitPackageToTarget,
} from "../../lib/packing-allocation"
import type {
    DeliveryPacking,
    DeliveryPackage,
    PackingItem,
} from "../../lib/delivery-packing"

/** 拆分/转移作为独立事务式编辑；支持拆出为新包裹或直接移入同地址已有包裹。 */
export function FulfillmentPackageSplit({
    packing,
    parcel,
    label,
    itemName,
    unit,
    destinationParcels = [],
    parcelNumbers,
    disabled,
    onApply,
    onClose,
}: {
    packing: DeliveryPacking
    parcel: DeliveryPackage
    label: string
    itemName: (id: string) => string
    unit: (id: string) => string
    destinationParcels?: readonly DeliveryPackage[]
    parcelNumbers?: ReadonlyMap<string, number>
    disabled?: boolean
    onApply: (packing: DeliveryPacking) => void
    onClose: () => void
}) {
    const [search, setSearch] = useState("")
    const peerParcels = destinationParcels.filter(
        (candidate) =>
            candidate.destination_key === parcel.destination_key &&
            candidate.id !== parcel.id,
    )
    const [targetMode, setTargetMode] = useState<"new" | "existing">("new")
    const [targetParcelId, setTargetParcelId] = useState<string>(
        peerParcels[0]?.id ?? "",
    )
    const matches = (id: string) =>
        itemName(id)
            .toLocaleLowerCase()
            .includes(search.trim().toLocaleLowerCase())
    const targetOptions = peerParcels.map((candidate, idx) => {
        const no = parcelNumbers?.get(candidate.id) ?? idx + 1
        const tracking = candidate.tracking_no.trim()
        return {
            value: candidate.id,
            label: `包裹 #${no}${tracking ? ` · ${tracking}` : ` · ${candidate.items.length} 种商品`}`,
        }
    })

    const validateMove = (items: PackingItem[]) => {
        try {
            splitPackageToTarget(
                packing,
                parcel.id,
                items,
                targetMode === "existing" && targetParcelId
                    ? { mode: "existing", targetParcelId }
                    : { mode: "new", newId: "preview" },
            )
            return undefined
        } catch (reason) {
            return reason instanceof Error &&
                !reason.message.includes("DECIMAL")
                ? reason.message
                : "请填写有效数量，最多6位小数"
        }
    }
    const form = useAppForm({
        defaultValues: {
            items: parcel.items.map((item) => ({ ...item, quantity: "0" })),
        },
        validators: {
            onChange: ({ value }) => validateMove(value.items),
            onSubmit: ({ value }) => validateMove(value.items),
        },
        onSubmit: ({ value }) => {
            if (disabled) return
            onApply(
                splitPackageToTarget(
                    packing,
                    parcel.id,
                    value.items,
                    targetMode === "existing" && targetParcelId
                        ? { mode: "existing", targetParcelId }
                        : {
                              mode: "new",
                              newId: crypto.randomUUID(),
                              carrier: parcel.carrier,
                          },
                ),
            )
            onClose()
        },
    })
    const prefix = `fulfillment-packing-split-${toAutomationIdSegment(parcel.id)}`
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
                    <DialogTitle>拆分 / 转移 {label}</DialogTitle>
                    <DialogDescription>
                        勾选整项或填写移出数量。原包裹保留物流单号；拆出为新包裹时需随后登记新单号。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id={`${prefix}-form`}
                    onSubmit={(event) => {
                        event.preventDefault()
                        event.stopPropagation()
                        void form.handleSubmit()
                    }}
                    className="flex min-h-0 flex-1 flex-col"
                >
                    <form.Subscribe selector={(state) => state.values}>
                        {(values) => (
                            <>
                                <DialogBody className="space-y-4">
                                    {peerParcels.length > 0 ? (
                                        <div className="flex flex-wrap items-center gap-2 rounded-md bg-surface-sunken p-2.5">
                                            <Button
                                                id={`${prefix}-target-new`}
                                                type="button"
                                                size="xs"
                                                variant={
                                                    targetMode === "new"
                                                        ? "secondary"
                                                        : "ghost"
                                                }
                                                onClick={() =>
                                                    setTargetMode("new")
                                                }
                                            >
                                                拆出为新包裹
                                            </Button>
                                            <Button
                                                id={`${prefix}-target-existing`}
                                                type="button"
                                                size="xs"
                                                variant={
                                                    targetMode === "existing"
                                                        ? "secondary"
                                                        : "ghost"
                                                }
                                                onClick={() =>
                                                    setTargetMode("existing")
                                                }
                                            >
                                                移入同地址已有包裹
                                            </Button>
                                            {targetMode === "existing" ? (
                                                <OptionCombobox
                                                    id={`${prefix}-target-select`}
                                                    size="sm"
                                                    options={targetOptions}
                                                    value={
                                                        targetParcelId || null
                                                    }
                                                    allowClear={false}
                                                    placeholder="选择目标包裹"
                                                    className="min-w-52 flex-1"
                                                    onValueChange={(value) =>
                                                        setTargetParcelId(
                                                            value ?? "",
                                                        )
                                                    }
                                                />
                                            ) : null}
                                        </div>
                                    ) : null}

                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        {parcel.items.length > 5 ? (
                                            <Input
                                                id={`${prefix}-search`}
                                                aria-label="搜索要拆分的商品"
                                                placeholder="搜索要拆分的商品"
                                                value={search}
                                                onChange={(event) =>
                                                    setSearch(
                                                        event.target.value,
                                                    )
                                                }
                                                className="min-w-44 flex-1"
                                            />
                                        ) : (
                                            <span className="text-xs text-muted-foreground">
                                                共 {parcel.items.length} 种商品
                                            </span>
                                        )}
                                        <div className="flex items-center gap-1">
                                            <Button
                                                id={`${prefix}-select-all`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() => {
                                                    form.setFieldValue(
                                                        "items",
                                                        values.items.map(
                                                            (row) => {
                                                                if (
                                                                    !matches(
                                                                        row.delivery_line_id,
                                                                    )
                                                                ) {
                                                                    return row
                                                                }
                                                                const original =
                                                                    parcel.items.find(
                                                                        (o) =>
                                                                            o.delivery_line_id ===
                                                                            row.delivery_line_id,
                                                                    )
                                                                        ?.quantity ??
                                                                    "0"
                                                                return {
                                                                    ...row,
                                                                    quantity:
                                                                        packingQuantity(
                                                                            original,
                                                                        ),
                                                                }
                                                            },
                                                        ),
                                                    )
                                                }}
                                            >
                                                全选移出
                                            </Button>
                                            <Button
                                                id={`${prefix}-clear-all`}
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() => {
                                                    form.setFieldValue(
                                                        "items",
                                                        values.items.map(
                                                            (row) => ({
                                                                ...row,
                                                                quantity: "0",
                                                            }),
                                                        ),
                                                    )
                                                }}
                                            >
                                                清空
                                            </Button>
                                        </div>
                                    </div>

                                    <div className="divide-y divide-border/60">
                                        {values.items.map((item, index) => {
                                            const id = `${prefix}-${toAutomationIdSegment(item.delivery_line_id)}`
                                            const original =
                                                parcel.items.find(
                                                    (row) =>
                                                        row.delivery_line_id ===
                                                        item.delivery_line_id,
                                                )?.quantity ?? "0"
                                            let isChecked = false
                                            try {
                                                isChecked =
                                                    compareDecimal(
                                                        item.quantity,
                                                        "0",
                                                        6,
                                                    ) > 0
                                            } catch {
                                                isChecked = false
                                            }
                                            return (
                                                <div
                                                    key={item.delivery_line_id}
                                                    hidden={
                                                        !matches(
                                                            item.delivery_line_id,
                                                        )
                                                    }
                                                    className="flex flex-wrap items-center justify-between gap-3 py-2.5 first:pt-0 last:pb-0"
                                                >
                                                    <div className="flex min-w-44 flex-1 items-center gap-2">
                                                        <NativeCheckbox
                                                            id={`${id}-check`}
                                                            aria-label={`选择移出 ${itemName(item.delivery_line_id)}`}
                                                            checked={isChecked}
                                                            disabled={disabled}
                                                            onCheckedChange={(
                                                                checked,
                                                            ) => {
                                                                form.setFieldValue(
                                                                    `items[${index}].quantity`,
                                                                    checked
                                                                        ? packingQuantity(
                                                                              original,
                                                                          )
                                                                        : "0",
                                                                )
                                                            }}
                                                        />
                                                        <Label
                                                            htmlFor={id}
                                                            className="cursor-pointer font-medium"
                                                        >
                                                            {itemName(
                                                                item.delivery_line_id,
                                                            )}
                                                        </Label>
                                                    </div>
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span className="num text-xs text-muted-foreground">
                                                            原包{" "}
                                                            {packingQuantity(
                                                                original,
                                                            )}{" "}
                                                            {unit(
                                                                item.delivery_line_id,
                                                            )}
                                                        </span>
                                                        <form.Field
                                                            name={`items[${index}].quantity`}
                                                        >
                                                            {(field) => (
                                                                <Input
                                                                    id={id}
                                                                    aria-label={`${itemName(item.delivery_line_id)}拆出数量`}
                                                                    inputMode="decimal"
                                                                    className="num w-24 text-right"
                                                                    value={
                                                                        field
                                                                            .state
                                                                            .value
                                                                    }
                                                                    onChange={(
                                                                        event,
                                                                    ) =>
                                                                        field.handleChange(
                                                                            event
                                                                                .target
                                                                                .value,
                                                                        )
                                                                    }
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                />
                                                            )}
                                                        </form.Field>
                                                        <Button
                                                            id={`${id}-half`}
                                                            type="button"
                                                            size="xs"
                                                            variant="ghost"
                                                            disabled={disabled}
                                                            onClick={() => {
                                                                try {
                                                                    const half =
                                                                        compactFixed(
                                                                            divideFixed(
                                                                                original,
                                                                                "2",
                                                                                {
                                                                                    numeratorMaxScale: 6,
                                                                                    denominatorMaxScale: 0,
                                                                                    outputScale: 0,
                                                                                },
                                                                            ),
                                                                        )
                                                                    const fallback =
                                                                        compareDecimal(
                                                                            half,
                                                                            "0",
                                                                            6,
                                                                        ) > 0
                                                                            ? half
                                                                            : compactFixed(
                                                                                  divideFixed(
                                                                                      original,
                                                                                      "2",
                                                                                      {
                                                                                          numeratorMaxScale: 6,
                                                                                          denominatorMaxScale: 0,
                                                                                          outputScale: 6,
                                                                                      },
                                                                                  ),
                                                                              )
                                                                    form.setFieldValue(
                                                                        `items[${index}].quantity`,
                                                                        fallback,
                                                                    )
                                                                } catch {
                                                                    /* ignore */
                                                                }
                                                            }}
                                                        >
                                                            移一半
                                                        </Button>
                                                    </div>
                                                </div>
                                            )
                                        })}
                                    </div>
                                    {!values.items.some((item) =>
                                        matches(item.delivery_line_id),
                                    ) && (
                                        <p className="text-xs text-muted-foreground">
                                            没有匹配的商品，请更换搜索词。
                                        </p>
                                    )}
                                    {parcel.items.length > 5 && (
                                        <p className="text-xs text-muted-foreground">
                                            共 {parcel.items.length}{" "}
                                            种商品；搜索不清空已填数量，确认时一并处理。
                                        </p>
                                    )}
                                    <p
                                        role="status"
                                        className="text-xs text-muted-foreground"
                                    >
                                        {validateMove(values.items) ||
                                            (targetMode === "existing"
                                                ? "确认后将所选商品移入目标包裹。"
                                                : "确认后同步更新两个包裹的商品数量。")}
                                    </p>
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
                                        type="submit"
                                        disabled={
                                            disabled ||
                                            !!validateMove(values.items)
                                        }
                                    >
                                        {targetMode === "existing"
                                            ? "确认转移"
                                            : "确认拆分"}
                                    </Button>
                                </DialogFooter>
                            </>
                        )}
                    </form.Subscribe>
                </form>
            </DialogContent>
        </Dialog>
    )
}

"use client"

import * as React from "react"
import { MapPinIcon } from "lucide-react"
import { z } from "zod"
import { detailWorkspaceStyles } from "@/components/business"
import { toFieldErrors, useAppForm } from "@/components/form"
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
import { FieldError } from "@/components/ui/field"
import { Label } from "@/components/ui/label"
import { RequiredMark } from "@/components/ui/required-mark"
import {
    RegionCascadeSelect,
    RegionName,
    regionFullName,
    useRegionIndex,
} from "@/features/regions"
import { SalesDeliverySmartPaste } from "@/features/sales-orders/components/sales-delivery-smart-paste"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import type {
    InquiryAddressGroup,
    InquiryAddressInput,
} from "../lib/demand-delivery-pool"

const unifiedAddressSchema = z.object({
    recipient: z
        .string()
        .trim()
        .min(1, "请填写收货人")
        .max(64, "收货人最多 64 个字"),
    phone: z
        .string()
        .trim()
        .min(1, "请填写联系电话")
        .max(32, "联系电话最多 32 个字符")
        .refine(
            (val) => !/^\d+(?:\.\d+)?e[+-]?\d+$/i.test(val),
            "电话不能使用科学计数法，请在 Excel 中按文本填写",
        ),
    region_code: z.string().min(1, "请选择收货地区（到区县）"),
    address: z
        .string()
        .trim()
        .min(1, "请填写详细地址")
        .max(512, "详细地址最多 512 个字"),
})

const EMPTY_ADDRESS: InquiryAddressInput = {
    recipient: "",
    phone: "",
    region_code: "",
    region_name: "",
    address: "",
}

export type InquiryUnifiedAddressDialogProps = {
    mode?: "all" | "selected"
    physicalCount: number
    occupiedSkippedCount?: number
    nonPhysicalSkippedCount?: number
    initialAddress?: InquiryAddressInput
    existingAddresses?: readonly InquiryAddressGroup[]
    triggerLabel?: string
    disabled?: boolean
    open?: boolean
    onOpenChange?: (open: boolean) => void
    hideTrigger?: boolean
    onApply: (address: InquiryAddressInput) => void
}

/** 一次填写收货资料，应用到全部或已勾选实物商品行；内置智能识别与本单地址池复用。 */
export function InquiryUnifiedAddressDialog({
    mode = "all",
    physicalCount,
    occupiedSkippedCount = 0,
    nonPhysicalSkippedCount = 0,
    initialAddress,
    existingAddresses = [],
    triggerLabel = "统一设地址",
    disabled = false,
    open: controlledOpen,
    onOpenChange,
    hideTrigger = false,
    onApply,
}: InquiryUnifiedAddressDialogProps) {
    const regions = useRegionIndex()
    const [uncontrolledOpen, setUncontrolledOpen] = React.useState(false)
    const open = controlledOpen ?? uncontrolledOpen
    const setOpen = onOpenChange ?? setUncontrolledOpen
    const idPrefix =
        mode === "selected"
            ? "sales-inquiry-batch-address"
            : "sales-inquiry-unified-address"

    const form = useAppForm({
        defaultValues: {
            recipient: "",
            phone: "",
            region_code: "",
            address: "",
        },
        validators: { onSubmit: unifiedAddressSchema },
        onSubmit: ({ value }) => {
            if (disabled || physicalCount === 0) return
            onApply({
                recipient: value.recipient.trim(),
                phone: value.phone.trim(),
                region_code: value.region_code,
                region_name:
                    value.region_code && regions.data
                        ? regionFullName(regions.data, value.region_code)
                        : "",
                address: value.address.trim(),
            })
            setOpen(false)
        },
    })

    const prevOpenRef = React.useRef(false)
    React.useEffect(() => {
        if (open && !prevOpenRef.current) {
            form.reset({
                recipient: initialAddress?.recipient ?? "",
                phone: initialAddress?.phone ?? "",
                region_code: initialAddress?.region_code ?? "",
                address: initialAddress?.address ?? "",
            })
        }
        prevOpenRef.current = open
    }, [form, initialAddress, open])

    const fillFromAddress = (address: Partial<InquiryAddressInput>) => {
        if (address.recipient !== undefined) {
            form.setFieldValue("recipient", address.recipient)
        }
        if (address.phone !== undefined) {
            form.setFieldValue("phone", address.phone)
        }
        if (address.region_code !== undefined) {
            form.setFieldValue("region_code", address.region_code)
        }
        if (address.address !== undefined) {
            form.setFieldValue("address", address.address)
        }
    }

    const title = mode === "selected" ? "批量设置收货地址" : "设置统一收货地址"
    const submitLabel =
        mode === "selected"
            ? `应用到已选 ${physicalCount} 项实物商品`
            : `应用到全部 ${physicalCount} 项实物商品`

    return (
        <>
            {!hideTrigger ? (
                <Button
                    id={`${idPrefix}-open`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.subtleButton}
                    disabled={disabled || physicalCount === 0}
                    onClick={() => setOpen(true)}
                >
                    <MapPinIcon
                        data-icon="inline-start"
                        className="size-3.5"
                        aria-hidden="true"
                    />
                    {triggerLabel}
                </Button>
            ) : null}

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    size="lg"
                    scroll="body"
                    closeButtonId={`${idPrefix}-close`}
                >
                    <DialogHeader>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogDescription>
                            将为
                            {mode === "selected" ? "已选中的 " : "全部 "}
                            <span className="num font-medium text-foreground">
                                {physicalCount}
                            </span>{" "}
                            项可编辑实物商品按各自需求数量设置该收货地址；应用后仍可针对单个商品拆分为多个地址。
                        </DialogDescription>
                    </DialogHeader>

                    <form
                        className="flex min-h-0 flex-1 flex-col overflow-hidden"
                        noValidate
                        onSubmit={(event) => {
                            event.preventDefault()
                            event.stopPropagation()
                            void form.handleSubmit()
                        }}
                    >
                        <DialogBody className="space-y-4">
                            {(occupiedSkippedCount > 0 ||
                                nonPhysicalSkippedCount > 0) && (
                                <div className="rounded-md border border-warning-border/70 bg-warning-soft/55 px-3 py-2 text-xs text-warning-soft-foreground">
                                    将自动跳过{" "}
                                    {occupiedSkippedCount > 0 && (
                                        <>
                                            <span className="num font-medium">
                                                {occupiedSkippedCount}
                                            </span>{" "}
                                            项含销售占用地址的商品
                                        </>
                                    )}
                                    {occupiedSkippedCount > 0 &&
                                    nonPhysicalSkippedCount > 0
                                        ? "及 "
                                        : ""}
                                    {nonPhysicalSkippedCount > 0 && (
                                        <>
                                            <span className="num font-medium">
                                                {nonPhysicalSkippedCount}
                                            </span>{" "}
                                            项非实物商品
                                        </>
                                    )}
                                    。
                                </div>
                            )}

                            {existingAddresses.length > 0 ? (
                                <div className="space-y-2">
                                    <div className="flex items-center justify-between gap-2">
                                        <Label className="text-xs font-medium text-foreground/80">
                                            复用本单已有地址
                                        </Label>
                                        <span className="num text-xs text-muted-foreground">
                                            共 {existingAddresses.length}{" "}
                                            个 · 点击快速填入
                                        </span>
                                    </div>
                                    <form.Subscribe
                                        selector={(state) => state.values}
                                    >
                                        {(values) => (
                                            <div className="grid max-h-44 grid-cols-1 gap-2 overflow-y-auto pr-0.5 sm:grid-cols-2">
                                                {existingAddresses.map(
                                                    (group) => {
                                                        const isSelected =
                                                            values.recipient.trim() ===
                                                                group.recipient &&
                                                            values.phone.trim() ===
                                                                group.phone &&
                                                            values.region_code ===
                                                                group.region_code &&
                                                            values.address.trim() ===
                                                                group.address
                                                        return (
                                                            <button
                                                                key={group.key}
                                                                id={`${idPrefix}-reuse-${toAutomationIdSegment(group.key).slice(0, 24)}`}
                                                                type="button"
                                                                aria-pressed={
                                                                    isSelected
                                                                }
                                                                className={cn(
                                                                    "group flex w-full flex-col gap-1 rounded-lg border px-3 py-2 text-left transition-colors focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none",
                                                                    isSelected
                                                                        ? "border-primary/70 bg-primary/5"
                                                                        : "border-border/80 bg-card hover:border-border hover:bg-muted/40",
                                                                )}
                                                                onClick={() =>
                                                                    fillFromAddress(
                                                                        {
                                                                            recipient:
                                                                                group.recipient,
                                                                            phone: group.phone,
                                                                            region_code:
                                                                                group.region_code,
                                                                            address:
                                                                                group.address,
                                                                        },
                                                                    )
                                                                }
                                                            >
                                                                <div className="flex items-center justify-between gap-2">
                                                                    <div className="flex min-w-0 items-center gap-1.5">
                                                                        <span className="truncate text-xs font-medium text-foreground">
                                                                            {group.recipient ||
                                                                                "未填收货人"}
                                                                        </span>
                                                                        <span className="num shrink-0 text-xs text-muted-foreground">
                                                                            {
                                                                                group.phone
                                                                            }
                                                                        </span>
                                                                    </div>
                                                                    <span
                                                                        className={cn(
                                                                            "num shrink-0 rounded-full px-1.5 py-0.5 text-tiny leading-none font-medium",
                                                                            isSelected
                                                                                ? "bg-primary/15 text-primary"
                                                                                : "bg-muted text-muted-foreground",
                                                                        )}
                                                                    >
                                                                        {
                                                                            group.lineCount
                                                                        }{" "}
                                                                        项
                                                                    </span>
                                                                </div>
                                                                <p className="truncate text-xs text-muted-foreground">
                                                                    {group.region_name ||
                                                                        (group.region_code ? (
                                                                            <RegionName
                                                                                code={
                                                                                    group.region_code
                                                                                }
                                                                            />
                                                                        ) : null)}
                                                                    {
                                                                        group.address
                                                                    }
                                                                </p>
                                                            </button>
                                                        )
                                                    },
                                                )}
                                            </div>
                                        )}
                                    </form.Subscribe>
                                </div>
                            ) : null}

                            <SalesDeliverySmartPaste
                                idPrefix={idPrefix}
                                onParsed={(parsed) =>
                                    fillFromAddress({
                                        recipient:
                                            parsed.recipient || undefined,
                                        phone: parsed.phone || undefined,
                                        region_code:
                                            parsed.region_code || undefined,
                                        address: parsed.address || undefined,
                                    })
                                }
                            />

                            <div className="grid gap-3 border-t border-border/60 pt-4 sm:grid-cols-2">
                                <form.AppField name="recipient">
                                    {(field) => (
                                        <field.TextField
                                            id={`${idPrefix}-recipient`}
                                            label="收货人"
                                            required
                                            className="gap-1.5"
                                        />
                                    )}
                                </form.AppField>

                                <form.AppField name="phone">
                                    {(field) => (
                                        <field.TextField
                                            id={`${idPrefix}-phone`}
                                            label="联系电话"
                                            type="tel"
                                            required
                                            className="gap-1.5"
                                        />
                                    )}
                                </form.AppField>

                                <form.Field name="region_code">
                                    {(field) => (
                                        <div className="space-y-1.5 sm:col-span-2">
                                            <Label
                                                htmlFor={`${idPrefix}-region-province`}
                                            >
                                                省 / 市 / 区县
                                                <RequiredMark />
                                            </Label>
                                            <RegionCascadeSelect
                                                idPrefix={`${idPrefix}-region`}
                                                leafOnly
                                                value={field.state.value}
                                                invalid={
                                                    field.state.meta.errors
                                                        .length > 0
                                                }
                                                ariaDescribedBy={`${idPrefix}-region-error`}
                                                onValueChange={(code) =>
                                                    field.handleChange(code)
                                                }
                                            />
                                            <FieldError
                                                id={`${idPrefix}-region-error`}
                                                errors={toFieldErrors(
                                                    field.state.meta.errors,
                                                )}
                                            />
                                        </div>
                                    )}
                                </form.Field>

                                <form.AppField name="address">
                                    {(field) => (
                                        <field.TextField
                                            id={`${idPrefix}-address`}
                                            label="详细地址"
                                            required
                                            className="gap-1.5 sm:col-span-2"
                                        />
                                    )}
                                </form.AppField>
                            </div>
                        </DialogBody>

                        <DialogFooter>
                            <Button
                                id={`${idPrefix}-cancel`}
                                type="button"
                                variant="outline"
                                onClick={() => setOpen(false)}
                            >
                                取消
                            </Button>
                            <Button
                                id={`${idPrefix}-submit`}
                                type="submit"
                                disabled={disabled || physicalCount === 0}
                            >
                                {submitLabel}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </>
    )
}
export { EMPTY_ADDRESS }

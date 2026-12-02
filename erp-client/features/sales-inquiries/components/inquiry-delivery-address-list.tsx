"use client"

import * as React from "react"
import { PlusIcon, PencilIcon, ReplaceIcon, SearchIcon, Trash2Icon, XIcon } from "lucide-react"
import { QuantityValue, detailWorkspaceStyles } from "@/components/business"
import { TableRowActions } from "@/components/business/table-row-actions"
import {
    TableToolbar,
    TableToolbarScope,
} from "@/components/business/table-toolbar"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { StatusBadge } from "@/components/ui/status-badge"
import { Switch } from "@/components/ui/switch"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { RegionName, regionFullName, useRegionIndex } from "@/features/regions"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compactFixed, compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { allocationRestrictions } from "../lib/delivery-progress"
import {
    allocationOccupiedQuantity,
    isAllocationAddressComplete,
} from "../lib/demand-delivery-pool"
import type { InquiryAllocation, SalesInquiry } from "../types"

type DraftQuantityEntry = {
    text: string
    baseQuantity: string
    error: string
}

export function InquiryDeliveryAddressList({
    prefix,
    allocations,
    unit,
    inquiry,
    lineId = "",
    quantityScale = 6,
    selectedIds,
    disabled,
    onSelectionChange,
    onAdd,
    onImport,
    onEdit,
    onQuantityChange,
    onRemove,
    extraActions,
}: {
    prefix: string
    allocations: readonly InquiryAllocation[]
    unit?: string
    inquiry?: SalesInquiry
    lineId?: string
    quantityScale?: number
    selectedIds: ReadonlySet<string>
    disabled: boolean
    onSelectionChange: (ids: Set<string>) => void
    onAdd: () => void
    onImport: () => void
    onEdit: (allocation: InquiryAllocation, replace?: boolean) => void
    onQuantityChange?: (allocationId: string, quantity: string) => void
    onRemove: (ids: ReadonlySet<string>) => void
    extraActions?: React.ReactNode
}) {
    const regions = useRegionIndex()
    const [search, setSearch] = React.useState("")
    const [onlyIncomplete, setOnlyIncomplete] = React.useState(false)
    const [draftQuantities, setDraftQuantities] = React.useState<
        Record<string, DraftQuantityEntry>
    >({})

    const showFilters = allocations.length > 5
    const incompleteCount = React.useMemo(
        () =>
            allocations.filter((item) => !isAllocationAddressComplete(item))
                .length,
        [allocations],
    )

    const visibleAllocations = React.useMemo(() => {
        if (!showFilters) return allocations
        const needle = search.trim().toLowerCase()
        return allocations.filter((item) => {
            if (onlyIncomplete && isAllocationAddressComplete(item)) {
                return false
            }
            if (!needle) return true
            const regionText =
                item.region_name ||
                (regions.data && item.region_code
                    ? regionFullName(regions.data, item.region_code)
                    : "")
            return [item.recipient, item.phone, regionText, item.address].some(
                (field) => field.toLowerCase().includes(needle),
            )
        })
    }, [allocations, onlyIncomplete, regions.data, search, showFilters])

    const selectable = visibleAllocations.filter(
        (item) => !allocationRestrictions(inquiry, item.allocation_id).occupied,
    )
    const selected = selectable.filter((item) =>
        selectedIds.has(item.allocation_id),
    )

    const handleInlineQuantityInput = (
        allocation: InquiryAllocation,
        rawValue: string,
    ) => {
        if (!onQuantityChange || disabled) return
        const id = allocation.allocation_id
        const trimmed = rawValue.trim()

        let error = ""
        try {
            if (!trimmed) {
                error = "请填写数量"
            } else {
                parseDecimal(trimmed, { maxScale: quantityScale })
                if (compareDecimal(trimmed, "0", quantityScale) <= 0) {
                    error = "须大于 0"
                } else if (lineId) {
                    const occupiedQty = allocationOccupiedQuantity(
                        inquiry,
                        lineId,
                        id,
                        quantityScale,
                    )
                    if (
                        compareDecimal(trimmed, occupiedQty, quantityScale) < 0
                    ) {
                        error = `不得少于已占 ${compactFixed(occupiedQty)}`
                    }
                }
            }
        } catch {
            error = `最多 ${quantityScale} 位小数`
        }

        if (error) {
            setDraftQuantities((prev) => ({
                ...prev,
                [id]: {
                    text: rawValue,
                    baseQuantity: allocation.quantity,
                    error,
                },
            }))
            return
        }

        setDraftQuantities((prev) => {
            if (!(id in prev)) return prev
            const next = { ...prev }
            delete next[id]
            return next
        })
        onQuantityChange(id, trimmed)
    }

    return (
        <TableToolbarScope>
            <section aria-label="配送地址" className="space-y-2">
                <TableToolbar
                    actions={
                        <>
                            {extraActions}
                            <Button
                                id={`${prefix}-import-addresses`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.subtleButton}
                                disabled={disabled}
                                onClick={onImport}
                            >
                                批量添加
                            </Button>
                            <Button
                                id={`${prefix}-add-address`}
                                type="button"
                                size="sm"
                                variant="outline"
                                className="border-primary/35 bg-primary/5 text-primary hover:bg-primary/10 hover:text-primary"
                                disabled={disabled || allocations.length >= 100}
                                onClick={onAdd}
                            >
                                <PlusIcon
                                    data-icon="inline-start"
                                    className="size-3.5"
                                    aria-hidden="true"
                                />
                                添加地址
                            </Button>
                        </>
                    }
                >
                    <div className="flex flex-wrap items-center gap-2.5">
                        <span className="text-body-compact font-semibold text-foreground">
                            配送地址
                        </span>
                        <span className="num rounded-sm bg-muted px-1.5 py-0.5 text-xs font-medium text-muted-foreground">
                            {allocations.length}/100
                        </span>
                        {selected.length > 0 && (
                            <>
                                <span className="text-muted-foreground">
                                    已选 {selected.length} 项
                                </span>
                                <Button
                                    id={`${prefix}-remove-selected-addresses`}
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    className={
                                        detailWorkspaceStyles.quietDangerButton
                                    }
                                    disabled={disabled}
                                    onClick={() =>
                                        onRemove(
                                            new Set(
                                                selected.map(
                                                    (item) =>
                                                        item.allocation_id,
                                                ),
                                            ),
                                        )
                                    }
                                >
                                    <Trash2Icon aria-hidden="true" />
                                    批量移除
                                </Button>
                                <Button
                                    id={`${prefix}-clear-address-selection`}
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={() => onSelectionChange(new Set())}
                                >
                                    清空选择
                                </Button>
                            </>
                        )}
                    </div>
                </TableToolbar>

                {showFilters ? (
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="relative min-w-52 flex-1">
                            <SearchIcon
                                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                                aria-hidden="true"
                            />
                            <Input
                                id={`${prefix}-address-search`}
                                size="sm"
                                value={search}
                                onChange={(event) =>
                                    setSearch(event.target.value)
                                }
                                placeholder="搜索收件人、电话、地区或详细地址…"
                                className="pr-7 pl-8"
                            />
                            {search ? (
                                <button
                                    id={`${prefix}-address-search-clear`}
                                    type="button"
                                    aria-label="清空地址搜索"
                                    className="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer text-muted-foreground hover:text-foreground"
                                    onClick={() => setSearch("")}
                                >
                                    <XIcon
                                        className="size-3.5"
                                        aria-hidden="true"
                                    />
                                </button>
                            ) : null}
                        </div>

                        <div className="flex items-center gap-2">
                            <Switch
                                id={`${prefix}-address-only-incomplete`}
                                size="sm"
                                checked={onlyIncomplete}
                                onCheckedChange={setOnlyIncomplete}
                            />
                            <Label
                                htmlFor={`${prefix}-address-only-incomplete`}
                                className="cursor-pointer text-xs text-muted-foreground"
                            >
                                仅看待补全
                                {incompleteCount > 0 ? (
                                    <span className="num ml-1 text-warning-soft-foreground">
                                        ({incompleteCount})
                                    </span>
                                ) : null}
                            </Label>
                        </div>
                    </div>
                ) : null}

                {allocations.length === 0 ? (
                    <p className="rounded-md border border-dashed px-4 py-8 text-center text-xs text-muted-foreground">
                        暂无配送地址。添加时默认分配剩余需求数量。
                    </p>
                ) : visibleAllocations.length === 0 ? (
                    <div className="rounded-md border border-dashed px-4 py-8 text-center text-xs text-muted-foreground">
                        没有匹配的配送地址。
                        <Button
                            id={`${prefix}-address-filter-reset`}
                            type="button"
                            variant="ghost"
                            size="xs"
                            className="ml-1 text-primary"
                            onClick={() => {
                                setSearch("")
                                setOnlyIncomplete(false)
                            }}
                        >
                            重置筛选
                        </Button>
                    </div>
                ) : (
                    <div
                        className={cn(
                            detailWorkspaceStyles.dataTableWrapper,
                            detailWorkspaceStyles.inlineTableSurface,
                            "[--table-header:var(--surface-sunken)]",
                        )}
                    >
                        <Table className="min-w-[520px] table-fixed">
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="w-10">
                                        <NativeCheckbox
                                            id={`${prefix}-select-all-addresses`}
                                            aria-label="全选可移除的地址"
                                            checked={
                                                selectable.length > 0 &&
                                                selected.length ===
                                                    selectable.length
                                            }
                                            indeterminate={
                                                selected.length > 0 &&
                                                selected.length <
                                                    selectable.length
                                            }
                                            disabled={
                                                disabled ||
                                                selectable.length === 0
                                            }
                                            onCheckedChange={(checked) => {
                                                const next = new Set(
                                                    selectedIds,
                                                )
                                                for (const item of selectable) {
                                                    if (checked) {
                                                        next.add(
                                                            item.allocation_id,
                                                        )
                                                    } else {
                                                        next.delete(
                                                            item.allocation_id,
                                                        )
                                                    }
                                                }
                                                onSelectionChange(next)
                                            }}
                                        />
                                    </TableHead>
                                    <TableHead>收货信息</TableHead>
                                    <TableHead className="w-28 text-right">
                                        数量
                                    </TableHead>
                                    <TableHead className="w-24 text-right">
                                        操作
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {visibleAllocations.map((allocation) => {
                                    const id = allocation.allocation_id
                                    const rowPrefix = `${prefix}-address-${toAutomationIdSegment(id)}`
                                    const { frozen, occupied } =
                                        allocationRestrictions(inquiry, id)
                                    const incomplete =
                                        !isAllocationAddressComplete(allocation)
                                    const draft = draftQuantities[id]
                                    const activeDraft =
                                        draft &&
                                        draft.baseQuantity ===
                                            allocation.quantity
                                            ? draft
                                            : undefined
                                    const displayQuantity = activeDraft
                                        ? activeDraft.text
                                        : allocation.quantity

                                    return (
                                        <TableRow
                                            key={id}
                                            data-state={
                                                selectedIds.has(id)
                                                    ? "selected"
                                                    : undefined
                                            }
                                        >
                                            <TableCell className="py-2.5 align-top">
                                                <div className="pt-1">
                                                    <NativeCheckbox
                                                        id={`${rowPrefix}-select`}
                                                        aria-label={`选择${allocation.recipient || "未填写收货人"}的地址`}
                                                        title={
                                                            occupied
                                                                ? "已有销售占用，不可移除"
                                                                : undefined
                                                        }
                                                        checked={
                                                            !occupied &&
                                                            selectedIds.has(id)
                                                        }
                                                        disabled={
                                                            disabled || occupied
                                                        }
                                                        onCheckedChange={(
                                                            checked,
                                                        ) => {
                                                            const next =
                                                                new Set(
                                                                    selectedIds,
                                                                )
                                                            if (checked)
                                                                next.add(id)
                                                            else next.delete(id)
                                                            onSelectionChange(
                                                                next,
                                                            )
                                                        }}
                                                    />
                                                </div>
                                            </TableCell>
                                            <TableCell className="py-2.5 whitespace-normal align-top">
                                                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                                                    <span className="font-medium">
                                                        {allocation.recipient ||
                                                            "未填写收货人"}
                                                    </span>
                                                    <span className="num text-xs text-muted-foreground">
                                                        {allocation.phone ||
                                                            "未填写电话"}
                                                    </span>
                                                    {occupied ? (
                                                        <StatusBadge
                                                            tone="neutral"
                                                            label="已占用"
                                                        />
                                                    ) : incomplete ? (
                                                        <StatusBadge
                                                            tone="warning"
                                                            label="待补全"
                                                        />
                                                    ) : null}
                                                </div>
                                                <p className="mt-1 text-xs text-muted-foreground wrap-anywhere">
                                                    {allocation.region_name ||
                                                        (allocation.region_code ? (
                                                            <RegionName
                                                                code={
                                                                    allocation.region_code
                                                                }
                                                            />
                                                        ) : (
                                                            "未选择地区"
                                                        ))}{" "}
                                                    {allocation.address ||
                                                        "未填写详细地址"}
                                                </p>
                                            </TableCell>
                                            <TableCell className="py-2.5 text-right align-top">
                                                {onQuantityChange ? (
                                                    <div className="space-y-1">
                                                        <div className="flex items-center justify-end gap-1">
                                                            <Input
                                                                id={`${rowPrefix}-quantity`}
                                                                size="sm"
                                                                inputMode="decimal"
                                                                aria-label={`${allocation.recipient || "地址"}配送数量`}
                                                                aria-invalid={
                                                                    Boolean(
                                                                        activeDraft?.error,
                                                                    ) ||
                                                                    undefined
                                                                }
                                                                disabled={
                                                                    disabled
                                                                }
                                                                className="num min-w-0 flex-1 text-right"
                                                                value={
                                                                    displayQuantity
                                                                }
                                                                onFocus={(
                                                                    event,
                                                                ) =>
                                                                    event.currentTarget.select()
                                                                }
                                                                onChange={(
                                                                    event,
                                                                ) =>
                                                                    handleInlineQuantityInput(
                                                                        allocation,
                                                                        event
                                                                            .target
                                                                            .value,
                                                                    )
                                                                }
                                                            />
                                                            {unit ? (
                                                                <span className="shrink-0 text-xs text-muted-foreground">
                                                                    {unit}
                                                                </span>
                                                            ) : null}
                                                        </div>
                                                        {activeDraft?.error ? (
                                                            <p className="text-tiny text-destructive">
                                                                {
                                                                    activeDraft.error
                                                                }
                                                            </p>
                                                        ) : null}
                                                    </div>
                                                ) : (
                                                    <QuantityValue
                                                        value={
                                                            allocation.quantity
                                                        }
                                                        unit={unit}
                                                    />
                                                )}
                                            </TableCell>
                                            <TableCell className="py-2.5 align-top">
                                                <TableRowActions
                                                    moreId={`${rowPrefix}-more`}
                                                    moreIconOnly
                                                    moreLabel={`${allocation.recipient || "配送地址"}更多操作`}
                                                    actions={[
                                                        {
                                                            id: `${rowPrefix}-edit`,
                                                            label: frozen
                                                                ? "调整数量"
                                                                : "编辑",
                                                            icon: PencilIcon,
                                                            disabled,
                                                            onClick: () =>
                                                                onEdit(
                                                                    allocation,
                                                                ),
                                                        },
                                                        {
                                                            id: `${rowPrefix}-replace`,
                                                            label: "替换地址",
                                                            icon: ReplaceIcon,
                                                            hidden: !frozen,
                                                            disabled:
                                                                disabled ||
                                                                occupied,
                                                            disabledReason:
                                                                occupied
                                                                    ? "已有销售占用，不可替换地址"
                                                                    : undefined,
                                                            placement: "inline",
                                                            onClick: () =>
                                                                onEdit(
                                                                    allocation,
                                                                    true,
                                                                ),
                                                        },
                                                        {
                                                            id: `${rowPrefix}-remove`,
                                                            label: "移除地址",
                                                            icon: Trash2Icon,
                                                            destructive: true,
                                                            disabled:
                                                                disabled ||
                                                                occupied,
                                                            disabledReason:
                                                                occupied
                                                                    ? "已有销售占用，不可移除地址"
                                                                    : undefined,
                                                            onClick: () =>
                                                                onRemove(
                                                                    new Set([
                                                                        id,
                                                                    ]),
                                                                ),
                                                        },
                                                    ]}
                                                />
                                            </TableCell>
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </div>
                )}
                {selectable.length < visibleAllocations.length && (
                    <p className="text-xs text-muted-foreground">
                        已有销售占用的地址不参与批量移除。
                    </p>
                )}
            </section>
        </TableToolbarScope>
    )
}

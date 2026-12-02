"use client"

import * as React from "react"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    LockIcon,
    MapPinIcon,
    PencilIcon,
    SearchIcon,
    Trash2Icon,
    XIcon,
} from "lucide-react"
import { z } from "zod"

import { DetailFormGrid, detailWorkspaceStyles } from "@/components/business"
import { toFieldErrors, useAppForm } from "@/components/form"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { type RegionIndex } from "@/features/regions"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import {
    applyUnifiedAddressToArrangement,
    getLineAllocationStatus,
    removeAddressAcrossArrangement,
    replaceAddressAcrossArrangement,
    type ArrangementEditAddressGroup,
    type ArrangementEditLine,
    type ArrangementEditableSummary,
    type UnifiedAddressValue,
} from "../lib/arrangement-editor-model"
import { formatArrangementQuantity } from "../lib/arrangement-model"
import { DeliveryRegionField } from "./delivery-region-field"
import { DeliverySmartPaste } from "./delivery-smart-paste"

const ADDRESS_PAGE_SIZE = 50

const overviewEditSchema = z.object({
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
            "联系电话不能使用科学计数法",
        ),
    region_code: z.string().min(1, "请选择收货地区（到区县）"),
    address: z
        .string()
        .trim()
        .min(1, "请填写详细地址")
        .max(512, "详细地址最多 512 个字"),
})

export function ArrangementWorkspaceAddressPane({
    prefix,
    lines,
    summary,
    regions,
    disabled = false,
    onUpdateLines,
    onInspectLine,
}: {
    prefix: string
    lines: ArrangementEditLine[]
    summary: ArrangementEditableSummary
    regions?: RegionIndex
    disabled?: boolean
    onUpdateLines: (nextLines: ArrangementEditLine[]) => void
    onInspectLine: (lineId: string) => void
}) {
    const [search, setSearch] = React.useState("")
    const [onlyShipped, setOnlyShipped] = React.useState(false)
    const [page, setPage] = React.useState(0)
    const [editingKey, setEditingKey] = React.useState<string | null>(null)
    const [expandedKey, setExpandedKey] = React.useState<string | null>(null)

    const filteredGroups = React.useMemo(() => {
        const needle = search.trim().toLowerCase()
        return summary.addressGroups.filter((group) => {
            if (onlyShipped && !group.hasShipped) return false
            if (!needle) return true
            return [
                group.recipient,
                group.phone,
                group.region_name,
                group.address,
                group.fullAddress,
                ...group.lineNames,
            ].some((field) => field.toLowerCase().includes(needle))
        })
    }, [onlyShipped, search, summary.addressGroups])

    const totalPages = Math.max(
        1,
        Math.ceil(filteredGroups.length / ADDRESS_PAGE_SIZE),
    )
    const safePage = Math.min(page, totalPages - 1)
    const pagedGroups = filteredGroups.slice(
        safePage * ADDRESS_PAGE_SIZE,
        (safePage + 1) * ADDRESS_PAGE_SIZE,
    )

    React.useEffect(() => {
        setPage(0)
    }, [search, onlyShipped])

    const firstPendingLine = lines.find(
        (line) => !getLineAllocationStatus(line).complete,
    )

    const handleBulkUpdateAddress = (
        oldKey: string,
        next: UnifiedAddressValue,
    ) => {
        const result = replaceAddressAcrossArrangement(
            lines,
            oldKey,
            next,
            regions,
        )
        onUpdateLines(result.nextLines)
        setEditingKey(null)
        const extras: string[] = []
        if (result.splitShippedLineCount > 0) {
            extras.push(
                `${result.splitShippedLineCount} 项含已发商品已保留原地址并拆分迁移未发数量`,
            )
        }
        if (result.skippedShippedLineCount > 0) {
            extras.push(
                `${result.skippedShippedLineCount} 项已全部发货保持原地址`,
            )
        }
        toast.add({
            title: "已同步更新收货地址",
            description:
                result.updatedLineCount > 0
                    ? `已更新 ${result.updatedLineCount} 项商品的未发收货信息。${extras.join("；")}`
                    : extras.join("；") || "未发现可调整的未发地址。",
            type: result.updatedLineCount > 0 ? "success" : "warning",
            timeout: 4000,
        })
    }

    const handleFillPending = (group: ArrangementEditAddressGroup) => {
        const result = applyUnifiedAddressToArrangement(
            lines,
            {
                recipient: group.recipient,
                phone: group.phone,
                region_code: group.region_code,
                region_name: group.region_name,
                address: group.address,
            },
            "pending_only",
            regions,
        )
        if (result.updatedLineCount === 0) return
        onUpdateLines(result.nextLines)
        toast.add({
            title: "已填补待补商品",
            description: `已将 ${result.updatedLineCount} 项待补商品的剩余数量分配到「${group.recipient}」。`,
            type: "success",
            timeout: 3000,
        })
    }

    const handleApplyToAll = (group: ArrangementEditAddressGroup) => {
        const result = applyUnifiedAddressToArrangement(
            lines,
            {
                recipient: group.recipient,
                phone: group.phone,
                region_code: group.region_code,
                region_name: group.region_name,
                address: group.address,
            },
            "all_unshipped",
            regions,
        )
        onUpdateLines(result.nextLines)
        toast.add({
            title: "已设为全单统一地址",
            description:
                result.preservedShippedLineCount > 0
                    ? `已为 ${result.updatedLineCount} 项商品分配未发数量，${result.preservedShippedLineCount} 项含已发记录已原样保留。`
                    : `全部 ${result.updatedLineCount} 项商品将按各自数量送到该地址。`,
            type: "success",
            timeout: 3500,
        })
    }

    const handleRemoveGroup = (group: ArrangementEditAddressGroup) => {
        const result = removeAddressAcrossArrangement(lines, group.key, regions)
        if (result.affectedLineCount === 0) return
        onUpdateLines(result.nextLines)
        toast.add({
            title: "已移除未发收货地址",
            description:
                result.skippedShippedLineCount > 0
                    ? `已从 ${result.affectedLineCount} 项商品中移除未发分配，${result.skippedShippedLineCount} 项已发货部分保持锁定。`
                    : `已从 ${result.affectedLineCount} 项商品中移除「${group.recipient}」的地址。`,
            type: "success",
            timeout: 3000,
        })
    }

    return (
        <div className="space-y-4">
            {summary.pendingLineCount > 0 && firstPendingLine ? (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-warning-border/70 bg-warning-soft/55 px-3.5 py-2.5 text-body-compact">
                    <span className="text-warning-soft-foreground">
                        尚有{" "}
                        <span className="num font-semibold">
                            {summary.pendingLineCount}
                        </span>{" "}
                        项商品未配齐收货地址
                    </span>
                    <Button
                        id={`${prefix}-overview-jump-pending`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        className={detailWorkspaceStyles.inlineLinkButton}
                        onClick={() => onInspectLine(firstPendingLine.lineId)}
                    >
                        按商品配置
                    </Button>
                </div>
            ) : null}

            {summary.addressGroups.length > 0 ? (
                <div className="flex flex-wrap items-center gap-2">
                    <div className="relative min-w-52 flex-1">
                        <SearchIcon
                            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                            aria-hidden="true"
                        />
                        <Input
                            id={`${prefix}-overview-search`}
                            size="sm"
                            value={search}
                            onChange={(event) => setSearch(event.target.value)}
                            placeholder="按收货人、电话、省市区、地址或商品名搜索…"
                            className="pr-7 pl-8"
                        />
                        {search ? (
                            <Button
                                id={`${prefix}-overview-search-clear`}
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="清空搜索"
                                className="absolute top-1/2 right-1 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                                onClick={() => setSearch("")}
                            >
                                <XIcon className="size-3" aria-hidden="true" />
                            </Button>
                        ) : null}
                    </div>
                    {summary.shippedLineCount > 0 ? (
                        <Button
                            id={`${prefix}-overview-filter-shipped`}
                            type="button"
                            variant="ghost"
                            size="sm"
                            aria-pressed={onlyShipped}
                            className={cn(
                                detailWorkspaceStyles.subtleButton,
                                onlyShipped &&
                                    "border-primary/25 bg-sidebar-accent text-sidebar-accent-foreground hover:bg-sidebar-accent",
                            )}
                            onClick={() => setOnlyShipped((v) => !v)}
                        >
                            含已发锁定
                        </Button>
                    ) : null}
                    <span className="num text-xs text-muted-foreground">
                        共 {filteredGroups.length} 个地址
                    </span>
                </div>
            ) : null}

            {summary.addressGroups.length === 0 ? (
                <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-12 text-center">
                    <MapPinIcon
                        className="size-5 text-muted-foreground"
                        aria-hidden="true"
                    />
                    <p className="font-medium text-foreground">
                        当前尚未填写任何收货地址
                    </p>
                    <p className="max-w-sm text-xs text-muted-foreground">
                        可点击顶栏「设为统一地址」，或切换到「批量导入/导出」上传
                        Excel / 粘贴多行客户地址，也可以按商品逐项添加。
                    </p>
                </div>
            ) : filteredGroups.length === 0 ? (
                <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-10 text-center">
                    <p className="font-medium text-foreground">
                        未找到匹配的收货地址
                    </p>
                    <Button
                        id={`${prefix}-overview-reset-filter`}
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => {
                            setSearch("")
                            setOnlyShipped(false)
                        }}
                    >
                        清空筛选
                    </Button>
                </div>
            ) : (
                <>
                    <div className="divide-y divide-border/70 rounded-lg border border-border/75">
                        {pagedGroups.map((group) => {
                            const seg = group.idSegment
                            const isEditing = editingKey === group.key
                            const isExpanded = expandedKey === group.key
                            return (
                                <div key={group.key} className="space-y-3 p-4">
                                    <div className="flex flex-wrap items-start justify-between gap-3">
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-medium text-foreground">
                                                    {group.recipient ||
                                                        "待填收货人"}
                                                </span>
                                                <span className="num text-xs text-muted-foreground">
                                                    {group.phone || "待填电话"}
                                                </span>
                                                <span className="num rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground">
                                                    覆盖 {group.lineCount}{" "}
                                                    项商品
                                                </span>
                                                {group.hasShipped ? (
                                                    <StatusBadge
                                                        tone="info"
                                                        appearance="quiet"
                                                        icon={LockIcon}
                                                        label={
                                                            group.allShippedLocked
                                                                ? "已发锁定"
                                                                : "含已发"
                                                        }
                                                    />
                                                ) : null}
                                            </div>
                                            <p className="break-words text-xs text-muted-foreground">
                                                {group.fullAddress ||
                                                    "未选地区"}
                                            </p>
                                        </div>

                                        <div className="flex shrink-0 flex-wrap items-center gap-1">
                                            {!group.allShippedLocked ? (
                                                <Button
                                                    id={`${prefix}-overview-${seg}-edit`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="xs"
                                                    disabled={disabled}
                                                    className={
                                                        detailWorkspaceStyles.subtleButton
                                                    }
                                                    onClick={() =>
                                                        setEditingKey(
                                                            isEditing
                                                                ? null
                                                                : group.key,
                                                        )
                                                    }
                                                >
                                                    <PencilIcon
                                                        className="size-3"
                                                        aria-hidden="true"
                                                    />
                                                    {isEditing
                                                        ? "取消编辑"
                                                        : "统一修改"}
                                                </Button>
                                            ) : null}
                                            {summary.pendingLineCount > 0 ? (
                                                <Button
                                                    id={`${prefix}-overview-${seg}-fill-pending`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="xs"
                                                    disabled={disabled}
                                                    className={
                                                        detailWorkspaceStyles.inlineLinkButton
                                                    }
                                                    onClick={() =>
                                                        handleFillPending(group)
                                                    }
                                                >
                                                    填补待补项
                                                </Button>
                                            ) : null}
                                            {group.lineCount < lines.length ? (
                                                <Button
                                                    id={`${prefix}-overview-${seg}-apply-all`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="xs"
                                                    disabled={disabled}
                                                    className={
                                                        detailWorkspaceStyles.quietButton
                                                    }
                                                    onClick={() =>
                                                        handleApplyToAll(group)
                                                    }
                                                >
                                                    设为全单统一
                                                </Button>
                                            ) : null}
                                            <Button
                                                id={`${prefix}-overview-${seg}-remove`}
                                                type="button"
                                                variant="ghost"
                                                size="icon-sm"
                                                disabled={
                                                    disabled ||
                                                    group.allShippedLocked
                                                }
                                                aria-label={
                                                    group.allShippedLocked
                                                        ? "已发货地址不可移除"
                                                        : `移除 ${group.recipient} 的未发收货地址`
                                                }
                                                title={
                                                    group.allShippedLocked
                                                        ? "已发地址不可移除"
                                                        : "移除未发地址"
                                                }
                                                className={
                                                    detailWorkspaceStyles.quietDangerButton
                                                }
                                                onClick={() =>
                                                    handleRemoveGroup(group)
                                                }
                                            >
                                                <Trash2Icon
                                                    className="size-3.5"
                                                    aria-hidden="true"
                                                />
                                            </Button>
                                        </div>
                                    </div>

                                    {isEditing ? (
                                        <OverviewAddressEditForm
                                            idPrefix={`${prefix}-overview-${seg}`}
                                            initial={group}
                                            disabled={disabled}
                                            onCancel={() => setEditingKey(null)}
                                            onSave={(next) =>
                                                handleBulkUpdateAddress(
                                                    group.key,
                                                    next,
                                                )
                                            }
                                        />
                                    ) : null}

                                    <div className="flex flex-wrap items-center gap-1.5 text-xs">
                                        <button
                                            id={`${prefix}-overview-${seg}-lines-toggle`}
                                            type="button"
                                            className="cursor-pointer text-muted-foreground hover:text-primary"
                                            onClick={() =>
                                                setExpandedKey(
                                                    isExpanded
                                                        ? null
                                                        : group.key,
                                                )
                                            }
                                        >
                                            {isExpanded
                                                ? "收起关联商品"
                                                : `查看关联商品（${group.lineNames.slice(0, 2).join("、")}${group.lineCount > 2 ? ` 等 ${group.lineCount} 项` : ""}）`}
                                        </button>
                                    </div>

                                    {isExpanded ? (
                                        <div className="flex flex-wrap gap-1.5 pt-1">
                                            {group.items.map((item) => (
                                                <button
                                                    key={item.lineId}
                                                    id={`${prefix}-overview-${seg}-line-${toAutomationIdSegment(item.lineId)}`}
                                                    type="button"
                                                    className="inline-flex max-w-full cursor-pointer items-center gap-1.5 rounded-md border border-border/70 bg-surface-sunken/70 px-2 py-1 text-xs text-foreground transition-colors hover:border-primary/40 hover:text-primary"
                                                    onClick={() =>
                                                        onInspectLine(
                                                            item.lineId,
                                                        )
                                                    }
                                                >
                                                    <span className="truncate">
                                                        {item.itemName}
                                                    </span>
                                                    <span className="num shrink-0 font-medium">
                                                        ×{" "}
                                                        {formatArrangementQuantity(
                                                            item.quantity,
                                                            item.unit,
                                                        )}
                                                    </span>
                                                    {item.hasShipped ? (
                                                        <span className="num shrink-0 text-info-soft-foreground">
                                                            (已发{" "}
                                                            {formatArrangementQuantity(
                                                                item.shippedQuantity,
                                                                item.unit,
                                                            )}
                                                            )
                                                        </span>
                                                    ) : null}
                                                </button>
                                            ))}
                                        </div>
                                    ) : null}
                                </div>
                            )
                        })}
                    </div>

                    {totalPages > 1 ? (
                        <div className="flex items-center justify-between text-xs text-muted-foreground">
                            <span className="num">
                                第 {safePage * ADDRESS_PAGE_SIZE + 1}–
                                {Math.min(
                                    (safePage + 1) * ADDRESS_PAGE_SIZE,
                                    filteredGroups.length,
                                )}{" "}
                                / {filteredGroups.length} 个地址
                            </span>
                            <div className="flex items-center gap-1">
                                <Button
                                    id={`${prefix}-overview-prev-page`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={safePage === 0}
                                    onClick={() =>
                                        setPage((p) => Math.max(0, p - 1))
                                    }
                                >
                                    <ChevronLeftIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                    上一页
                                </Button>
                                <Button
                                    id={`${prefix}-overview-next-page`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={safePage >= totalPages - 1}
                                    onClick={() =>
                                        setPage((p) =>
                                            Math.min(totalPages - 1, p + 1),
                                        )
                                    }
                                >
                                    下一页
                                    <ChevronRightIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                </Button>
                            </div>
                        </div>
                    ) : null}
                </>
            )}
        </div>
    )
}

function OverviewAddressEditForm({
    idPrefix,
    initial,
    disabled,
    onCancel,
    onSave,
}: {
    idPrefix: string
    initial: ArrangementEditAddressGroup
    disabled?: boolean
    onCancel: () => void
    onSave: (value: UnifiedAddressValue) => void
}) {
    const form = useAppForm({
        defaultValues: {
            recipient: initial.recipient,
            phone: initial.phone,
            region_code: initial.region_code,
            address: initial.address,
        },
        validators: { onChange: overviewEditSchema },
        onSubmit: ({ value }) => {
            onSave({
                recipient: value.recipient.trim(),
                phone: value.phone.trim(),
                region_code: value.region_code,
                address: value.address.trim(),
            })
        },
    })

    return (
        <form
            noValidate
            onSubmit={(event) => {
                event.preventDefault()
                event.stopPropagation()
                void form.handleSubmit()
            }}
        >
            <DetailFormGrid
                layout="stack"
                className="space-y-3 rounded-lg border border-primary/25 bg-surface-sunken/60 p-3.5"
            >
                <p className="text-xs text-muted-foreground">
                    {initial.hasShipped
                        ? "已发数量将继续锁定在原地址；未发数量将拆分并同步更新到新地址。"
                        : `保存后将同步更新所有使用此地址的 ${initial.lineCount} 项商品，各商品分配数量保持不变。`}
                </p>

                <DeliverySmartPaste
                    idPrefix={idPrefix}
                    disabled={disabled}
                    onParsed={(parsed) => {
                        if (parsed.recipient) {
                            form.setFieldValue("recipient", parsed.recipient)
                        }
                        if (parsed.phone) {
                            form.setFieldValue("phone", parsed.phone)
                        }
                        if (parsed.region_code) {
                            form.setFieldValue(
                                "region_code",
                                parsed.region_code,
                            )
                        }
                        if (parsed.address) {
                            form.setFieldValue("address", parsed.address)
                        }
                    }}
                />

                <div className="grid gap-3 sm:grid-cols-2">
                    <form.AppField name="recipient">
                        {(field) => (
                            <field.TextField
                                id={`${idPrefix}-edit-recipient`}
                                label="收货人"
                                disabled={disabled}
                                required
                            />
                        )}
                    </form.AppField>
                    <form.AppField name="phone">
                        {(field) => (
                            <field.TextField
                                id={`${idPrefix}-edit-phone`}
                                label="联系电话"
                                type="tel"
                                disabled={disabled}
                                required
                            />
                        )}
                    </form.AppField>
                </div>
                <form.AppField name="region_code">
                    {(field) => (
                        <DeliveryRegionField
                            id={`${idPrefix}-edit-region`}
                            required
                            disabled={disabled}
                            value={field.state.value}
                            onValueChange={(code) => field.handleChange(code)}
                            onBlur={field.handleBlur}
                            invalid={
                                field.state.meta.isTouched &&
                                !field.state.meta.isValid
                            }
                            errors={toFieldErrors(field.state.meta.errors)}
                        />
                    )}
                </form.AppField>
                <form.AppField name="address">
                    {(field) => (
                        <field.TextField
                            id={`${idPrefix}-edit-address`}
                            label="详细地址"
                            disabled={disabled}
                            required
                        />
                    )}
                </form.AppField>
                <div className="flex justify-end gap-2">
                    <Button
                        id={`${idPrefix}-edit-cancel`}
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={disabled}
                        onClick={onCancel}
                    >
                        取消
                    </Button>
                    <form.AppForm>
                        <form.SubmitButton
                            id={`${idPrefix}-edit-save`}
                            size="sm"
                            disabled={disabled}
                            label={`同步更新 ${initial.lineCount} 项`}
                        />
                    </form.AppForm>
                </div>
            </DetailFormGrid>
        </form>
    )
}

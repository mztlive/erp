"use client"

import * as React from "react"
import { useStore } from "@tanstack/react-form"
import {
    ChevronDownIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    ChevronUpIcon,
    CircleAlertIcon,
    MapPinIcon,
    PencilIcon,
    SearchIcon,
    SparklesIcon,
    XIcon,
} from "lucide-react"
import { z } from "zod"
import {
    DetailFormGrid,
    DetailWorkspaceTabs,
    OptionCombobox,
    detailWorkspaceStyles,
} from "@/components/business"
import { toFieldErrors, useAppForm, withForm } from "@/components/form"
import { Button } from "@/components/ui/button"
import { FieldError } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { RequiredMark } from "@/components/ui/required-mark"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import {
    RegionCascadeSelect,
    RegionName,
    regionFullName,
    useRegionIndex,
} from "@/features/regions"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { deliveryProgress } from "../lib/delivery-progress"
import {
    applyAddressToUnsetPhysicalLines,
    summarizeInquiryDelivery,
    syncAddressAcrossInquiryLines,
    type InquiryAddressGroup,
    type InquiryAddressInput,
    type InquiryDeliverySummary,
} from "../lib/demand-delivery-pool"
import { demandFormDefaults } from "../lib/demand-form"
import type { InquiryLine, SalesInquiry } from "../types"
import { InquiryDeliveryEditor } from "./inquiry-delivery-editor"

export type InquiryDeliveryWorkspaceTab = "product" | "overview"

const editOverviewAddressSchema = z.object({
    recipient: z
        .string()
        .trim()
        .min(1, "请填写收货人")
        .max(64, "收货人最多 64 个字"),
    phone: z
        .string()
        .trim()
        .min(1, "请填写联系电话")
        .max(32, "联系电话最多 32 个字符"),
    region_code: z.string().min(1, "请选择收货地区（到区县）"),
    address: z
        .string()
        .trim()
        .min(1, "请填写详细地址")
        .max(512, "详细地址最多 512 个字"),
})

/**
 * 询价配送双视角工作台（作为 `inquiry-demand-lines.tsx` 既有 `<SheetContent>` 的内部子组件渲染）：
 * - 「按商品分配」：支持 `[上一项 | 当前/总数 | 下一项]` 与 `[下一待完善 M]` 快速切换条，以及 `InquiryDeliveryEditor`；
 * - 「按地址总览」：跨全部商品去重聚合收货地址，支持搜索、查看关联商品数、跨商品同步改址与一键补齐未设地址实物行。
 */
export const InquiryDeliveryWorkspace = withForm({
    defaultValues: demandFormDefaults,
    props: {
        tab: "product" as InquiryDeliveryWorkspaceTab,
        onTabChange: (() => undefined) as (
            tab: InquiryDeliveryWorkspaceTab,
        ) => void,
        activeLineId: null as string | null,
        onActiveLineIdChange: (() => undefined) as (
            lineId: string | null,
        ) => void,
        inquiry: undefined as SalesInquiry | undefined,
        disabled: false,
        unitLabel: (() => "") as (code: string) => string,
        skuImages: undefined as
            | ReadonlyMap<string, string | undefined>
            | undefined,
        deliverySummary: undefined as InquiryDeliverySummary | undefined,
    },
    render: function DeliveryWorkspace({
        form,
        tab,
        onTabChange,
        activeLineId,
        onActiveLineIdChange,
        inquiry,
        disabled,
        unitLabel,
        skuImages,
        deliverySummary,
    }) {
        const lines = useStore(form.store, (state) => state.values.draft.lines)
        const computedSummary = React.useMemo(
            () => deliverySummary ?? summarizeInquiryDelivery(lines, inquiry),
            [deliverySummary, inquiry, lines],
        )

        const activeIndex = lines.findIndex(
            (line) => line.line_id === activeLineId,
        )
        const resolvedIndex = activeIndex >= 0 ? activeIndex : 0
        const activeLine = lines[resolvedIndex] ?? null

        return (
            <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                <div className="shrink-0 border-b border-border/60 bg-card px-sheet-inline">
                    <DetailWorkspaceTabs
                        value={tab}
                        onValueChange={(next) =>
                            onTabChange(next as InquiryDeliveryWorkspaceTab)
                        }
                        ariaLabel="配送配置视角"
                        tabIdPrefix="sales-inquiry-delivery-workspace-tab"
                        items={[
                            {
                                id: "product",
                                label: "按商品分配",
                                badge: (
                                    <span
                                        className={cn(
                                            "num rounded-sm px-1.5 py-0.5 text-tiny leading-none font-medium transition-colors",
                                            tab === "product"
                                                ? "bg-sidebar-accent text-primary"
                                                : "bg-muted text-muted-foreground",
                                        )}
                                    >
                                        {lines.length}
                                    </span>
                                ),
                            },
                            {
                                id: "overview",
                                label: "按地址总览",
                                badge: (
                                    <span
                                        className={cn(
                                            "num rounded-sm px-1.5 py-0.5 text-tiny leading-none font-medium transition-colors",
                                            tab === "overview"
                                                ? "bg-sidebar-accent text-primary"
                                                : "bg-muted text-muted-foreground",
                                        )}
                                    >
                                        {computedSummary.uniqueAddressCount}
                                    </span>
                                ),
                            },
                        ]}
                    />
                </div>

                {tab === "product" && activeLine && lines.length > 1 ? (
                    <ProductAllocationBar
                        lines={lines}
                        activeLine={activeLine}
                        activeIndex={resolvedIndex}
                        onSelectLine={(lineId) => onActiveLineIdChange(lineId)}
                    />
                ) : null}

                <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-sheet-inline py-4">
                    {tab === "product" ? (
                        activeLine ? (
                            <InquiryDeliveryEditor
                                form={form}
                                key={activeLine.line_id}
                                line={activeLine}
                                unit={unitLabel(activeLine.unit_code)}
                                imageAssetId={skuImages?.get(activeLine.sku_id)}
                                index={resolvedIndex}
                                inquiry={inquiry}
                                disabled={disabled}
                            />
                        ) : (
                            <p className="py-12 text-center text-xs text-muted-foreground">
                                尚未添加询价商品。
                            </p>
                        )
                    ) : (
                        <AddressOverviewPane
                            lines={lines}
                            summary={computedSummary}
                            inquiry={inquiry}
                            disabled={disabled}
                            onInspectLine={(lineId) => {
                                onActiveLineIdChange(lineId)
                                onTabChange("product")
                            }}
                            onReplaceLines={(nextLines) => {
                                form.setFieldValue("draft.lines", nextLines)
                            }}
                        />
                    )}
                </div>
            </div>
        )
    },
})

function ProductAllocationBar({
    lines,
    activeLine,
    activeIndex,
    onSelectLine,
}: {
    lines: readonly InquiryLine[]
    activeLine: InquiryLine
    activeIndex: number
    onSelectLine: (lineId: string) => void
}) {
    const pendingLines = React.useMemo(
        () => lines.filter((line) => !deliveryProgress(line).complete),
        [lines],
    )

    const productOptions = React.useMemo(
        () =>
            lines.map((line, index) => {
                const progress = deliveryProgress(line)
                return {
                    value: line.line_id,
                    label: `#${index + 1} ${line.product_name}`,
                    keywords: `${line.sku_code} ${line.specification ?? ""} ${progress.label}`,
                }
            }),
        [lines],
    )

    const prevLine = activeIndex > 0 ? lines[activeIndex - 1] : undefined
    const nextLine =
        activeIndex < lines.length - 1 ? lines[activeIndex + 1] : undefined

    // 查找当前位置之后的下一个待完善商品；若后续没有则回环到第一个待完善商品。
    const nextPendingLine =
        lines
            .slice(activeIndex + 1)
            .find((line) => !deliveryProgress(line).complete) ??
        pendingLines.find((line) => line.line_id !== activeLine.line_id)

    const otherPendingCount = pendingLines.filter(
        (line) => line.line_id !== activeLine.line_id,
    ).length

    return (
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border/60 bg-surface-sunken/55 px-sheet-inline py-2">
            <div className="flex min-w-0 flex-1 items-center gap-2">
                <div className="inline-flex h-control-sm shrink-0 items-center overflow-hidden rounded-md border border-border bg-card">
                    <Button
                        id="sales-inquiry-delivery-prev-line"
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        className="h-full w-7 rounded-none border-r border-border/70 text-muted-foreground hover:text-foreground"
                        aria-label="上一项"
                        title="上一项"
                        disabled={!prevLine}
                        onClick={() =>
                            prevLine && onSelectLine(prevLine.line_id)
                        }
                    >
                        <ChevronLeftIcon
                            className="size-3.5"
                            aria-hidden="true"
                        />
                    </Button>
                    <span className="num min-w-12 px-2 text-center text-xs font-medium text-muted-foreground">
                        {activeIndex + 1} / {lines.length}
                    </span>
                    <Button
                        id="sales-inquiry-delivery-next-line"
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        className="h-full w-7 rounded-none border-l border-border/70 text-muted-foreground hover:text-foreground"
                        aria-label="下一项"
                        title="下一项"
                        disabled={!nextLine}
                        onClick={() =>
                            nextLine && onSelectLine(nextLine.line_id)
                        }
                    >
                        <ChevronRightIcon
                            className="size-3.5"
                            aria-hidden="true"
                        />
                    </Button>
                </div>

                <div className="min-w-44 flex-1">
                    <OptionCombobox
                        id="sales-inquiry-delivery-line-jump"
                        aria-label="切换商品"
                        size="sm"
                        allowClear={false}
                        inputClassName="bg-card"
                        options={productOptions}
                        value={activeLine.line_id}
                        onValueChange={(value) => {
                            if (value) onSelectLine(value)
                        }}
                    />
                </div>
            </div>

            {pendingLines.length > 0 ? (
                <Button
                    id="sales-inquiry-delivery-next-pending"
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="h-control-sm shrink-0 border border-warning-border/80 bg-warning-soft/75 px-2.5 text-xs font-medium text-warning-soft-foreground hover:bg-warning-soft"
                    disabled={!nextPendingLine}
                    onClick={() =>
                        nextPendingLine && onSelectLine(nextPendingLine.line_id)
                    }
                >
                    下一待完善{" "}
                    <span className="num">
                        {otherPendingCount > 0
                            ? otherPendingCount
                            : pendingLines.length}
                    </span>
                </Button>
            ) : null}
        </div>
    )
}

function AddressOverviewPane({
    lines,
    summary,
    inquiry,
    disabled,
    onInspectLine,
    onReplaceLines,
}: {
    lines: readonly InquiryLine[]
    summary: ReturnType<typeof summarizeInquiryDelivery>
    inquiry?: SalesInquiry
    disabled: boolean
    onInspectLine: (lineId: string) => void
    onReplaceLines: (nextLines: InquiryLine[]) => void
}) {
    const regions = useRegionIndex()
    const [search, setSearch] = React.useState("")
    const [editingKey, setEditingKey] = React.useState<string | null>(null)
    const [expandedKey, setExpandedKey] = React.useState<string | null>(null)

    const lineById = React.useMemo(
        () => new Map(lines.map((line) => [line.line_id, line])),
        [lines],
    )

    const filteredGroups = React.useMemo(() => {
        const needle = search.trim().toLowerCase()
        if (!needle) return summary.groups
        return summary.groups.filter((group) => {
            const regionText =
                group.region_name ||
                (regions.data && group.region_code
                    ? regionFullName(regions.data, group.region_code)
                    : "")
            return [
                group.recipient,
                group.phone,
                regionText,
                group.address,
                ...group.lineNames,
            ].some((field) => field.toLowerCase().includes(needle))
        })
    }, [regions.data, search, summary.groups])

    const firstUnsetPhysical = React.useMemo(
        () =>
            lines.find(
                (line) =>
                    line.fulfillment_kind === "physical" &&
                    line.allocations.length === 0,
            ),
        [lines],
    )

    const handleSyncUpdate = (
        oldKey: string,
        nextAddress: InquiryAddressInput,
    ) => {
        if (disabled) return
        const regionName =
            nextAddress.region_code && regions.data
                ? regionFullName(regions.data, nextAddress.region_code)
                : (nextAddress.region_name ?? "")
        const result = syncAddressAcrossInquiryLines(
            lines,
            oldKey,
            { ...nextAddress, region_name: regionName },
            inquiry,
        )
        onReplaceLines(result.nextLines)
        setEditingKey(null)
        toast.add({
            title: "已跨商品同步更新地址",
            description:
                result.skippedFrozenCount > 0
                    ? `已更新 ${result.affectedLineCount} 项商品的收件资料；已跳过 ${result.skippedFrozenCount} 条已冻结地址。`
                    : `已同步更新 ${result.affectedLineCount} 项商品的收件资料，各行数量保持不变。`,
            type: "success",
        })
    }

    const handleFillUnset = (group: InquiryAddressGroup) => {
        if (disabled) return
        const result = applyAddressToUnsetPhysicalLines(lines, {
            recipient: group.recipient,
            phone: group.phone,
            region_code: group.region_code,
            region_name: group.region_name,
            address: group.address,
        })
        if (result.updatedCount === 0) return
        onReplaceLines(result.nextLines)
        toast.add({
            title: "已补齐未设地址实物行",
            description: `已将 ${result.updatedCount} 项未设地址的实物商品设为「${group.recipient || "该收件人"}」的地址。`,
            type: "success",
        })
    }

    return (
        <div className="space-y-4">
            {summary.unsetPhysicalCount > 0 ? (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-warning-border/70 bg-warning-soft/50 px-3.5 py-2.5 text-body-compact">
                    <span className="flex items-center gap-1.5 text-warning-soft-foreground">
                        <CircleAlertIcon
                            className="size-3.5 shrink-0 text-warning"
                            aria-hidden="true"
                        />
                        <span>
                            尚有{" "}
                            <span className="num font-semibold">
                                {summary.unsetPhysicalCount}
                            </span>{" "}
                            项实物商品未设置配送地址
                        </span>
                    </span>
                    {firstUnsetPhysical ? (
                        <Button
                            id="sales-inquiry-overview-configure-unset"
                            type="button"
                            variant="ghost"
                            size="xs"
                            className={detailWorkspaceStyles.inlineLinkButton}
                            onClick={() =>
                                onInspectLine(firstUnsetPhysical.line_id)
                            }
                        >
                            前往逐项配置
                        </Button>
                    ) : null}
                </div>
            ) : null}

            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="relative min-w-52 flex-1">
                    <SearchIcon
                        className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        aria-hidden="true"
                    />
                    <Input
                        id="sales-inquiry-delivery-overview-search"
                        size="sm"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        placeholder="按收货人、电话、地区、详细地址或商品名称搜索…"
                        className="pr-7 pl-8"
                    />
                    {search ? (
                        <button
                            id="sales-inquiry-delivery-overview-search-clear"
                            type="button"
                            aria-label="清空地址搜索"
                            className="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer text-muted-foreground hover:text-foreground"
                            onClick={() => setSearch("")}
                        >
                            <XIcon className="size-3.5" aria-hidden="true" />
                        </button>
                    ) : null}
                </div>
                {summary.groups.length > 0 ? (
                    <span className="num shrink-0 text-xs text-muted-foreground">
                        共 {filteredGroups.length} 个地址
                    </span>
                ) : null}
            </div>

            {summary.groups.length === 0 ? (
                <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-12 text-center">
                    <MapPinIcon
                        className="size-5 text-muted-foreground"
                        aria-hidden="true"
                    />
                    <p className="text-body-compact font-medium text-foreground">
                        当前询价尚未设置配送地址
                    </p>
                    <p className="max-w-sm text-xs text-muted-foreground">
                        可在页面工具栏点击“统一设地址”，或切换到“按商品分配”为单个商品添加配送地址。
                    </p>
                </div>
            ) : filteredGroups.length === 0 ? (
                <p className="rounded-md border border-dashed px-4 py-8 text-center text-xs text-muted-foreground">
                    没有匹配「{search}」的配送地址。
                </p>
            ) : (
                <div className="space-y-3">
                    {filteredGroups.map((group) => {
                        const seg = toAutomationIdSegment(group.key).slice(
                            0,
                            24,
                        )
                        const isEditing = editingKey === group.key
                        const isExpanded = expandedKey === group.key
                        const allFrozen =
                            group.frozenCount >= group.allocationCount
                        return (
                            <div
                                key={group.key}
                                className="space-y-2.5 rounded-lg border border-border/75 bg-card p-3.5 transition-colors hover:border-border"
                            >
                                <div className="flex flex-wrap items-start justify-between gap-2">
                                    <div className="min-w-0 flex-1 space-y-1">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-medium text-foreground">
                                                {group.recipient ||
                                                    "未填收货人"}
                                            </span>
                                            <span className="num text-xs text-muted-foreground">
                                                {group.phone || "未填电话"}
                                            </span>
                                            <span className="num rounded-sm bg-muted px-1.5 py-0.5 text-tiny font-medium text-muted-foreground">
                                                关联 {group.lineCount} 项商品
                                            </span>
                                            {group.frozenCount > 0 ? (
                                                <StatusBadge
                                                    tone="neutral"
                                                    label={
                                                        allFrozen
                                                            ? "全部已冻结"
                                                            : `含 ${group.frozenCount} 条已冻结`
                                                    }
                                                />
                                            ) : null}
                                            {group.incomplete ? (
                                                <StatusBadge
                                                    tone="warning"
                                                    label="资料待补全"
                                                />
                                            ) : null}
                                        </div>
                                        <p className="flex items-start gap-1.5 text-xs text-muted-foreground wrap-anywhere">
                                            <MapPinIcon
                                                className="mt-0.5 size-3.5 shrink-0 text-muted-foreground/70"
                                                aria-hidden="true"
                                            />
                                            <span>
                                                {group.region_name ||
                                                    (group.region_code ? (
                                                        <RegionName
                                                            code={
                                                                group.region_code
                                                            }
                                                        />
                                                    ) : (
                                                        "未选地区"
                                                    ))}{" "}
                                                {group.address ||
                                                    "未填详细地址"}
                                            </span>
                                        </p>
                                    </div>

                                    <div className="flex shrink-0 flex-wrap items-center gap-1">
                                        {summary.unsetPhysicalCount > 0 &&
                                        !group.incomplete ? (
                                            <Button
                                                id={`sales-inquiry-overview-fill-${seg}`}
                                                type="button"
                                                variant="ghost"
                                                size="xs"
                                                className={
                                                    detailWorkspaceStyles.inlineLinkButton
                                                }
                                                disabled={disabled}
                                                onClick={() =>
                                                    handleFillUnset(group)
                                                }
                                            >
                                                <SparklesIcon
                                                    className="size-3.5"
                                                    aria-hidden="true"
                                                />
                                                补齐未设行（
                                                <span className="num">
                                                    {summary.unsetPhysicalCount}
                                                </span>
                                                ）
                                            </Button>
                                        ) : null}

                                        <Button
                                            id={`sales-inquiry-overview-edit-${seg}`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            disabled={disabled || allFrozen}
                                            title={
                                                allFrozen
                                                    ? "关联地址均已提交冻结，不可原地修改"
                                                    : undefined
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
                                                className="size-3.5"
                                                aria-hidden="true"
                                            />
                                            {isEditing ? "收起" : "编辑同步"}
                                        </Button>

                                        <Button
                                            id={`sales-inquiry-overview-expand-${seg}`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={() =>
                                                setExpandedKey(
                                                    isExpanded
                                                        ? null
                                                        : group.key,
                                                )
                                            }
                                        >
                                            {isExpanded ? (
                                                <ChevronUpIcon
                                                    className="size-3.5"
                                                    aria-hidden="true"
                                                />
                                            ) : (
                                                <ChevronDownIcon
                                                    className="size-3.5"
                                                    aria-hidden="true"
                                                />
                                            )}
                                            商品明细
                                        </Button>
                                    </div>
                                </div>

                                {isExpanded ? (
                                    <div className="space-y-0.5 rounded-md bg-surface-sunken/65 p-1.5">
                                        {group.lineIds.map((lineId) => {
                                            const line = lineById.get(lineId)
                                            if (!line) return null
                                            return (
                                                <div
                                                    key={lineId}
                                                    className="flex items-center justify-between gap-2 rounded-md px-2 py-1 text-xs transition-colors hover:bg-card"
                                                >
                                                    <span className="min-w-0 truncate text-foreground">
                                                        {line.product_name}{" "}
                                                        <span className="num text-muted-foreground">
                                                            ({line.sku_code})
                                                        </span>
                                                    </span>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="xs"
                                                        className={
                                                            detailWorkspaceStyles.inlineLinkButton
                                                        }
                                                        onClick={() =>
                                                            onInspectLine(
                                                                lineId,
                                                            )
                                                        }
                                                    >
                                                        调整该商品
                                                    </Button>
                                                </div>
                                            )
                                        })}
                                    </div>
                                ) : null}

                                {isEditing ? (
                                    <OverviewAddressInlineEditor
                                        group={group}
                                        seg={seg}
                                        disabled={disabled}
                                        onCancel={() => setEditingKey(null)}
                                        onSave={(next) =>
                                            handleSyncUpdate(group.key, next)
                                        }
                                    />
                                ) : null}
                            </div>
                        )
                    })}
                </div>
            )}
        </div>
    )
}

function OverviewAddressInlineEditor({
    group,
    seg,
    disabled,
    onCancel,
    onSave,
}: {
    group: InquiryAddressGroup
    seg: string
    disabled: boolean
    onCancel: () => void
    onSave: (next: InquiryAddressInput) => void
}) {
    const form = useAppForm({
        defaultValues: {
            recipient: group.recipient,
            phone: group.phone,
            region_code: group.region_code,
            address: group.address,
        },
        validators: { onSubmit: editOverviewAddressSchema },
        onSubmit: ({ value }) => {
            onSave({
                recipient: value.recipient,
                phone: value.phone,
                region_code: value.region_code,
                address: value.address,
            })
        },
    })

    return (
        <DetailFormGrid
            layout="stack"
            className="space-y-3 rounded-md border border-border/60 bg-surface-sunken/40 p-3"
        >
            <p className="text-xs text-muted-foreground">
                保存后将同步更新所有未冻结关联商品的收件资料（共{" "}
                <span className="num font-medium text-foreground">
                    {group.allocationCount - group.frozenCount}
                </span>{" "}
                条未冻结记录，数量保持不变）。
            </p>
            <div className="grid gap-3 sm:grid-cols-2">
                <form.AppField name="recipient">
                    {(field) => (
                        <field.TextField
                            id={`sales-inquiry-overview-edit-${seg}-recipient`}
                            label="收货人"
                            required
                            disabled={disabled}
                            className="gap-1.5"
                        />
                    )}
                </form.AppField>
                <form.AppField name="phone">
                    {(field) => (
                        <field.TextField
                            id={`sales-inquiry-overview-edit-${seg}-phone`}
                            label="联系电话"
                            type="tel"
                            required
                            disabled={disabled}
                            className="gap-1.5"
                        />
                    )}
                </form.AppField>
                <form.Field name="region_code">
                    {(field) => (
                        <div className="space-y-1.5 sm:col-span-2">
                            <Label
                                htmlFor={`sales-inquiry-overview-edit-${seg}-region-province`}
                            >
                                省 / 市 / 区县
                                <RequiredMark />
                            </Label>
                            <RegionCascadeSelect
                                idPrefix={`sales-inquiry-overview-edit-${seg}-region`}
                                disabled={disabled}
                                leafOnly
                                value={field.state.value}
                                invalid={field.state.meta.errors.length > 0}
                                ariaDescribedBy={`sales-inquiry-overview-edit-${seg}-region-error`}
                                onValueChange={(code) =>
                                    field.handleChange(code)
                                }
                            />
                            <FieldError
                                id={`sales-inquiry-overview-edit-${seg}-region-error`}
                                errors={toFieldErrors(field.state.meta.errors)}
                            />
                        </div>
                    )}
                </form.Field>
                <form.AppField name="address">
                    {(field) => (
                        <field.TextField
                            id={`sales-inquiry-overview-edit-${seg}-address`}
                            label="详细地址"
                            required
                            disabled={disabled}
                            className="gap-1.5 sm:col-span-2"
                        />
                    )}
                </form.AppField>
            </div>
            <div className="flex justify-end gap-2">
                <Button
                    id={`sales-inquiry-overview-edit-${seg}-cancel`}
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={onCancel}
                >
                    取消
                </Button>
                <Button
                    id={`sales-inquiry-overview-edit-${seg}-save`}
                    type="button"
                    size="xs"
                    disabled={disabled}
                    onClick={() => void form.handleSubmit()}
                >
                    保存并同步更新
                </Button>
            </div>
        </DetailFormGrid>
    )
}

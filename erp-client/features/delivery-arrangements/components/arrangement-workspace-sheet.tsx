"use client"

import * as React from "react"
import {
    CheckIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    ClipboardPasteIcon,
    CopyIcon,
    DownloadIcon,
    LockIcon,
    MapPinIcon,
    PencilIcon,
    PlusIcon,
    ScissorsIcon,
    SearchIcon,
    Trash2Icon,
    TriangleAlertIcon,
    XIcon,
} from "lucide-react"
import { z } from "zod"

import {
    DetailFormGrid,
    DetailInlineTable,
    DetailWorkspaceSubTabs,
    OptionCombobox,
    detailWorkspaceStyles,
} from "@/components/business"
import { TaskActionSheet } from "@/components/business/task-action-sheet"
import {
    FormValidationSummary,
    toFieldErrors,
    useAppForm,
} from "@/components/form"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
    Popover,
    PopoverContent,
    PopoverDescription,
    PopoverTitle,
    PopoverTrigger,
} from "@/components/ui/popover"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { Textarea } from "@/components/ui/textarea"
import { toast } from "@/components/ui/toast"
import {
    regionFullName,
    useRegionIndex,
    type RegionIndex,
} from "@/features/regions"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { downloadBlob } from "@/lib/download-blob"
import { compactFixed, compareDecimal, sumFixed } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type { ArrangementScope, ArrangementView } from "../api"
import { useArrangement, useSaveArrangement } from "../hooks/queries"
import {
    ARRANGEMENT_QTY_PRECISION,
    MAX_ARRANGEMENT_ALLOCATIONS,
    applyUnifiedAddressToArrangement,
    buildInitialEditLines,
    clearUnshippedOnArrangementLine,
    computeArrangementDiff,
    getLineAllocationStatus,
    getShippedFloor,
    isPositiveDecimal,
    lineAllocatedPercent,
    lineRemainingQuantity,
    mergeLineAllocations,
    resolveFullAddress,
    resolveRegionName,
    splitUnshippedOnAllocationRow,
    summarizeEditableArrangement,
    validateArrangementForSubmit,
    type ArrangementEditAddressGroup,
    type ArrangementEditLine,
    type EditableAllocation,
    type UnifiedAddressValue,
} from "../lib/arrangement-editor-model"
import {
    formatArrangementQuantity,
    stableAddressIdSegment,
    type ArrangementLineMeta,
} from "../lib/arrangement-model"
import { createArrangementWorkbook } from "../lib/arrangement-workbook"
import { allocationAddressKey } from "../lib/delivery-sheet-codec"
import { ArrangementWorkspaceAddressPane } from "./arrangement-workspace-address-pane"
import { ArrangementWorkspaceImportPane } from "./arrangement-workspace-import-pane"
import { DeliveryRegionField } from "./delivery-region-field"
import { DeliverySmartPaste } from "./delivery-smart-paste"

export type ArrangementWorkspaceView = "product" | "address" | "import"

const PRODUCT_ADDRESS_PAGE_SIZE = 50

const singleAddressSchema = z.object({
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
    quantity: z
        .string()
        .trim()
        .regex(/^\d+(?:\.\d{1,6})?$/, "分配数量最多保留 6 位小数")
        .refine((value) => /[1-9]/.test(value), "分配数量必须大于 0"),
})

const unifiedAddressSchema = singleAddressSchema.omit({ quantity: true })

export type ArrangementWorkspaceSheetProps = {
    scope: ArrangementScope
    objectId: string
    open: boolean
    onOpenChange: (open: boolean) => void
    hasUnsavedChanges?: boolean
    onSaved?: () => void | Promise<void>
    idPrefix?: string
    unitLabels?: Readonly<Record<string, string>>
    lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
    initialView?: ArrangementWorkspaceView
    initialLineId?: string | null
}

/**
 * 销售/履约通用的 768px 右侧收货安排编辑工作台抽屉：
 * - 按商品分配：支持百级/千级地址搜索、状态筛选、分页、行内数量调整、已发锁定与拆分未发
 * - 按地址汇总：跨商品自动去重、一处修改同步全部关联商品、一键补齐待补项
 * - 批量导入/导出：支持导出本单 Excel 修改回传、客户名单导入与多行粘贴
 */
export function ArrangementWorkspaceSheet({
    scope,
    objectId,
    open,
    onOpenChange,
    hasUnsavedChanges,
    onSaved,
    idPrefix,
    unitLabels,
    lineMeta,
    initialView = "product",
    initialLineId = null,
}: ArrangementWorkspaceSheetProps) {
    const [editingData, setEditingData] =
        React.useState<ArrangementView | null>(null)
    const query = useArrangement(scope, objectId, open)

    React.useEffect(() => {
        if (!open) {
            setEditingData(null)
            return
        }
        if (!editingData && !query.isFetching && query.isSuccess) {
            setEditingData(query.data)
        }
    }, [open, editingData, query.isFetching, query.isSuccess, query.data])

    const prefix =
        idPrefix ??
        `delivery-arrangement-${scope}-${toAutomationIdSegment(objectId)}`

    if (!editingData) {
        return (
            <TaskActionSheet
                open={open}
                onOpenChange={onOpenChange}
                idPrefix={prefix}
                title="补充或调整收货安排"
                subtitle="未分配的数量可暂留待补，已有地址的商品可以先发货。已发包裹保持原地址；价格、运费变化另行办理改单。"
                footerActions={
                    <Button
                        id={`${prefix}-cancel`}
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => onOpenChange(false)}
                    >
                        关闭
                    </Button>
                }
            >
                {query.isError ? (
                    <div role="alert" className="space-y-3">
                        <p className="text-body-compact text-destructive">
                            {getErrorMessage(
                                query.error,
                                "收货安排读取失败，请点击重新读取。",
                            )}
                        </p>
                        <Button
                            id={`${prefix}-retry`}
                            type="button"
                            size="sm"
                            onClick={() => void query.refetch()}
                        >
                            重新读取
                        </Button>
                    </div>
                ) : (
                    <p
                        role="status"
                        className="text-body-compact text-muted-foreground"
                    >
                        正在读取收货安排…
                    </p>
                )}
            </TaskActionSheet>
        )
    }

    return (
        <ArrangementWorkspaceEditor
            key={`${prefix}-${editingData.version}`}
            scope={scope}
            objectId={objectId}
            open={open}
            onOpenChange={onOpenChange}
            prefix={prefix}
            data={editingData}
            hasUnsavedChanges={hasUnsavedChanges}
            onSaved={onSaved}
            unitLabels={unitLabels}
            lineMeta={lineMeta}
            initialView={initialView}
            initialLineId={initialLineId}
        />
    )
}

function ArrangementWorkspaceEditor({
    scope,
    objectId,
    open,
    onOpenChange,
    prefix,
    data,
    hasUnsavedChanges,
    onSaved,
    unitLabels,
    lineMeta,
    initialView,
    initialLineId,
}: {
    scope: ArrangementScope
    objectId: string
    open: boolean
    onOpenChange: (open: boolean) => void
    prefix: string
    data: ArrangementView
    hasUnsavedChanges?: boolean
    onSaved?: () => void | Promise<void>
    unitLabels?: Readonly<Record<string, string>>
    lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
    initialView: ArrangementWorkspaceView
    initialLineId: string | null
}) {
    const regions = useRegionIndex()
    const { names } = useProductUnitNames([], Boolean(data.lines.length))
    const mutation = useSaveArrangement(scope, objectId)

    const initialLines = React.useMemo(
        () =>
            buildInitialEditLines(data, {
                unitLabels,
                unitNames: names,
                lineMeta,
                regions: regions.data,
            }),
        // 仅在打开快照初始化时生成基准，避免 unitNames/regions 后到导致基准重置
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [data],
    )

    const [activeView, setActiveView] =
        React.useState<ArrangementWorkspaceView>(initialView)
    const [activeLineId, setActiveLineId] = React.useState<string>(
        () =>
            (initialLineId &&
            data.lines.some((line) => line.line_id === initialLineId)
                ? initialLineId
                : data.lines[0]?.line_id) ?? "",
    )
    const [unifiedOpen, setUnifiedOpen] = React.useState(false)
    const [optionalReasonOpen, setOptionalReasonOpen] = React.useState(false)
    const [confirmDiscard, setConfirmDiscard] = React.useState(false)
    const [exporting, setExporting] = React.useState(false)
    const [saved, setSaved] = React.useState(false)
    const [refreshError, setRefreshError] = React.useState<string | null>(null)

    const requiresReset =
        data.registered_packages > 0 || Boolean(hasUnsavedChanges)

    const form = useAppForm({
        defaultValues: {
            lines: initialLines,
            reason: "",
            reset_packages: false,
        },
        validators: {
            onSubmit: ({ value }) => {
                if (data.blocked_reason) return data.blocked_reason
                const diff = computeArrangementDiff(
                    initialLines,
                    value.lines,
                    regions.data,
                )
                if (diff.requiresReason && !value.reason.trim()) {
                    return "修改或删减已有地址时，请填写调整原因"
                }
                if (value.reason.trim().length > 500) {
                    return "调整原因最多 500 个字"
                }
                if (
                    requiresReset &&
                    (diff.hasChanges || data.source_changed) &&
                    !value.reset_packages
                ) {
                    return "请确认重新核对受影响包裹后再保存"
                }
                return validateArrangementForSubmit(value.lines, regions.data)
            },
        },
        onSubmit: async ({ value }) => {
            let committed = false
            try {
                await mutation.mutateAsync({
                    expected_version: data.version,
                    reason: value.reason.trim(),
                    reset_packages: value.reset_packages,
                    lines: value.lines.map((line) => ({
                        line_id: line.lineId,
                        allocations: line.allocations.map((row) => ({
                            recipient: row.recipient.trim(),
                            phone: row.phone.trim(),
                            region_code: row.region_code.trim(),
                            region_name: resolveRegionName(row, regions.data),
                            address: row.address.trim(),
                            quantity: row.quantity.trim(),
                        })),
                    })),
                })
                committed = true
                setSaved(true)
                setConfirmDiscard(false)
                await onSaved?.()
                onOpenChange(false)
            } catch (error) {
                if (committed) {
                    setRefreshError(
                        getErrorMessage(
                            error,
                            "任务刷新失败，请重新载入任务。",
                        ),
                    )
                }
            }
        },
    })

    // 单位名称后到时补全展示单位（不改变已编辑的地址分配）。
    React.useEffect(() => {
        if (names.size === 0) return
        const current = form.getFieldValue("lines")
        let changed = false
        const updated = current.map((line) => {
            if (line.unit) return line
            const resolved = names.get(line.unitCode.trim()) ?? ""
            if (!resolved) return line
            changed = true
            return { ...line, unit: resolved }
        })
        if (changed) {
            form.setFieldValue("lines", updated)
        }
    }, [form, names])

    const handleExportDraft = async (lines: readonly ArrangementEditLine[]) => {
        if (!regions.data) {
            void regions.refetch()
            toast.add({
                title: "正在重试加载地区资料，请稍后再试",
                type: "warning",
            })
            return
        }
        setExporting(true)
        try {
            const blob = await createArrangementWorkbook(
                { scope, objectId, lines },
                regions.data,
            )
            downloadBlob(blob, "收货安排.xlsx", {
                linkId: `${prefix}-header-export-file`,
            })
        } catch (reason) {
            toast.add({
                title: "导出失败",
                description: getErrorMessage(reason),
                type: "error",
            })
        } finally {
            setExporting(false)
        }
    }

    return (
        <form.Subscribe selector={(state) => state.values.lines}>
            {(lines) => {
                const summary = summarizeEditableArrangement(
                    lines,
                    regions.data,
                )
                const diff = computeArrangementDiff(
                    initialLines,
                    lines,
                    regions.data,
                )
                const locked =
                    mutation.isPending || saved || Boolean(data.blocked_reason)
                const showReasonInput =
                    diff.requiresReason || optionalReasonOpen
                const showResetConfirm =
                    requiresReset && (diff.hasChanges || data.source_changed)
                const showNoticePanel = Boolean(
                    confirmDiscard ||
                    data.blocked_reason ||
                    data.source_changed ||
                    diff.hasChanges ||
                    showReasonInput ||
                    showResetConfirm ||
                    mutation.isError ||
                    refreshError ||
                    saved,
                )

                const handleRequestClose = () => {
                    if (mutation.isPending) return
                    if (diff.hasChanges && !saved && !confirmDiscard) {
                        setConfirmDiscard(true)
                        return
                    }
                    onOpenChange(false)
                }

                const statusBadge =
                    summary.totalLines ===
                    0 ? null : summary.pendingLineCount === 0 ? (
                        <StatusBadge
                            tone="success"
                            appearance="quiet"
                            label="已配齐"
                        />
                    ) : (
                        <StatusBadge
                            tone="warning"
                            label={`待补 ${summary.pendingLineCount} 项`}
                        />
                    )

                return (
                    <TaskActionSheet
                        open={open}
                        onOpenChange={(nextOpen) => {
                            if (!nextOpen) handleRequestClose()
                        }}
                        idPrefix={prefix}
                        title="补充或调整收货安排"
                        subtitle={
                            <span className="num">
                                共 {summary.totalLines} 项商品 ·{" "}
                                {summary.uniqueAddressCount} 个收货地址 · 已完整{" "}
                                {summary.completeLineCount}/{summary.totalLines}{" "}
                                项
                            </span>
                        }
                        badges={
                            <>
                                {statusBadge}
                                <span
                                    className={cn(
                                        "num rounded-sm px-1.5 py-0.5 text-tiny font-medium",
                                        diff.overAllocationLimit
                                            ? "bg-destructive-soft text-destructive"
                                            : "bg-muted text-muted-foreground",
                                    )}
                                >
                                    全单地址 {diff.totalAllocationCount} /{" "}
                                    {MAX_ARRANGEMENT_ALLOCATIONS}
                                </span>
                            </>
                        }
                        headerActions={
                            lines.length > 0 && !data.blocked_reason ? (
                                <>
                                    <Button
                                        id={`${prefix}-unified-toggle`}
                                        type="button"
                                        variant="outline"
                                        size="xs"
                                        disabled={locked}
                                        onClick={() => {
                                            setActiveView("product")
                                            setUnifiedOpen((v) => !v)
                                        }}
                                    >
                                        <MapPinIcon
                                            data-icon="inline-start"
                                            className="size-3.5"
                                            aria-hidden="true"
                                        />
                                        设为统一地址
                                    </Button>
                                    <Button
                                        id={`${prefix}-header-export`}
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        disabled={
                                            exporting || regions.isPending
                                        }
                                        className={
                                            detailWorkspaceStyles.subtleButton
                                        }
                                        onClick={() =>
                                            void handleExportDraft(lines)
                                        }
                                    >
                                        <DownloadIcon
                                            data-icon="inline-start"
                                            className="size-3.5"
                                            aria-hidden="true"
                                        />
                                        {exporting ? "导出中…" : "导出 Excel"}
                                    </Button>
                                </>
                            ) : null
                        }
                        bodyClassName="flex flex-col overflow-hidden p-0"
                        footerLeading={
                            <span className="text-xs text-muted-foreground">
                                未分配可暂留待补；已发包裹保持原地址，价格/运费变化请改单。
                            </span>
                        }
                        footerActions={
                            <>
                                <Button
                                    id={`${prefix}-cancel`}
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={mutation.isPending}
                                    onClick={handleRequestClose}
                                >
                                    取消
                                </Button>
                                <Button
                                    id={`${prefix}-save`}
                                    type="button"
                                    size="sm"
                                    disabled={
                                        locked ||
                                        !lines.length ||
                                        diff.overAllocationLimit ||
                                        (!diff.hasChanges &&
                                            !data.source_changed)
                                    }
                                    onClick={() => void form.handleSubmit()}
                                >
                                    {mutation.isPending
                                        ? "正在保存…"
                                        : "保存收货安排"}
                                </Button>
                            </>
                        }
                    >
                        {/* 顶层工作台视图切换 */}
                        <div className="shrink-0 border-b border-border/60 bg-card px-sheet-inline py-2.5">
                            <DetailWorkspaceSubTabs
                                value={activeView}
                                onValueChange={(next) => {
                                    setActiveView(
                                        next as ArrangementWorkspaceView,
                                    )
                                    if (next !== "product") {
                                        setUnifiedOpen(false)
                                    }
                                }}
                                ariaLabel="收货安排编辑视图"
                                idPrefix={`${prefix}-tab`}
                                className="pt-0"
                                items={[
                                    {
                                        id: "product",
                                        label: "按商品分配",
                                        badge: (
                                            <span className="num rounded-sm bg-muted px-1.5 text-tiny text-muted-foreground">
                                                {lines.length}
                                            </span>
                                        ),
                                    },
                                    {
                                        id: "address",
                                        label: "按地址汇总",
                                        badge: (
                                            <span className="num rounded-sm bg-muted px-1.5 text-tiny text-muted-foreground">
                                                {summary.uniqueAddressCount}
                                            </span>
                                        ),
                                    },
                                    {
                                        id: "import",
                                        label: "批量导入 / 导出",
                                    },
                                ]}
                            />
                        </div>

                        {/* 独立滚动工作区 */}
                        <div className="min-h-0 flex-1 overflow-y-auto px-sheet-inline py-5">
                            {lines.length === 0 ? (
                                <p className="py-12 text-center text-body-compact text-muted-foreground">
                                    当前销售单没有可补充收货地址的商品。
                                </p>
                            ) : activeView === "product" ? (
                                <div className="space-y-4">
                                    {unifiedOpen ? (
                                        <UnifiedAddressInlinePanel
                                            prefix={`${prefix}-unified`}
                                            lines={lines}
                                            regions={regions.data}
                                            disabled={locked}
                                            onCancel={() =>
                                                setUnifiedOpen(false)
                                            }
                                            onApply={(address, mode) => {
                                                const result =
                                                    applyUnifiedAddressToArrangement(
                                                        lines,
                                                        address,
                                                        mode,
                                                        regions.data,
                                                    )
                                                form.setFieldValue(
                                                    "lines",
                                                    result.nextLines,
                                                )
                                                setUnifiedOpen(false)
                                                setConfirmDiscard(false)
                                                toast.add({
                                                    title:
                                                        mode === "pending_only"
                                                            ? "已补齐待补商品"
                                                            : "已设为统一地址",
                                                    description:
                                                        result.preservedShippedLineCount >
                                                        0
                                                            ? `已更新 ${result.updatedLineCount} 项商品，${result.preservedShippedLineCount} 项已发部分保持原地址锁定。`
                                                            : `已为 ${result.updatedLineCount} 项商品设置收货地址。`,
                                                    type: "success",
                                                    timeout: 3500,
                                                })
                                            }}
                                        />
                                    ) : null}

                                    <ProductAllocationPane
                                        prefix={prefix}
                                        lines={lines}
                                        activeLineId={activeLineId}
                                        onSelectLineId={setActiveLineId}
                                        addressPool={summary.addressGroups}
                                        regions={regions.data}
                                        disabled={locked}
                                        onUpdateLines={(nextLines) => {
                                            form.setFieldValue(
                                                "lines",
                                                nextLines,
                                            )
                                            setConfirmDiscard(false)
                                        }}
                                        onOpenUnified={() =>
                                            setUnifiedOpen(true)
                                        }
                                        onJumpToImport={() =>
                                            setActiveView("import")
                                        }
                                    />
                                </div>
                            ) : activeView === "address" ? (
                                <ArrangementWorkspaceAddressPane
                                    prefix={prefix}
                                    lines={lines}
                                    summary={summary}
                                    regions={regions.data}
                                    disabled={locked}
                                    onUpdateLines={(nextLines) => {
                                        form.setFieldValue("lines", nextLines)
                                        setConfirmDiscard(false)
                                    }}
                                    onInspectLine={(lineId) => {
                                        setActiveLineId(lineId)
                                        setActiveView("product")
                                    }}
                                />
                            ) : (
                                <ArrangementWorkspaceImportPane
                                    prefix={prefix}
                                    scope={scope}
                                    objectId={objectId}
                                    lines={lines}
                                    regions={regions.data}
                                    regionsPending={regions.isPending}
                                    regionsError={regions.isError}
                                    onRetryRegions={() =>
                                        void regions.refetch()
                                    }
                                    disabled={locked}
                                    onApplyLines={(nextLines, changedCount) => {
                                        form.setFieldValue("lines", nextLines)
                                        setConfirmDiscard(false)
                                        setActiveView("product")
                                        toast.add({
                                            title: "已应用导入的收货安排",
                                            description: `已更新 ${changedCount} 项商品的草稿安排，请确认后点击「保存收货安排」提交。`,
                                            type: "success",
                                            timeout: 4000,
                                        })
                                    }}
                                />
                            )}
                        </div>

                        {/* 按需吸底确认区：平时隐藏，零占位 */}
                        {showNoticePanel ? (
                            <div className="shrink-0 space-y-2.5 border-t border-border/70 bg-surface-sunken/40 px-sheet-inline py-3">
                                {data.blocked_reason ? (
                                    <div
                                        role="alert"
                                        className="flex items-start gap-2 rounded-md border border-warning-border bg-warning-soft/70 px-3 py-2 text-body-compact text-warning-soft-foreground"
                                    >
                                        <TriangleAlertIcon
                                            aria-hidden="true"
                                            className="mt-0.5 size-4 shrink-0"
                                        />
                                        <span>{data.blocked_reason}</span>
                                    </div>
                                ) : null}

                                {data.source_changed ? (
                                    <div
                                        role="status"
                                        className="flex items-start gap-2 rounded-md border border-warning-border bg-warning-soft/70 px-3 py-2 text-body-compact text-warning-soft-foreground"
                                    >
                                        <TriangleAlertIcon
                                            aria-hidden="true"
                                            className="mt-0.5 size-4 shrink-0"
                                        />
                                        <span>
                                            销售内容已有更新，请重新核对本次收货安排。
                                        </span>
                                    </div>
                                ) : null}

                                {confirmDiscard ? (
                                    <div
                                        role="alert"
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-warning-border bg-warning-soft/75 px-3 py-2 text-body-compact"
                                    >
                                        <span className="font-medium text-warning-soft-foreground">
                                            当前有未保存的收货安排修改，确定放弃并关闭吗？
                                        </span>
                                        <div className="flex items-center gap-1.5">
                                            <Button
                                                id={`${prefix}-discard-cancel`}
                                                type="button"
                                                variant="outline"
                                                size="xs"
                                                onClick={() =>
                                                    setConfirmDiscard(false)
                                                }
                                            >
                                                继续编辑
                                            </Button>
                                            <Button
                                                id={`${prefix}-discard-confirm`}
                                                type="button"
                                                variant="destructive"
                                                size="xs"
                                                onClick={() => {
                                                    setConfirmDiscard(false)
                                                    onOpenChange(false)
                                                }}
                                            >
                                                放弃修改
                                            </Button>
                                        </div>
                                    </div>
                                ) : null}

                                {diff.hasChanges ? (
                                    <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
                                        <span className="num">
                                            本次待保存变更：
                                            {[
                                                diff.addedCount > 0
                                                    ? `新增 ${diff.addedCount} 条`
                                                    : null,
                                                diff.modifiedCount > 0
                                                    ? `调整 ${diff.modifiedCount} 条`
                                                    : null,
                                                diff.removedCount > 0
                                                    ? `移除 ${diff.removedCount} 条`
                                                    : null,
                                            ]
                                                .filter(Boolean)
                                                .join(" · ")}
                                        </span>
                                        {!diff.requiresReason &&
                                        !optionalReasonOpen ? (
                                            <Button
                                                id={`${prefix}-add-reason-toggle`}
                                                type="button"
                                                variant="link"
                                                size="xs"
                                                className="h-auto px-0 py-0 text-xs font-normal text-primary"
                                                onClick={() =>
                                                    setOptionalReasonOpen(true)
                                                }
                                            >
                                                + 填写调整备注（选填）
                                            </Button>
                                        ) : null}
                                    </div>
                                ) : null}

                                {showReasonInput ? (
                                    <form.Field name="reason">
                                        {(field) => (
                                            <div className="space-y-1.5">
                                                <div className="flex items-center justify-between gap-2">
                                                    <Label
                                                        htmlFor={`${prefix}-reason`}
                                                        className="text-xs font-medium"
                                                    >
                                                        调整原因
                                                        {diff.requiresReason
                                                            ? "（修改或删减已有地址时必填）"
                                                            : "（选填）"}
                                                    </Label>
                                                    {!diff.requiresReason ? (
                                                        <Button
                                                            id={`${prefix}-hide-reason`}
                                                            type="button"
                                                            variant="ghost"
                                                            size="xs"
                                                            className={
                                                                detailWorkspaceStyles.quietButton
                                                            }
                                                            onClick={() => {
                                                                field.handleChange(
                                                                    "",
                                                                )
                                                                setOptionalReasonOpen(
                                                                    false,
                                                                )
                                                            }}
                                                        >
                                                            收起
                                                        </Button>
                                                    ) : null}
                                                </div>
                                                <Textarea
                                                    id={`${prefix}-reason`}
                                                    rows={2}
                                                    value={field.state.value}
                                                    maxLength={500}
                                                    disabled={locked}
                                                    placeholder="简述本次调整或改址原因…"
                                                    className="min-h-12 bg-card text-body-compact"
                                                    onChange={(event) =>
                                                        field.handleChange(
                                                            event.target.value,
                                                        )
                                                    }
                                                    onBlur={field.handleBlur}
                                                />
                                            </div>
                                        )}
                                    </form.Field>
                                ) : null}

                                {showResetConfirm ? (
                                    <form.Field name="reset_packages">
                                        {(field) => (
                                            <div className="flex items-start gap-2 rounded-md border border-warning-border/70 bg-warning-soft/60 px-3 py-2">
                                                <Checkbox
                                                    id={`${prefix}-reset-packages`}
                                                    checked={field.state.value}
                                                    onCheckedChange={(
                                                        checked,
                                                    ) =>
                                                        field.handleChange(
                                                            Boolean(checked),
                                                        )
                                                    }
                                                    disabled={
                                                        mutation.isPending
                                                    }
                                                />
                                                <Label
                                                    htmlFor={`${prefix}-reset-packages`}
                                                    className="block text-xs font-normal text-warning-soft-foreground"
                                                >
                                                    我已确认：地址发生变化的包裹需要重新登记，原物流号保留供核对。
                                                    {hasUnsavedChanges
                                                        ? "保存后会重新载入任务，本页尚未保存的录入需要重新填写。"
                                                        : ""}
                                                </Label>
                                            </div>
                                        )}
                                    </form.Field>
                                ) : null}

                                <FormValidationSummary form={form} />

                                {mutation.isError ? (
                                    <div
                                        role="alert"
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-destructive/30 bg-destructive-soft/40 px-3 py-2 text-body-compact text-destructive"
                                    >
                                        <span className="min-w-0 flex-1">
                                            {getErrorMessage(
                                                mutation.error,
                                                "保存失败，请重试。",
                                            )}
                                            。已保留您刚才编辑的内容；若单据已被他人更新，可先导出草稿备份后关闭重开核对。
                                        </span>
                                        <Button
                                            id={`${prefix}-error-export-backup`}
                                            type="button"
                                            variant="outline"
                                            size="xs"
                                            onClick={() =>
                                                void handleExportDraft(lines)
                                            }
                                        >
                                            <DownloadIcon
                                                data-icon="inline-start"
                                                className="size-3"
                                                aria-hidden="true"
                                            />
                                            导出草稿备份
                                        </Button>
                                    </div>
                                ) : null}

                                {saved ? (
                                    <p
                                        role="status"
                                        className="text-body-compact text-success"
                                    >
                                        收货安排已保存。
                                    </p>
                                ) : null}

                                {refreshError ? (
                                    <div
                                        role="alert"
                                        className="flex flex-wrap items-center justify-between gap-2 text-body-compact text-destructive"
                                    >
                                        <span>
                                            收货安排已保存，任务刷新失败：
                                            {refreshError}
                                        </span>
                                        <Button
                                            id={`${prefix}-reload-task`}
                                            type="button"
                                            size="xs"
                                            onClick={() => {
                                                void Promise.resolve(
                                                    onSaved?.(),
                                                )
                                                    .then(() =>
                                                        onOpenChange(false),
                                                    )
                                                    .catch((error: unknown) =>
                                                        setRefreshError(
                                                            getErrorMessage(
                                                                error,
                                                                "任务刷新失败，请重新载入任务。",
                                                            ),
                                                        ),
                                                    )
                                            }}
                                        >
                                            重新载入任务
                                        </Button>
                                    </div>
                                ) : null}
                            </div>
                        ) : null}
                    </TaskActionSheet>
                )
            }}
        </form.Subscribe>
    )
}

function ProductAllocationPane({
    prefix,
    lines,
    activeLineId,
    onSelectLineId,
    addressPool,
    regions,
    disabled,
    onUpdateLines,
    onOpenUnified,
    onJumpToImport,
}: {
    prefix: string
    lines: ArrangementEditLine[]
    activeLineId: string
    onSelectLineId: (lineId: string) => void
    addressPool: readonly ArrangementEditAddressGroup[]
    regions?: RegionIndex
    disabled?: boolean
    onUpdateLines: (nextLines: ArrangementEditLine[]) => void
    onOpenUnified: () => void
    onJumpToImport: () => void
}) {
    const [onlyPendingNav, setOnlyPendingNav] = React.useState(false)
    const [addressSearch, setAddressSearch] = React.useState("")
    const [rowFilter, setRowFilter] = React.useState<
        "all" | "shipped" | "editable"
    >("all")
    const [page, setPage] = React.useState(0)
    const [reusePopoverOpen, setReusePopoverOpen] = React.useState(false)
    const [editingState, setEditingState] = React.useState<
        | { mode: "add"; initial?: EditableAllocation }
        | {
              mode: "edit"
              index: number
              initial: EditableAllocation
              shippedFloor: string
          }
        | null
    >(null)

    React.useEffect(() => {
        setEditingState(null)
        setAddressSearch("")
        setRowFilter("all")
        setPage(0)
    }, [activeLineId])

    React.useEffect(() => {
        setPage(0)
    }, [addressSearch, rowFilter])

    const lineIndex = lines.findIndex((item) => item.lineId === activeLineId)
    const effectiveIndex = lineIndex >= 0 ? lineIndex : 0
    const line = lines[effectiveIndex]

    const navLines = React.useMemo(() => {
        if (!onlyPendingNav) return lines
        const filtered = lines.filter(
            (item) =>
                item.lineId === line?.lineId ||
                !getLineAllocationStatus(item).complete,
        )
        return filtered.length > 0 ? filtered : lines
    }, [line?.lineId, lines, onlyPendingNav])

    const navPos = navLines.findIndex((item) => item.lineId === line?.lineId)
    const prevLine = navPos > 0 ? navLines[navPos - 1] : undefined
    const nextLine =
        navPos >= 0 && navPos < navLines.length - 1
            ? navLines[navPos + 1]
            : undefined

    const productOptions = React.useMemo(
        () =>
            lines.map((item, idx) => {
                const status = getLineAllocationStatus(item)
                const tag =
                    item.allocations.length === 0
                        ? "待补地址"
                        : status.complete
                          ? `${item.allocations.length} 地址 · 已配齐`
                          : `${item.allocations.length} 地址 · ${status.status}`
                return {
                    value: item.lineId,
                    label: `#${idx + 1} ${item.itemName}`,
                    description: `${formatArrangementQuantity(item.quantity, item.unit)} · ${tag}`,
                }
            }),
        [lines],
    )

    if (!line) return null

    const linePrefix = `${prefix}-${toAutomationIdSegment(line.lineId)}`
    const rows = line.allocations
    const status = getLineAllocationStatus(line)
    const remaining = lineRemainingQuantity(line.quantity, rows)
    const pct = lineAllocatedPercent(line.quantity, rows)
    const pendingCount = lines.filter(
        (item) => !getLineAllocationStatus(item).complete,
    ).length

    const existingKeys = new Set(rows.map((row) => allocationAddressKey(row)))
    const reusablePool = addressPool.filter(
        (group) => !existingKeys.has(group.key),
    )

    const updateCurrentLineRows = (nextRows: EditableAllocation[]) => {
        onUpdateLines(
            lines.map((item) =>
                item.lineId === line.lineId
                    ? { ...item, allocations: nextRows }
                    : item,
            ),
        )
    }

    const enrichedRows = rows.map((row, index) => {
        const floor = getShippedFloor(row, line.shippedFloors, regions)
        const hasShipped = isPositiveDecimal(floor)
        let canSplit = false
        let allLocked = false
        if (hasShipped) {
            try {
                const cmp = compareDecimal(row.quantity.trim() || "0", floor, 6)
                canSplit = cmp > 0
                allLocked = cmp <= 0
            } catch {
                allLocked = true
            }
        }
        return {
            row,
            index,
            floor,
            hasShipped,
            canSplit,
            allLocked,
            fullAddress: resolveFullAddress(row, regions),
        }
    })

    const needle = addressSearch.trim().toLowerCase()
    const visibleRows = enrichedRows.filter((entry) => {
        if (rowFilter === "shipped" && !entry.hasShipped) return false
        if (rowFilter === "editable" && entry.allLocked) return false
        if (!needle) return true
        return [
            entry.row.recipient,
            entry.row.phone,
            entry.fullAddress,
            entry.row.address,
        ].some((field) => field.toLowerCase().includes(needle))
    })

    const totalPages = Math.max(
        1,
        Math.ceil(visibleRows.length / PRODUCT_ADDRESS_PAGE_SIZE),
    )
    const safePage = Math.min(page, totalPages - 1)
    const pagedRows = visibleRows.slice(
        safePage * PRODUCT_ADDRESS_PAGE_SIZE,
        (safePage + 1) * PRODUCT_ADDRESS_PAGE_SIZE,
    )

    const hasUnshippedRows = enrichedRows.some((entry) => !entry.hasShipped)

    const handleReuseFromPool = (group: ArrangementEditAddressGroup) => {
        const qty =
            rows.length === 0 ? compactFixed(line.quantity) : remaining || "1"
        const added: EditableAllocation = {
            recipient: group.recipient,
            phone: group.phone,
            region_code: group.region_code,
            region_name: group.region_name,
            address: group.address,
            quantity: qty,
        }
        updateCurrentLineRows(mergeLineAllocations([...rows, added], regions))
        setReusePopoverOpen(false)
        toast.add({
            title: "已复用收货地址",
            description: `已为「${line.itemName}」添加 ${group.recipient} 的收货地址。`,
            type: "success",
            timeout: 2500,
        })
    }

    const handleFillRemainingOnRow = (targetIndex: number) => {
        if (!remaining) return
        const row = rows[targetIndex]
        if (!row) return
        try {
            const nextQty = compactFixed(
                sumFixed(
                    [row.quantity.trim() || "0", remaining],
                    ARRANGEMENT_QTY_PRECISION,
                ),
            )
            updateCurrentLineRows(
                rows.map((item, idx) =>
                    idx === targetIndex ? { ...item, quantity: nextQty } : item,
                ),
            )
        } catch {
            updateCurrentLineRows(
                rows.map((item, idx) =>
                    idx === targetIndex
                        ? { ...item, quantity: remaining }
                        : item,
                ),
            )
        }
    }

    const handleSplitUnshipped = (targetIndex: number) => {
        const result = splitUnshippedOnAllocationRow(line, targetIndex, regions)
        if (!result) return
        updateCurrentLineRows(result.nextAllocations)
        setEditingState({
            mode: "add",
            initial: {
                recipient: "",
                phone: "",
                region_code: "",
                region_name: "",
                address: "",
                quantity: result.unshippedQuantity,
            },
        })
        toast.add({
            title: "已保留已发数量并拆出未发余量",
            description: `请在下方填写新地址接收剩余 ${formatArrangementQuantity(result.unshippedQuantity, line.unit)}。`,
            type: "success",
            timeout: 3500,
        })
    }

    return (
        <div className="space-y-4">
            {/* 商品快速切换条 */}
            <div className="space-y-2.5 rounded-lg border border-border/75 bg-surface-sunken/70 p-3">
                <div className="flex flex-wrap items-center gap-2">
                    <div className="min-w-0 flex-1">
                        <OptionCombobox
                            id={`${prefix}-product-jump`}
                            aria-label="切换商品"
                            allowClear={false}
                            options={productOptions}
                            value={line.lineId}
                            onValueChange={(next) => {
                                if (next) onSelectLineId(next)
                            }}
                            placeholder="搜索并切换商品…"
                        />
                    </div>
                    {lines.length > 1 ? (
                        <div className="flex shrink-0 items-center gap-1">
                            <Button
                                id={`${prefix}-prev-product`}
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label="上一项商品"
                                disabled={!prevLine}
                                onClick={() => {
                                    if (prevLine) {
                                        onSelectLineId(prevLine.lineId)
                                    }
                                }}
                            >
                                <ChevronLeftIcon aria-hidden="true" />
                            </Button>
                            <span className="num px-1.5 text-xs text-muted-foreground">
                                {effectiveIndex + 1} / {lines.length}
                            </span>
                            <Button
                                id={`${prefix}-next-product`}
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label="下一项商品"
                                disabled={!nextLine}
                                onClick={() => {
                                    if (nextLine) {
                                        onSelectLineId(nextLine.lineId)
                                    }
                                }}
                            >
                                <ChevronRightIcon aria-hidden="true" />
                            </Button>
                        </div>
                    ) : null}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                    <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-0.5 text-muted-foreground">
                        {line.sku ? (
                            <span className="num">{line.sku}</span>
                        ) : null}
                        <span className="num">
                            商品数量{" "}
                            <span className="font-medium text-foreground">
                                {formatArrangementQuantity(
                                    line.quantity,
                                    line.unit,
                                )}
                            </span>
                        </span>
                    </div>
                    {pendingCount > 0 && lines.length > 1 ? (
                        <Button
                            id={`${prefix}-only-pending`}
                            type="button"
                            variant="ghost"
                            size="xs"
                            aria-pressed={onlyPendingNav}
                            className={
                                onlyPendingNav
                                    ? "bg-sidebar-accent text-sidebar-accent-foreground hover:bg-sidebar-accent"
                                    : "text-muted-foreground hover:text-foreground"
                            }
                            onClick={() => setOnlyPendingNav((v) => !v)}
                        >
                            {onlyPendingNav ? (
                                <CheckIcon
                                    aria-hidden="true"
                                    className="size-3"
                                />
                            ) : null}
                            仅看待补/未配齐（{pendingCount}）
                        </Button>
                    ) : null}
                </div>
            </div>

            {/* 分配进度条 */}
            <div className="space-y-2 border-b border-border/60 pb-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <span className="num text-body-compact font-medium text-foreground">
                            {status.summary}
                        </span>
                        <StatusBadge
                            tone={
                                status.complete
                                    ? "success"
                                    : status.overAllocated ||
                                        status.hasInvalidRow
                                      ? "destructive"
                                      : "warning"
                            }
                            appearance="quiet"
                            label={status.status}
                        />
                    </div>
                    <span className="num text-xs text-muted-foreground">
                        本品 {rows.length} 个地址
                    </span>
                </div>
                <div
                    aria-hidden="true"
                    className="h-1.5 w-full overflow-hidden rounded-full bg-muted"
                >
                    <div
                        className={cn(
                            "h-full rounded-full transition-all",
                            status.overAllocated
                                ? "bg-destructive"
                                : status.complete
                                  ? "bg-success"
                                  : "bg-warning",
                        )}
                        style={{ width: `${pct}%` }}
                    />
                </div>
            </div>

            {/* 动作工具条 */}
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5">
                    <Button
                        id={`${linePrefix}-add`}
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={disabled}
                        onClick={() => setEditingState({ mode: "add" })}
                    >
                        <PlusIcon
                            data-icon="inline-start"
                            className="size-3.5"
                            aria-hidden="true"
                        />
                        添加收货地址
                    </Button>

                    {reusablePool.length > 0 ? (
                        <Popover
                            open={reusePopoverOpen}
                            onOpenChange={setReusePopoverOpen}
                        >
                            <PopoverTrigger
                                id={`${linePrefix}-reuse-pool`}
                                render={
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        disabled={disabled}
                                        className={
                                            detailWorkspaceStyles.subtleButton
                                        }
                                    />
                                }
                            >
                                <CopyIcon
                                    data-icon="inline-start"
                                    className="size-3.5"
                                    aria-hidden="true"
                                />
                                从本单已有地址选用（{reusablePool.length}）
                            </PopoverTrigger>
                            <PopoverContent
                                align="start"
                                className="w-96 max-w-[calc(100vw-2rem)]"
                            >
                                <PopoverTitle>本单已有收货地址</PopoverTitle>
                                <PopoverDescription>
                                    点击直接添加到当前商品，默认填入剩余待分配数量。
                                </PopoverDescription>
                                <div className="max-h-64 space-y-1 overflow-y-auto pt-1">
                                    {reusablePool.slice(0, 60).map((group) => (
                                        <button
                                            key={group.key}
                                            id={`${linePrefix}-reuse-${group.idSegment}`}
                                            type="button"
                                            onClick={() =>
                                                handleReuseFromPool(group)
                                            }
                                            className="flex w-full cursor-pointer items-start justify-between gap-2 rounded-md px-2.5 py-2 text-left transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring"
                                        >
                                            <div className="min-w-0 space-y-0.5">
                                                <p className="truncate text-body-compact font-medium text-foreground">
                                                    {group.recipient}
                                                    <span className="num ml-2 font-normal text-muted-foreground">
                                                        {group.phone}
                                                    </span>
                                                </p>
                                                <p className="truncate text-xs text-muted-foreground">
                                                    {group.fullAddress}
                                                </p>
                                            </div>
                                            <span className="num shrink-0 rounded-sm bg-muted/80 px-1.5 py-0.5 text-tiny text-muted-foreground">
                                                {group.lineCount} 项
                                            </span>
                                        </button>
                                    ))}
                                </div>
                            </PopoverContent>
                        </Popover>
                    ) : null}

                    <Button
                        id={`${linePrefix}-paste-import`}
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={disabled}
                        className={detailWorkspaceStyles.subtleButton}
                        onClick={onJumpToImport}
                    >
                        <ClipboardPasteIcon
                            data-icon="inline-start"
                            className="size-3.5"
                            aria-hidden="true"
                        />
                        批量导入 / 粘贴
                    </Button>
                </div>

                {hasUnshippedRows ? (
                    <Button
                        id={`${linePrefix}-clear-unshipped`}
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={disabled}
                        className={detailWorkspaceStyles.quietDangerButton}
                        onClick={() => {
                            const cleared = clearUnshippedOnArrangementLine(
                                line,
                                regions,
                            )
                            updateCurrentLineRows(cleared.nextAllocations)
                            setEditingState(null)
                            toast.add({
                                title: "已清空本商品未发地址",
                                description:
                                    cleared.preservedCount > 0
                                        ? `已移除 ${cleared.removedCount} 条未发地址，保留 ${cleared.preservedCount} 条已发锁定地址。`
                                        : `已移除本商品 ${cleared.removedCount} 条未发地址。`,
                                type: "success",
                                timeout: 3000,
                            })
                        }}
                    >
                        {line.shippedAddresses.length > 0
                            ? "清空未发地址"
                            : "清空本品地址"}
                    </Button>
                ) : null}
            </div>

            {/* 内联新增/编辑单个地址面板 */}
            {editingState ? (
                <SingleAddressInlineForm
                    key={
                        editingState.mode === "edit"
                            ? `edit-${editingState.index}-${editingState.initial.recipient}`
                            : `add-${editingState.initial?.quantity ?? "empty"}`
                    }
                    prefix={linePrefix}
                    unitName={line.unit}
                    mode={editingState.mode}
                    shippedFloor={
                        editingState.mode === "edit"
                            ? editingState.shippedFloor
                            : "0.000000"
                    }
                    initial={
                        editingState.mode === "edit"
                            ? editingState.initial
                            : (editingState.initial ?? {
                                  recipient: "",
                                  phone: "",
                                  region_code: "",
                                  region_name: "",
                                  address: "",
                                  quantity:
                                      remaining || compactFixed(line.quantity),
                              })
                    }
                    remaining={remaining}
                    disabled={disabled}
                    onCancel={() => setEditingState(null)}
                    onSave={(savedRow) => {
                        if (editingState.mode === "edit") {
                            const next = rows.map((row, idx) =>
                                idx === editingState.index ? savedRow : row,
                            )
                            updateCurrentLineRows(
                                mergeLineAllocations(next, regions),
                            )
                        } else {
                            updateCurrentLineRows(
                                mergeLineAllocations(
                                    [...rows, savedRow],
                                    regions,
                                ),
                            )
                        }
                        setEditingState(null)
                    }}
                />
            ) : null}

            {/* 搜索与筛选（多地址场景） */}
            {rows.length > 6 || line.shippedAddresses.length > 0 ? (
                <div className="flex flex-wrap items-center gap-2">
                    <div className="relative min-w-48 flex-1">
                        <SearchIcon
                            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                            aria-hidden="true"
                        />
                        <Input
                            id={`${linePrefix}-address-search`}
                            size="sm"
                            value={addressSearch}
                            onChange={(event) =>
                                setAddressSearch(event.target.value)
                            }
                            placeholder="按收货人、电话或地址筛选…"
                            className="pr-7 pl-8"
                        />
                        {addressSearch ? (
                            <Button
                                id={`${linePrefix}-address-search-clear`}
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="清空搜索"
                                className="absolute top-1/2 right-1 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                                onClick={() => setAddressSearch("")}
                            >
                                <XIcon className="size-3" aria-hidden="true" />
                            </Button>
                        ) : null}
                    </div>
                    {line.shippedAddresses.length > 0 ? (
                        <div className="flex items-center gap-1">
                            {(
                                [
                                    ["all", "全部"],
                                    ["shipped", "含已发"],
                                    ["editable", "可调整"],
                                ] as const
                            ).map(([key, label]) => (
                                <Button
                                    key={key}
                                    id={`${linePrefix}-filter-${key}`}
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    aria-pressed={rowFilter === key}
                                    className={cn(
                                        detailWorkspaceStyles.subtleButton,
                                        rowFilter === key &&
                                            "border-primary/25 bg-sidebar-accent text-sidebar-accent-foreground hover:bg-sidebar-accent",
                                    )}
                                    onClick={() => setRowFilter(key)}
                                >
                                    {label}
                                </Button>
                            ))}
                        </div>
                    ) : null}
                </div>
            ) : null}

            {/* 地址列表或空态 */}
            {rows.length === 0 ? (
                <div className="flex flex-col items-center justify-center gap-2.5 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-10 text-center">
                    <MapPinIcon
                        className="size-5 text-muted-foreground"
                        aria-hidden="true"
                    />
                    <p className="font-medium text-foreground">
                        该商品暂未设置收货地址，当前暂不发货
                    </p>
                    <p className="max-w-md text-xs text-muted-foreground">
                        可点击下方按钮快速填入全单统一地址、批量导入 Excel
                        地址名单，或添加单条收货地址。
                    </p>
                    <div className="flex flex-wrap items-center justify-center gap-2 pt-1">
                        <Button
                            id={`${linePrefix}-empty-unified`}
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={disabled}
                            onClick={onOpenUnified}
                        >
                            全单统一收货地址
                        </Button>
                        <Button
                            id={`${linePrefix}-empty-import`}
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={disabled}
                            onClick={onJumpToImport}
                        >
                            导入 Excel / 粘贴多行
                        </Button>
                        <Button
                            id={`${linePrefix}-empty-add`}
                            type="button"
                            size="sm"
                            disabled={disabled}
                            onClick={() => setEditingState({ mode: "add" })}
                        >
                            <PlusIcon
                                data-icon="inline-start"
                                className="size-3.5"
                                aria-hidden="true"
                            />
                            添加单条地址
                        </Button>
                    </div>
                </div>
            ) : (
                <>
                    <DetailInlineTable
                        frame="none"
                        className="overflow-hidden rounded-lg border border-border/75"
                    >
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>收货信息</TableHead>
                                    <TableHead
                                        data-align="end"
                                        className="w-40"
                                    >
                                        分配数量
                                    </TableHead>
                                    <TableHead className="w-28 text-right">
                                        操作
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {pagedRows.length === 0 ? (
                                    <TableRow>
                                        <TableCell
                                            colSpan={3}
                                            className="py-8 text-center text-muted-foreground"
                                        >
                                            未找到匹配的收货地址。
                                        </TableCell>
                                    </TableRow>
                                ) : (
                                    pagedRows.map(
                                        ({
                                            row,
                                            index,
                                            floor,
                                            hasShipped,
                                            canSplit,
                                            allLocked,
                                            fullAddress,
                                        }) => {
                                            const addrSeg =
                                                stableAddressIdSegment(
                                                    allocationAddressKey(row),
                                                    row.phone || "row",
                                                )
                                            const rowPrefix = `${linePrefix}-${addrSeg}`
                                            const qtyInvalid = (() => {
                                                try {
                                                    const val =
                                                        row.quantity.trim() ||
                                                        "0"
                                                    if (
                                                        compareDecimal(
                                                            val,
                                                            "0",
                                                            6,
                                                        ) <= 0
                                                    ) {
                                                        return true
                                                    }
                                                    if (
                                                        hasShipped &&
                                                        compareDecimal(
                                                            val,
                                                            floor,
                                                            6,
                                                        ) < 0
                                                    ) {
                                                        return true
                                                    }
                                                    return false
                                                } catch {
                                                    return true
                                                }
                                            })()

                                            return (
                                                <TableRow key={addrSeg}>
                                                    <TableCell className="whitespace-normal py-2.5 align-top">
                                                        <div className="space-y-1">
                                                            <div className="flex flex-wrap items-center gap-1.5">
                                                                <span className="font-medium text-foreground">
                                                                    {row.recipient ||
                                                                        "待填收货人"}
                                                                </span>
                                                                <span className="num text-xs text-muted-foreground">
                                                                    {row.phone ||
                                                                        "待填电话"}
                                                                </span>
                                                                {hasShipped ? (
                                                                    <StatusBadge
                                                                        tone="info"
                                                                        appearance="quiet"
                                                                        icon={
                                                                            LockIcon
                                                                        }
                                                                        label={`已发 ${formatArrangementQuantity(floor, line.unit)}`}
                                                                    />
                                                                ) : null}
                                                            </div>
                                                            <p className="break-words text-xs text-muted-foreground">
                                                                {fullAddress ||
                                                                    "未选地区"}
                                                            </p>
                                                        </div>
                                                    </TableCell>
                                                    <TableCell
                                                        data-align="end"
                                                        className="py-2.5 align-top"
                                                    >
                                                        <div className="flex flex-col items-end gap-1">
                                                            <div className="flex items-center justify-end gap-1">
                                                                <Input
                                                                    id={`${rowPrefix}-quantity`}
                                                                    size="sm"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    aria-label={`${row.recipient || "收货人"}分配数量`}
                                                                    aria-invalid={
                                                                        qtyInvalid ||
                                                                        undefined
                                                                    }
                                                                    type="text"
                                                                    inputMode="decimal"
                                                                    value={
                                                                        row.quantity
                                                                    }
                                                                    className="num w-24 text-right"
                                                                    onChange={(
                                                                        event,
                                                                    ) => {
                                                                        const nextVal =
                                                                            event
                                                                                .target
                                                                                .value
                                                                        updateCurrentLineRows(
                                                                            rows.map(
                                                                                (
                                                                                    item,
                                                                                    idx,
                                                                                ) =>
                                                                                    idx ===
                                                                                    index
                                                                                        ? {
                                                                                              ...item,
                                                                                              quantity:
                                                                                                  nextVal,
                                                                                          }
                                                                                        : item,
                                                                            ),
                                                                        )
                                                                    }}
                                                                />
                                                                {line.unit ? (
                                                                    <span className="text-xs text-muted-foreground">
                                                                        {
                                                                            line.unit
                                                                        }
                                                                    </span>
                                                                ) : null}
                                                            </div>
                                                            {hasShipped ? (
                                                                <span className="num text-tiny text-muted-foreground">
                                                                    不可低于{" "}
                                                                    {compactFixed(
                                                                        floor,
                                                                    )}
                                                                </span>
                                                            ) : null}
                                                            {remaining ? (
                                                                <button
                                                                    id={`${rowPrefix}-fill-remaining`}
                                                                    type="button"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    className="num cursor-pointer text-xs text-primary hover:underline disabled:opacity-50"
                                                                    onClick={() =>
                                                                        handleFillRemainingOnRow(
                                                                            index,
                                                                        )
                                                                    }
                                                                >
                                                                    +{remaining}{" "}
                                                                    补齐
                                                                </button>
                                                            ) : null}
                                                        </div>
                                                    </TableCell>
                                                    <TableCell className="py-2.5 text-right align-top">
                                                        <div className="flex items-center justify-end gap-0.5">
                                                            {canSplit ? (
                                                                <Button
                                                                    id={`${rowPrefix}-split`}
                                                                    type="button"
                                                                    variant="ghost"
                                                                    size="xs"
                                                                    disabled={
                                                                        disabled
                                                                    }
                                                                    title="将未发数量拆到其他地址"
                                                                    className={
                                                                        detailWorkspaceStyles.inlineLinkButton
                                                                    }
                                                                    onClick={() =>
                                                                        handleSplitUnshipped(
                                                                            index,
                                                                        )
                                                                    }
                                                                >
                                                                    <ScissorsIcon
                                                                        className="size-3"
                                                                        aria-hidden="true"
                                                                    />
                                                                    拆分未发
                                                                </Button>
                                                            ) : null}
                                                            <Button
                                                                id={`${rowPrefix}-edit`}
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon-sm"
                                                                disabled={
                                                                    disabled ||
                                                                    allLocked
                                                                }
                                                                aria-label={
                                                                    allLocked
                                                                        ? `${row.recipient}已发锁定不可修改`
                                                                        : `编辑 ${row.recipient}`
                                                                }
                                                                title={
                                                                    allLocked
                                                                        ? "已发地址不可修改"
                                                                        : hasShipped
                                                                          ? "调整分配数量（地址已锁定）"
                                                                          : "编辑地址"
                                                                }
                                                                className={
                                                                    detailWorkspaceStyles.quietButton
                                                                }
                                                                onClick={() =>
                                                                    setEditingState(
                                                                        {
                                                                            mode: "edit",
                                                                            index,
                                                                            initial:
                                                                                row,
                                                                            shippedFloor:
                                                                                floor,
                                                                        },
                                                                    )
                                                                }
                                                            >
                                                                <PencilIcon
                                                                    className="size-3.5"
                                                                    aria-hidden="true"
                                                                />
                                                            </Button>
                                                            <Button
                                                                id={`${rowPrefix}-remove`}
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon-sm"
                                                                disabled={
                                                                    disabled ||
                                                                    hasShipped
                                                                }
                                                                aria-label={
                                                                    hasShipped
                                                                        ? `${row.recipient}含已发不可移除`
                                                                        : `移除 ${row.recipient}`
                                                                }
                                                                title={
                                                                    hasShipped
                                                                        ? "已发地址不可移除；如需改发剩余数量请先点拆分未发"
                                                                        : "移除地址"
                                                                }
                                                                className={
                                                                    detailWorkspaceStyles.quietDangerButton
                                                                }
                                                                onClick={() =>
                                                                    updateCurrentLineRows(
                                                                        rows.filter(
                                                                            (
                                                                                _,
                                                                                idx,
                                                                            ) =>
                                                                                idx !==
                                                                                index,
                                                                        ),
                                                                    )
                                                                }
                                                            >
                                                                <Trash2Icon
                                                                    className="size-3.5"
                                                                    aria-hidden="true"
                                                                />
                                                            </Button>
                                                        </div>
                                                    </TableCell>
                                                </TableRow>
                                            )
                                        },
                                    )
                                )}
                            </TableBody>
                        </Table>
                    </DetailInlineTable>

                    {totalPages > 1 ? (
                        <div className="flex items-center justify-between text-xs text-muted-foreground">
                            <span className="num">
                                第 {safePage * PRODUCT_ADDRESS_PAGE_SIZE + 1}–
                                {Math.min(
                                    (safePage + 1) * PRODUCT_ADDRESS_PAGE_SIZE,
                                    visibleRows.length,
                                )}{" "}
                                / {visibleRows.length} 个地址
                            </span>
                            <div className="flex items-center gap-1">
                                <Button
                                    id={`${linePrefix}-prev-page`}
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
                                    id={`${linePrefix}-next-page`}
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

function SingleAddressInlineForm({
    prefix,
    unitName,
    mode,
    shippedFloor,
    initial,
    remaining,
    disabled,
    onCancel,
    onSave,
}: {
    prefix: string
    unitName: string
    mode: "add" | "edit"
    shippedFloor: string
    initial: EditableAllocation
    remaining: string
    disabled?: boolean
    onCancel: () => void
    onSave: (value: EditableAllocation) => void
}) {
    const regions = useRegionIndex()
    const hasShipped = isPositiveDecimal(shippedFloor)
    const formPrefix = `${prefix}-inline`

    const schema = React.useMemo(
        () =>
            singleAddressSchema.superRefine(({ quantity }, ctx) => {
                if (!hasShipped) return
                try {
                    if (compareDecimal(quantity.trim(), shippedFloor, 6) < 0) {
                        ctx.addIssue({
                            code: "custom",
                            path: ["quantity"],
                            message: `分配数量不可低于已发数量 ${compactFixed(shippedFloor)}`,
                        })
                    }
                } catch {
                    /* format validated by base schema */
                }
            }),
        [hasShipped, shippedFloor],
    )

    const form = useAppForm({
        defaultValues: {
            recipient: initial.recipient,
            phone: initial.phone,
            region_code: initial.region_code,
            address: initial.address,
            quantity: initial.quantity,
        },
        validators: { onChange: schema },
        onSubmit: ({ value }) => {
            onSave({
                recipient: value.recipient.trim(),
                phone: value.phone.trim(),
                region_code: value.region_code.trim(),
                region_name:
                    value.region_code && regions.data
                        ? regionFullName(regions.data, value.region_code)
                        : initial.region_name,
                address: value.address.trim(),
                quantity: value.quantity.trim(),
            })
        },
    })

    return (
        <div className="space-y-3 rounded-lg border border-primary/30 bg-card p-4 shadow-2xs">
            <div className="flex items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                    <h3 className="font-semibold text-foreground">
                        {mode === "edit" ? "编辑收货地址" : "新增收货地址"}
                    </h3>
                    {hasShipped ? (
                        <StatusBadge
                            tone="info"
                            appearance="quiet"
                            icon={LockIcon}
                            label={`已发 ${compactFixed(shippedFloor)} ${unitName} · 收件信息锁定`}
                        />
                    ) : null}
                </div>
                <Button
                    id={`${formPrefix}-cancel-top`}
                    type="button"
                    variant="ghost"
                    size="xs"
                    className={detailWorkspaceStyles.quietButton}
                    onClick={onCancel}
                >
                    收起
                </Button>
            </div>

            {!hasShipped ? (
                <DeliverySmartPaste
                    idPrefix={formPrefix}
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
            ) : null}

            <form
                noValidate
                onSubmit={(event) => {
                    event.preventDefault()
                    event.stopPropagation()
                    void form.handleSubmit()
                }}
            >
                <DetailFormGrid layout="stack" className="space-y-3">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <form.AppField name="recipient">
                            {(field) => (
                                <field.TextField
                                    id={`${formPrefix}-recipient`}
                                    label="收货人"
                                    disabled={disabled || hasShipped}
                                    required
                                />
                            )}
                        </form.AppField>
                        <form.AppField name="phone">
                            {(field) => (
                                <field.TextField
                                    id={`${formPrefix}-phone`}
                                    label="联系电话"
                                    type="tel"
                                    disabled={disabled || hasShipped}
                                    required
                                />
                            )}
                        </form.AppField>
                    </div>

                    <form.AppField name="region_code">
                        {(field) => (
                            <DeliveryRegionField
                                id={`${formPrefix}-region`}
                                required
                                disabled={disabled || hasShipped}
                                value={field.state.value}
                                onValueChange={(code) =>
                                    field.handleChange(code)
                                }
                                onBlur={field.handleBlur}
                                invalid={
                                    field.state.meta.isTouched &&
                                    !field.state.meta.isValid
                                }
                                errors={toFieldErrors(field.state.meta.errors)}
                            />
                        )}
                    </form.AppField>

                    <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_10rem]">
                        <form.AppField name="address">
                            {(field) => (
                                <field.TextField
                                    id={`${formPrefix}-address`}
                                    label="详细地址"
                                    placeholder="街道、门牌号"
                                    disabled={disabled || hasShipped}
                                    required
                                />
                            )}
                        </form.AppField>
                        <form.AppField name="quantity">
                            {(field) => (
                                <div className="space-y-1">
                                    <field.TextField
                                        id={`${formPrefix}-quantity`}
                                        label={`分配数量（${unitName || "单位"}）`}
                                        type="text"
                                        inputMode="decimal"
                                        inputClassName="num text-right"
                                        disabled={disabled}
                                        required
                                    />
                                    {mode === "add" && remaining ? (
                                        <button
                                            id={`${formPrefix}-fill-remaining`}
                                            type="button"
                                            className="num cursor-pointer text-xs text-primary hover:underline"
                                            onClick={() =>
                                                field.handleChange(remaining)
                                            }
                                        >
                                            填入剩余 {remaining} {unitName}
                                        </button>
                                    ) : null}
                                </div>
                            )}
                        </form.AppField>
                    </div>

                    <div className="flex justify-end gap-2 pt-1">
                        <Button
                            id={`${formPrefix}-cancel`}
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
                                id={`${formPrefix}-submit`}
                                size="sm"
                                disabled={disabled}
                                label={
                                    mode === "edit" ? "保存修改" : "确认添加"
                                }
                            />
                        </form.AppForm>
                    </div>
                </DetailFormGrid>
            </form>
        </div>
    )
}

function UnifiedAddressInlinePanel({
    prefix,
    lines,
    regions,
    disabled,
    onCancel,
    onApply,
}: {
    prefix: string
    lines: readonly ArrangementEditLine[]
    regions?: RegionIndex
    disabled?: boolean
    onCancel: () => void
    onApply: (
        address: UnifiedAddressValue,
        mode: "pending_only" | "all_unshipped",
    ) => void
}) {
    const [applyMode, setApplyMode] = React.useState<
        "pending_only" | "all_unshipped"
    >("pending_only")

    const pendingLineCount = lines.filter((line) =>
        Boolean(lineRemainingQuantity(line.quantity, line.allocations)),
    ).length

    const effectiveMode = pendingLineCount === 0 ? "all_unshipped" : applyMode

    const form = useAppForm({
        defaultValues: {
            recipient: "",
            phone: "",
            region_code: "",
            address: "",
        },
        validators: { onChange: unifiedAddressSchema },
        onSubmit: ({ value }) => {
            onApply(
                {
                    recipient: value.recipient.trim(),
                    phone: value.phone.trim(),
                    region_code: value.region_code.trim(),
                    region_name:
                        value.region_code && regions
                            ? regionFullName(regions, value.region_code)
                            : undefined,
                    address: value.address.trim(),
                },
                effectiveMode,
            )
        },
    })

    return (
        <div className="space-y-3 rounded-lg border border-primary/30 bg-card p-4 shadow-2xs">
            <div className="flex items-center justify-between gap-2">
                <div>
                    <h3 className="font-semibold text-foreground">
                        设为统一收货地址
                    </h3>
                    <p className="text-xs text-muted-foreground">
                        一次填写收件信息，批量分配给待补或全部未发商品（已发包裹原地址自动锁定）。
                    </p>
                </div>
                <Button
                    id={`${prefix}-close-panel`}
                    type="button"
                    variant="ghost"
                    size="xs"
                    className={detailWorkspaceStyles.quietButton}
                    onClick={onCancel}
                >
                    收起
                </Button>
            </div>

            {pendingLineCount > 0 ? (
                <div className="flex flex-wrap items-center gap-1.5">
                    <Button
                        id={`${prefix}-mode-pending`}
                        type="button"
                        variant="outline"
                        size="xs"
                        aria-pressed={effectiveMode === "pending_only"}
                        className={cn(
                            effectiveMode === "pending_only" &&
                                "border-primary/40 bg-primary/8 text-primary",
                        )}
                        onClick={() => setApplyMode("pending_only")}
                    >
                        仅补全待补商品（{pendingLineCount} 项）
                    </Button>
                    <Button
                        id={`${prefix}-mode-all`}
                        type="button"
                        variant="outline"
                        size="xs"
                        aria-pressed={effectiveMode === "all_unshipped"}
                        className={cn(
                            effectiveMode === "all_unshipped" &&
                                "border-primary/40 bg-primary/8 text-primary",
                        )}
                        onClick={() => setApplyMode("all_unshipped")}
                    >
                        替换全部商品未发部分（{lines.length} 项）
                    </Button>
                </div>
            ) : null}

            <DeliverySmartPaste
                idPrefix={prefix}
                disabled={disabled}
                onParsed={(parsed) => {
                    if (parsed.recipient) {
                        form.setFieldValue("recipient", parsed.recipient)
                    }
                    if (parsed.phone) {
                        form.setFieldValue("phone", parsed.phone)
                    }
                    if (parsed.region_code) {
                        form.setFieldValue("region_code", parsed.region_code)
                    }
                    if (parsed.address) {
                        form.setFieldValue("address", parsed.address)
                    }
                }}
            />

            <form
                noValidate
                onSubmit={(event) => {
                    event.preventDefault()
                    event.stopPropagation()
                    void form.handleSubmit()
                }}
            >
                <DetailFormGrid layout="stack" className="space-y-3">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <form.AppField name="recipient">
                            {(field) => (
                                <field.TextField
                                    id={`${prefix}-recipient`}
                                    label="收货人"
                                    disabled={disabled}
                                    required
                                />
                            )}
                        </form.AppField>
                        <form.AppField name="phone">
                            {(field) => (
                                <field.TextField
                                    id={`${prefix}-phone`}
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
                                id={`${prefix}-region`}
                                required
                                disabled={disabled}
                                value={field.state.value}
                                onValueChange={(code) =>
                                    field.handleChange(code)
                                }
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
                                id={`${prefix}-address`}
                                label="详细地址"
                                placeholder="街道、门牌号"
                                disabled={disabled}
                                required
                            />
                        )}
                    </form.AppField>
                    <div className="flex justify-end gap-2 pt-1">
                        <Button
                            id={`${prefix}-cancel`}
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
                                id={`${prefix}-apply`}
                                size="sm"
                                disabled={disabled}
                                label={
                                    effectiveMode === "pending_only"
                                        ? `补齐 ${pendingLineCount} 项待补商品`
                                        : `应用到 ${lines.length} 项商品`
                                }
                            />
                        </form.AppForm>
                    </div>
                </DetailFormGrid>
            </form>
        </div>
    )
}

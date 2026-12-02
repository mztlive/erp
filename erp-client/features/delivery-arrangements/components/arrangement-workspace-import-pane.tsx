"use client"

import * as React from "react"
import { DownloadIcon, FileSpreadsheetIcon } from "lucide-react"

import { OptionCombobox, detailWorkspaceStyles } from "@/components/business"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Textarea } from "@/components/ui/textarea"
import { toast } from "@/components/ui/toast"
import type { RegionIndex } from "@/features/regions"
import { getErrorMessage } from "@/lib/api/errors"
import { downloadBlob } from "@/lib/download-blob"
import { cn } from "@/lib/utils"
import type { ArrangementScope } from "../api"
import {
    MAX_ARRANGEMENT_ALLOCATIONS,
    type ArrangementEditLine,
} from "../lib/arrangement-editor-model"
import { formatArrangementQuantity } from "../lib/arrangement-model"
import {
    arrangementLineLabel,
    arrangementWorkbookMaxMb,
    arrangementWorkbookSnapshot,
    buildArrangementImportPreview,
    createArrangementWorkbook,
    readArrangementWorkbook,
    readPastedArrangementRows,
    type ArrangementImportMode,
    type ArrangementImportPreviewResult,
    type ArrangementImportSource,
} from "../lib/arrangement-workbook"
import { createDeliveryIssueWorkbook } from "../lib/delivery-sheet-codec"
import { DeliveryImportPreview } from "./delivery-import-preview"

type LoadedArrangementPreview = {
    filename: string
    source: ArrangementImportSource
    result: ArrangementImportPreviewResult
    snapshot: string
    filled: boolean
    importMode: ArrangementImportMode
}

export function ArrangementWorkspaceImportPane({
    prefix,
    scope,
    objectId,
    lines,
    regions,
    regionsPending,
    regionsError,
    onRetryRegions,
    disabled = false,
    onApplyLines,
}: {
    prefix: string
    scope: ArrangementScope
    objectId: string
    lines: ArrangementEditLine[]
    regions?: RegionIndex
    regionsPending: boolean
    regionsError: boolean
    onRetryRegions: () => void
    disabled?: boolean
    onApplyLines: (
        nextLines: ArrangementEditLine[],
        changedCount: number,
    ) => void
}) {
    const [targetLineId, setTargetLineId] = React.useState(
        lines[0]?.lineId ?? "",
    )
    const [importMode, setImportMode] =
        React.useState<ArrangementImportMode>("append")
    const [pasteText, setPasteText] = React.useState("")
    const [busy, setBusy] = React.useState(false)
    const [exporting, setExporting] = React.useState(false)
    const [error, setError] = React.useState("")
    const [preview, setPreview] =
        React.useState<LoadedArrangementPreview | null>(null)

    React.useEffect(() => {
        if (!lines.some((line) => line.lineId === targetLineId)) {
            setTargetLineId(lines[0]?.lineId ?? "")
        }
    }, [lines, targetLineId])

    const context = React.useMemo(
        () => ({ scope, objectId, lines }),
        [lines, objectId, scope],
    )

    const currentSnapshot = arrangementWorkbookSnapshot(context)
    const stale = Boolean(preview && preview.snapshot !== currentSnapshot)
    const isFullExport = Boolean(preview?.source.baselines)

    const productOptions = React.useMemo(
        () =>
            lines.map((line, index) => ({
                value: line.lineId,
                label: arrangementLineLabel(line, index),
                description: `共 ${formatArrangementQuantity(line.quantity, line.unit)} · 已有 ${line.allocations.length} 个地址`,
            })),
        [lines],
    )

    const handleExport = async () => {
        if (!regions) {
            onRetryRegions()
            toast.add({
                title: "正在重试加载地区资料，请稍后再试",
                type: "warning",
            })
            return
        }
        setExporting(true)
        try {
            const blob = await createArrangementWorkbook(context, regions)
            downloadBlob(blob, "收货安排.xlsx", {
                linkId: `${prefix}-import-export-file`,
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

    const previewSource = async (
        filename: string,
        read: () => ArrangementImportSource | Promise<ArrangementImportSource>,
        fillOne: boolean,
        mode: ArrangementImportMode,
    ) => {
        if (!regions || busy) return
        const snapshot = arrangementWorkbookSnapshot(context)
        setBusy(true)
        setError("")
        setPreview(null)
        try {
            const source = await read()
            if (!source.rows.length) {
                throw new Error("没有读取到需要导入的地址行")
            }
            const result = await buildArrangementImportPreview(
                source,
                context.lines,
                regions,
                { fillOne, importMode: mode },
            )
            setPreview({
                filename,
                source,
                result,
                snapshot,
                filled: fillOne,
                importMode: mode,
            })
        } catch (reason) {
            setError(getErrorMessage(reason))
        } finally {
            setBusy(false)
        }
    }

    const handleDownloadIssues = async () => {
        if (!preview) return
        try {
            const blob = await createDeliveryIssueWorkbook(
                preview.result.issues,
            )
            downloadBlob(blob, "收货安排问题行.xlsx", {
                linkId: `${prefix}-import-issues-file`,
            })
        } catch (reason) {
            setError(getErrorMessage(reason))
        }
    }

    const canApply = Boolean(
        preview &&
        !stale &&
        !preview.result.overAllocationLimit &&
        preview.result.issues.length === 0 &&
        preview.result.groups.some((group) => group.changes.length > 0) &&
        preview.result.groups.every((group) => !group.blocking),
    )

    const handleApply = () => {
        if (!preview || !canApply || busy || disabled) return
        if (preview.snapshot !== arrangementWorkbookSnapshot(context)) {
            setError("当前页面收货安排已变化，请重新解析核对后再应用。")
            return
        }
        const byLine = new Map(
            preview.result.groups.map((group) => [
                group.line.lineId,
                group.allocations,
            ]),
        )
        const changedCount = preview.result.groups.filter(
            (group) => group.changes.length > 0,
        ).length
        const nextLines = lines.map((line) => {
            const next = byLine.get(line.lineId)
            return next ? { ...line, allocations: next } : line
        })
        onApplyLines(nextLines, changedCount)
        setPreview(null)
        setPasteText("")
    }

    return (
        <div className="space-y-5">
            {regionsError ? (
                <div
                    role="alert"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-destructive/30 bg-destructive-soft/40 px-3.5 py-2.5 text-body-compact text-destructive"
                >
                    <span>地区资料加载失败，暂时无法校验地址地区。</span>
                    <Button
                        id={`${prefix}-import-regions-retry`}
                        type="button"
                        variant="outline"
                        size="xs"
                        onClick={onRetryRegions}
                    >
                        重试加载
                    </Button>
                </div>
            ) : null}

            {/* 方式一：导出本单 Excel 修改后回传（支持多商品、百级地址批量维护） */}
            <section className="space-y-2.5 rounded-lg border border-border/75 bg-surface-sunken/55 p-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <div className="flex items-center gap-1.5 font-medium text-foreground">
                            <FileSpreadsheetIcon
                                className="size-4 text-primary"
                                aria-hidden="true"
                            />
                            <span>
                                方式一：导出本单 Excel，批量增删改后导回
                            </span>
                        </div>
                        <p className="text-xs text-muted-foreground">
                            适合百级地址修改或多商品同步维护；已发数量列为只读下限，回传时会自动校验并保留已发锁定。
                        </p>
                    </div>
                    <Button
                        id={`${prefix}-import-export`}
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={
                            disabled ||
                            exporting ||
                            regionsPending ||
                            lines.length === 0
                        }
                        onClick={() => void handleExport()}
                    >
                        <DownloadIcon
                            data-icon="inline-start"
                            className="size-3.5"
                            aria-hidden="true"
                        />
                        {exporting ? "导出中…" : "导出当前安排 (.xlsx)"}
                    </Button>
                </div>
            </section>

            {/* 方式二：上传 Excel（导出表 / 客户名单）或粘贴多行 */}
            <section className="space-y-4 rounded-lg border border-border/75 p-4">
                <div className="space-y-1">
                    <h3 className="font-medium text-foreground">
                        方式二：导入 Excel 或粘贴多行地址
                    </h3>
                    <p className="text-xs text-muted-foreground">
                        上传本单导出文件会自动按商品匹配；上传客户地址名单或粘贴文本时，请先指定对应商品。
                    </p>
                </div>

                <div className="grid gap-3 sm:grid-cols-2">
                    <div className="space-y-1.5">
                        <Label htmlFor={`${prefix}-import-target`}>
                            客户名单 / 粘贴对应商品
                        </Label>
                        <OptionCombobox
                            id={`${prefix}-import-target`}
                            aria-label="客户名单对应商品"
                            allowClear={false}
                            disabled={disabled || busy || Boolean(preview)}
                            options={productOptions}
                            value={targetLineId}
                            onValueChange={(next) => {
                                if (next) setTargetLineId(next)
                            }}
                            placeholder="选择导入目标商品…"
                        />
                    </div>

                    <div className="space-y-1.5">
                        <span className="block text-xs font-medium text-foreground">
                            客户名单导入方式
                        </span>
                        <div className="flex flex-wrap items-center gap-1.5">
                            <Button
                                id={`${prefix}-import-mode-append`}
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={disabled || busy}
                                aria-pressed={importMode === "append"}
                                className={cn(
                                    importMode === "append" &&
                                        "border-primary/40 bg-primary/8 text-primary",
                                )}
                                onClick={() => {
                                    setImportMode("append")
                                    if (preview && !isFullExport) {
                                        void previewSource(
                                            preview.filename,
                                            () => preview.source,
                                            preview.filled,
                                            "append",
                                        )
                                    }
                                }}
                            >
                                追加到待补余量
                            </Button>
                            <Button
                                id={`${prefix}-import-mode-replace`}
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={disabled || busy}
                                aria-pressed={
                                    importMode === "replace_unshipped"
                                }
                                className={cn(
                                    importMode === "replace_unshipped" &&
                                        "border-primary/40 bg-primary/8 text-primary",
                                )}
                                onClick={() => {
                                    setImportMode("replace_unshipped")
                                    if (preview && !isFullExport) {
                                        void previewSource(
                                            preview.filename,
                                            () => preview.source,
                                            preview.filled,
                                            "replace_unshipped",
                                        )
                                    }
                                }}
                            >
                                替换未发地址
                            </Button>
                        </div>
                    </div>
                </div>

                <div className="space-y-1.5">
                    <Label htmlFor={`${prefix}-import-upload`}>
                        上传 Excel 文件（.xlsx，最大 {arrangementWorkbookMaxMb}{" "}
                        MB）
                    </Label>
                    <Input
                        id={`${prefix}-import-upload`}
                        type="file"
                        accept=".xlsx"
                        disabled={disabled || !regions || busy}
                        onChange={(event) => {
                            const file = event.target.files?.[0]
                            event.target.value = ""
                            if (file) {
                                void previewSource(
                                    file.name,
                                    () =>
                                        readArrangementWorkbook(
                                            file,
                                            context,
                                            targetLineId,
                                        ),
                                    false,
                                    importMode,
                                )
                            }
                        }}
                    />
                </div>

                {!preview ? (
                    <div className="space-y-2">
                        <Label htmlFor={`${prefix}-import-paste`}>
                            或从 Excel 直接复制 6–7 列地址行粘贴
                        </Label>
                        <Textarea
                            id={`${prefix}-import-paste`}
                            rows={4}
                            value={pasteText}
                            disabled={disabled || busy}
                            placeholder={
                                "收货人\t联系电话\t省\t市\t区县\t详细地址\t配送数量（选填）\n张三\t13800138001\t北京市\t市辖区\t朝阳区\t测试路 1 号\t10"
                            }
                            className="bg-card text-body-compact"
                            onChange={(event) => {
                                setPasteText(event.target.value)
                                if (error) setError("")
                            }}
                        />
                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                id={`${prefix}-import-parse`}
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={
                                    disabled ||
                                    !pasteText.trim() ||
                                    !regions ||
                                    busy
                                }
                                onClick={() =>
                                    void previewSource(
                                        "粘贴的地址",
                                        () =>
                                            readPastedArrangementRows(
                                                pasteText,
                                                context,
                                                targetLineId,
                                            ),
                                        false,
                                        importMode,
                                    )
                                }
                            >
                                {busy ? "正在核对…" : "解析预览"}
                            </Button>
                            <Button
                                id={`${prefix}-import-fill-one`}
                                type="button"
                                variant="ghost"
                                size="sm"
                                className={detailWorkspaceStyles.subtleButton}
                                disabled={
                                    disabled ||
                                    !pasteText.trim() ||
                                    !regions ||
                                    busy
                                }
                                onClick={() =>
                                    void previewSource(
                                        "粘贴的地址",
                                        () =>
                                            readPastedArrangementRows(
                                                pasteText,
                                                context,
                                                targetLineId,
                                            ),
                                        true,
                                        importMode,
                                    )
                                }
                            >
                                空白数量按 1 解析
                            </Button>
                        </div>
                    </div>
                ) : null}

                {busy ? (
                    <p
                        role="status"
                        className="text-body-compact text-muted-foreground"
                    >
                        正在解析并校验地址与已发保护…
                    </p>
                ) : null}

                {error ? (
                    <p
                        role="alert"
                        className="text-body-compact text-destructive"
                    >
                        {error}
                    </p>
                ) : null}

                {stale ? (
                    <p
                        role="alert"
                        className="text-body-compact text-destructive"
                    >
                        当前收货安排已发生变化，请点击「重新导入」再次核对。
                    </p>
                ) : null}

                {preview && !stale && regions ? (
                    <div className="space-y-3 border-t border-border/60 pt-3">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="num text-xs text-muted-foreground">
                                应用后全单地址配额：
                                {preview.result.totalAfterApply} /{" "}
                                {MAX_ARRANGEMENT_ALLOCATIONS} 条
                            </span>
                            <div className="flex flex-wrap items-center gap-2">
                                {!isFullExport &&
                                !preview.filled &&
                                preview.source.rows.some((r) => !r.cells[6]) ? (
                                    <Button
                                        id={`${prefix}-import-preview-fill-one`}
                                        type="button"
                                        variant="outline"
                                        size="xs"
                                        onClick={() =>
                                            void previewSource(
                                                preview.filename,
                                                () => preview.source,
                                                true,
                                                preview.importMode,
                                            )
                                        }
                                    >
                                        空白数量填 1
                                    </Button>
                                ) : null}
                                <Button
                                    id={`${prefix}-import-reset`}
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    className={
                                        detailWorkspaceStyles.quietButton
                                    }
                                    onClick={() => {
                                        setPreview(null)
                                        setError("")
                                    }}
                                >
                                    重新导入
                                </Button>
                                <Button
                                    id={`${prefix}-import-apply`}
                                    type="button"
                                    size="sm"
                                    disabled={!canApply || disabled}
                                    onClick={handleApply}
                                >
                                    应用到当前草稿
                                </Button>
                            </div>
                        </div>

                        <DeliveryImportPreview
                            groups={preview.result.groups.map((group) => ({
                                key: group.line.lineId,
                                label: group.label,
                                unitName: group.unitName,
                                changes: group.changes,
                                summary: group.summary,
                                blocking: group.blocking,
                            }))}
                            issues={preview.result.issues}
                            skipped={preview.result.skipped}
                            regions={regions}
                            filename={preview.filename}
                            prefix={`${prefix}-import`}
                            allowPartial
                            onDownloadIssues={() => void handleDownloadIssues()}
                        />
                    </div>
                ) : null}
            </section>
        </div>
    )
}

"use client"

import * as React from "react"
import { ClipboardPasteIcon } from "lucide-react"
import { detailWorkspaceStyles } from "@/components/business"
import { Alert, AlertDescription } from "@/components/ui/alert"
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
import { Label } from "@/components/ui/label"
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
import { getErrorMessage } from "@/lib/api/errors"
import { cn } from "@/lib/utils"
import {
    applyDemandPastePreview,
    buildDemandPastePreview,
    detectDemandPasteDefaults,
    type DemandPasteMode,
    type DemandPastePreview,
    type DemandSequenceField,
} from "../lib/demand-paste"
import type { InquiryLine } from "../types"

const SEQUENCE_FIELD_OPTIONS: {
    value: DemandSequenceField
    label: string
}[] = [
    { value: "quantity", label: "需求数量" },
    { value: "sales_reference_price_gross", label: "销售价" },
    { value: "delivery_due_at", label: "要求交付日" },
]

export function InquiryDemandPasteDialog({
    open,
    onOpenChange,
    allLines,
    filteredLines,
    isFiltered,
    disabled = false,
    onApply,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    allLines: readonly InquiryLine[]
    filteredLines: readonly InquiryLine[]
    isFiltered: boolean
    disabled?: boolean
    onApply: (nextLines: InquiryLine[], updatedCount: number) => void
}) {
    const [text, setText] = React.useState("")
    const [mode, setMode] = React.useState<DemandPasteMode>("sku")
    const [sequenceField, setSequenceField] =
        React.useState<DemandSequenceField>("quantity")
    const [modeTouched, setModeTouched] = React.useState(false)
    const [skipErrors, setSkipErrors] = React.useState(true)

    React.useEffect(() => {
        if (!open) {
            setText("")
            setMode("sku")
            setSequenceField("quantity")
            setModeTouched(false)
            setSkipErrors(true)
        }
    }, [open])

    const handleTextChange = (nextText: string) => {
        setText(nextText)
        if (!modeTouched && nextText.trim()) {
            const detected = detectDemandPasteDefaults(nextText)
            setMode(detected.mode)
            setSequenceField(detected.sequenceField)
        }
    }

    const previewResult = React.useMemo<{
        preview: DemandPastePreview | null
        parseError: string | null
    }>(() => {
        if (!text.trim()) return { preview: null, parseError: null }
        try {
            return {
                preview: buildDemandPastePreview(text, {
                    mode,
                    sequenceField,
                    allLines,
                    filteredLines,
                }),
                parseError: null,
            }
        } catch (error) {
            return {
                preview: null,
                parseError: getErrorMessage(error, "粘贴内容解析失败"),
            }
        }
    }, [allLines, filteredLines, mode, sequenceField, text])

    const preview = previewResult.preview
    const canConfirm =
        !disabled &&
        Boolean(preview) &&
        preview!.updateCount > 0 &&
        (skipErrors || preview!.errorCount === 0)

    const handleConfirm = () => {
        if (!preview || !canConfirm) return
        const { nextLines, updatedCount } = applyDemandPastePreview(
            allLines,
            preview.rows,
        )
        if (updatedCount > 0) {
            onApply(nextLines, updatedCount)
        }
        onOpenChange(false)
    }

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                size="xl"
                scroll="body"
                closeButtonId="sales-inquiry-demand-paste-close"
            >
                <DialogHeader>
                    <DialogTitle>Excel 批量粘贴需求数据</DialogTitle>
                    <DialogDescription>
                        从 Excel 复制后直接粘贴：支持按「SKU + 数量 + 销售价 +
                        交付日」多列匹配，或按当前筛选行序（共{" "}
                        <span className="num font-medium text-foreground">
                            {filteredLines.length}
                        </span>{" "}
                        行）批量粘贴单列/多列数值。
                    </DialogDescription>
                </DialogHeader>

                <DialogBody className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                            <Label className="mr-1 text-xs text-muted-foreground">
                                匹配方式
                            </Label>
                            <div
                                role="group"
                                aria-label="粘贴匹配方式"
                                className="inline-flex items-center rounded-md bg-muted/65 p-0.5"
                            >
                                <button
                                    id="sales-inquiry-paste-mode-sku"
                                    type="button"
                                    aria-pressed={mode === "sku"}
                                    onClick={() => {
                                        setMode("sku")
                                        setModeTouched(true)
                                    }}
                                    className={cn(
                                        "cursor-pointer rounded-sm px-2.5 py-1 text-xs transition-colors",
                                        mode === "sku"
                                            ? "bg-card font-medium text-foreground shadow-2xs"
                                            : "text-muted-foreground hover:text-foreground",
                                    )}
                                >
                                    按 SKU 匹配
                                </button>
                                <button
                                    id="sales-inquiry-paste-mode-sequence"
                                    type="button"
                                    aria-pressed={mode === "sequence"}
                                    onClick={() => {
                                        setMode("sequence")
                                        setModeTouched(true)
                                    }}
                                    className={cn(
                                        "cursor-pointer rounded-sm px-2.5 py-1 text-xs transition-colors",
                                        mode === "sequence"
                                            ? "bg-card font-medium text-foreground shadow-2xs"
                                            : "text-muted-foreground hover:text-foreground",
                                    )}
                                >
                                    按当前{isFiltered ? "筛选" : ""}行序粘贴
                                </button>
                            </div>
                        </div>

                        {mode === "sequence" ? (
                            <div className="flex flex-wrap items-center gap-1.5">
                                <Label className="text-xs text-muted-foreground">
                                    单列目标字段
                                </Label>
                                <div
                                    role="group"
                                    aria-label="单列粘贴目标字段"
                                    className="inline-flex items-center rounded-md bg-muted/65 p-0.5"
                                >
                                    {SEQUENCE_FIELD_OPTIONS.map((option) => (
                                        <button
                                            key={option.value}
                                            id={`sales-inquiry-paste-seq-field-${option.value}`}
                                            type="button"
                                            aria-pressed={
                                                sequenceField === option.value
                                            }
                                            onClick={() => {
                                                setSequenceField(option.value)
                                                setModeTouched(true)
                                            }}
                                            className={cn(
                                                "cursor-pointer rounded-sm px-2 py-1 text-xs transition-colors",
                                                sequenceField === option.value
                                                    ? "bg-card font-medium text-foreground shadow-2xs"
                                                    : "text-muted-foreground hover:text-foreground",
                                            )}
                                        >
                                            {option.label}
                                        </button>
                                    ))}
                                </div>
                            </div>
                        ) : null}
                    </div>

                    <div className="space-y-1.5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <Label htmlFor="sales-inquiry-paste-input">
                                粘贴内容
                            </Label>
                            <span className="text-xs text-muted-foreground">
                                {mode === "sku"
                                    ? "列顺序：SKU [Tab] 数量 [Tab] 销售价 [Tab] 交付日（留空列不覆盖原值）"
                                    : "支持单列数值，或「数量 [Tab] 销售价 [Tab] 交付日」多列按行序写入"}
                            </span>
                        </div>
                        <Textarea
                            id="sales-inquiry-paste-input"
                            rows={5}
                            value={text}
                            onChange={(event) =>
                                handleTextChange(event.target.value)
                            }
                            placeholder={
                                mode === "sku"
                                    ? "SKU-001\t10\t98.5\t2026-12-20\nSKU-002\t5\t\t2026-12-25"
                                    : "10\n20\n30"
                            }
                            className="num min-h-24 text-body-compact"
                        />
                    </div>

                    {previewResult.parseError ? (
                        <Alert variant="destructive">
                            <AlertDescription>
                                {previewResult.parseError}
                            </AlertDescription>
                        </Alert>
                    ) : null}

                    {preview && preview.rows.length > 0 ? (
                        <div className="space-y-2">
                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                <div className="flex flex-wrap items-center gap-3">
                                    <span className="font-medium text-foreground">
                                        预览结果（共{" "}
                                        <span className="num">
                                            {preview.rows.length}
                                        </span>{" "}
                                        行）
                                    </span>
                                    <span className="text-success-soft-foreground">
                                        可写入{" "}
                                        <span className="num font-medium">
                                            {preview.updateCount}
                                        </span>{" "}
                                        行
                                    </span>
                                    {preview.unchangedCount > 0 ? (
                                        <span className="text-muted-foreground">
                                            无变化{" "}
                                            <span className="num">
                                                {preview.unchangedCount}
                                            </span>{" "}
                                            行
                                        </span>
                                    ) : null}
                                    {preview.errorCount > 0 ? (
                                        <span className="text-destructive">
                                            异常/未匹配{" "}
                                            <span className="num font-medium">
                                                {preview.errorCount}
                                            </span>{" "}
                                            行
                                        </span>
                                    ) : null}
                                </div>

                                {preview.errorCount > 0 &&
                                preview.updateCount > 0 ? (
                                    <label
                                        htmlFor="sales-inquiry-paste-skip-errors"
                                        className="inline-flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground"
                                    >
                                        <NativeCheckbox
                                            id="sales-inquiry-paste-skip-errors"
                                            checked={skipErrors}
                                            onCheckedChange={(checked) =>
                                                setSkipErrors(checked)
                                            }
                                        />
                                        <span>
                                            仅写入校验通过的{" "}
                                            <span className="num">
                                                {preview.updateCount}
                                            </span>{" "}
                                            行（跳过异常行）
                                        </span>
                                    </label>
                                ) : null}
                            </div>

                            <div className="max-h-72 overflow-y-auto rounded-md border">
                                <Table className="min-w-[680px] table-fixed">
                                    <TableHeader className="sticky top-0 z-10 bg-card">
                                        <TableRow>
                                            <TableHead className="w-14">
                                                行
                                            </TableHead>
                                            <TableHead>商品 / SKU</TableHead>
                                            <TableHead className="w-36 text-right">
                                                需求数量
                                            </TableHead>
                                            <TableHead className="w-36 text-right">
                                                销售价
                                            </TableHead>
                                            <TableHead className="w-40">
                                                要求交付日
                                            </TableHead>
                                            <TableHead className="w-44">
                                                状态
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {preview.rows.map((row) => (
                                            <TableRow key={row.id}>
                                                <TableCell className="num text-muted-foreground">
                                                    #{row.sourceLineNumber}
                                                </TableCell>
                                                <TableCell className="whitespace-normal">
                                                    <p className="truncate font-medium text-foreground">
                                                        {row.productName}
                                                    </p>
                                                    <p className="num truncate text-xs text-muted-foreground">
                                                        {row.skuCode}
                                                    </p>
                                                </TableCell>
                                                <TableCell className="num text-right">
                                                    {row.nextQuantity !==
                                                    undefined ? (
                                                        <span>
                                                            <span className="text-muted-foreground">
                                                                {
                                                                    row.currentQuantity
                                                                }{" "}
                                                                →{" "}
                                                            </span>
                                                            <span className="font-medium text-foreground">
                                                                {
                                                                    row.nextQuantity
                                                                }
                                                            </span>
                                                        </span>
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            {
                                                                row.currentQuantity
                                                            }
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="num text-right">
                                                    {row.nextPrice !==
                                                    undefined ? (
                                                        <span>
                                                            <span className="text-muted-foreground">
                                                                {row.currentPrice ??
                                                                    "—"}{" "}
                                                                →{" "}
                                                            </span>
                                                            <span className="font-medium text-foreground">
                                                                {row.nextPrice ??
                                                                    "—"}
                                                            </span>
                                                        </span>
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            {row.currentPrice ??
                                                                "—"}
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="num">
                                                    {row.nextDueDate !==
                                                    undefined ? (
                                                        <span>
                                                            <span className="text-muted-foreground">
                                                                {row.currentDueDate ||
                                                                    "—"}{" "}
                                                                →{" "}
                                                            </span>
                                                            <span className="font-medium text-foreground">
                                                                {
                                                                    row.nextDueDate
                                                                }
                                                            </span>
                                                        </span>
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            {row.currentDueDate ||
                                                                "—"}
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="whitespace-normal">
                                                    {row.status === "update" ? (
                                                        <StatusBadge
                                                            tone="success"
                                                            label="将更新"
                                                        />
                                                    ) : row.status ===
                                                      "unchanged" ? (
                                                        <StatusBadge
                                                            tone="neutral"
                                                            label="无变化"
                                                        />
                                                    ) : (
                                                        <div className="space-y-0.5">
                                                            <StatusBadge
                                                                tone={
                                                                    row.status ===
                                                                    "unmatched"
                                                                        ? "warning"
                                                                        : "destructive"
                                                                }
                                                                label={
                                                                    row.status ===
                                                                    "unmatched"
                                                                        ? "未匹配"
                                                                        : "异常"
                                                                }
                                                            />
                                                            {row.error ? (
                                                                <p className="text-tiny text-destructive">
                                                                    {row.error}
                                                                </p>
                                                            ) : null}
                                                        </div>
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </div>
                        </div>
                    ) : (
                        <div className="flex flex-col items-center gap-1.5 rounded-lg border border-dashed border-border/80 bg-surface-sunken/50 px-6 py-8 text-center">
                            <ClipboardPasteIcon
                                className="size-5 text-muted-foreground"
                                aria-hidden="true"
                            />
                            <p className="text-body-compact font-medium text-foreground">
                                粘贴表格数据后自动生成更新预览
                            </p>
                            <p className="text-xs text-muted-foreground">
                                可直接从 Excel
                                复制多行数据，不会改变未粘贴的列。
                            </p>
                        </div>
                    )}
                </DialogBody>

                <DialogFooter>
                    <Button
                        id="sales-inquiry-paste-cancel"
                        type="button"
                        variant="outline"
                        onClick={() => onOpenChange(false)}
                    >
                        取消
                    </Button>
                    <Button
                        id="sales-inquiry-paste-confirm"
                        type="button"
                        disabled={!canConfirm}
                        onClick={handleConfirm}
                    >
                        确认写入{" "}
                        {preview && preview.updateCount > 0 ? (
                            <span className="num">
                                （{preview.updateCount} 行）
                            </span>
                        ) : null}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}
export { detailWorkspaceStyles }

"use client"

import * as React from "react"
import { ClipboardPasteIcon } from "lucide-react"
import { MoneyValue, detailWorkspaceStyles } from "@/components/business"
import { Alert, AlertDescription } from "@/components/ui/alert"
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
import type { FeedbackTerms } from "../lib/feedback-editing"
import {
    applyParsedPasteRows,
    formatPasteTaxPercent,
    parseFeedbackPasteText,
} from "../lib/feedback-paste"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryFeedbackLine,
    type InquiryLine,
} from "../types"

export function InquiryFeedbackPasteDialog({
    demand,
    lines,
    disabled,
    defaultTerms,
    onChange,
}: {
    demand: readonly InquiryLine[]
    lines: readonly InquiryFeedbackLine[]
    disabled: boolean
    defaultTerms?: Partial<FeedbackTerms>
    onChange: (lines: InquiryFeedbackLine[]) => void
}) {
    const [open, setOpen] = React.useState(false)
    const [rawText, setRawText] = React.useState("")
    const [markPendingAvailable, setMarkPendingAvailable] = React.useState(true)

    const parsed = React.useMemo(
        () => parseFeedbackPasteText(rawText, demand, lines),
        [rawText, demand, lines],
    )

    const handleApply = () => {
        if (parsed.validCount === 0) return
        const { nextLines, appliedCount } = applyParsedPasteRows(
            lines,
            demand,
            parsed.rows,
            { markPendingAvailable, defaultTerms },
        )
        onChange(nextLines)
        toast.add({
            title: `已从粘贴内容回填 ${appliedCount} 项商品报价`,
            description:
                parsed.errorCount > 0
                    ? `已跳过 ${parsed.errorCount} 行格式或匹配异常记录。`
                    : "请核对明细后保存处理进度。",
            type: "success",
        })
        setRawText("")
        setOpen(false)
    }

    return (
        <>
            <Button
                id="procurement-feedback-paste-open"
                type="button"
                variant="ghost"
                size="sm"
                className={detailWorkspaceStyles.subtleButton}
                disabled={disabled}
                title="从 Excel 复制 SKU、含税单价、税率、可供数量粘贴批量回填"
                onClick={() => setOpen(true)}
            >
                <ClipboardPasteIcon
                    aria-hidden="true"
                    data-icon="inline-start"
                />
                粘贴回填
            </Button>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    id="procurement-feedback-paste-dialog"
                    size="xl"
                    scroll="body"
                    closeButtonId="procurement-feedback-paste-close"
                >
                    <DialogHeader>
                        <DialogTitle>从 Excel 粘贴批量回填报价</DialogTitle>
                        <DialogDescription>
                            支持直接从 Excel 复制多行数据，每行按制表符分隔：SKU
                            编码、含税单价、税率（可选，如 13 或
                            13%）、可供数量（可选）。
                        </DialogDescription>
                    </DialogHeader>
                    <DialogBody className="space-y-4">
                        <div className="space-y-1.5">
                            <Label
                                htmlFor="procurement-feedback-paste-input"
                                className="text-xs font-medium text-foreground/80"
                            >
                                粘贴表格内容
                            </Label>
                            <Textarea
                                id="procurement-feedback-paste-input"
                                rows={6}
                                className="num font-mono text-body-compact"
                                placeholder={
                                    "示例（可直接从 Excel 多列复制）：\nSKU-1001\t128.50\t13%\t10\nSKU-1002\t65.00\t9"
                                }
                                value={rawText}
                                onChange={(event) =>
                                    setRawText(event.target.value)
                                }
                            />
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="procurement-feedback-paste-mark-available"
                                    checked={markPendingAvailable}
                                    onCheckedChange={(checked) =>
                                        setMarkPendingAvailable(
                                            Boolean(checked),
                                        )
                                    }
                                />
                                <Label
                                    htmlFor="procurement-feedback-paste-mark-available"
                                    className="text-xs font-normal"
                                >
                                    将匹配到的「待回复」商品自动设为可供应
                                </Label>
                            </div>
                            {parsed.rows.length > 0 && (
                                <p className="num text-xs text-muted-foreground">
                                    共解析 {parsed.rows.length} 条 · 可回填{" "}
                                    <span className="font-medium text-foreground">
                                        {parsed.validCount}
                                    </span>{" "}
                                    条
                                    {parsed.errorCount > 0 ? (
                                        <span className="text-destructive">
                                            {" "}
                                            · 异常 {parsed.errorCount} 条
                                        </span>
                                    ) : null}
                                </p>
                            )}
                        </div>

                        {parsed.errorCount > 0 && (
                            <Alert variant="warning">
                                <AlertDescription>
                                    存在 {parsed.errorCount}{" "}
                                    条未匹配或格式异常的行，应用时将自动跳过异常行并仅回填校验通过的商品。
                                </AlertDescription>
                            </Alert>
                        )}

                        {parsed.rows.length > 0 && (
                            <div className="max-h-72 overflow-auto rounded-lg border">
                                <Table data-density="compact">
                                    <TableHeader className="sticky top-0 z-10 bg-surface-sunken">
                                        <TableRow>
                                            <TableHead className="w-14">
                                                行号
                                            </TableHead>
                                            <TableHead>SKU / 商品</TableHead>
                                            <TableHead className="text-right">
                                                含税单价
                                            </TableHead>
                                            <TableHead className="text-right">
                                                税率
                                            </TableHead>
                                            <TableHead className="text-right">
                                                可供数量
                                            </TableHead>
                                            <TableHead>状态 / 提示</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {parsed.rows.map((row) => (
                                            <TableRow key={row.rowKey}>
                                                <TableCell className="num text-xs text-muted-foreground">
                                                    第 {row.sourceRowNumber} 行
                                                </TableCell>
                                                <TableCell className="whitespace-normal">
                                                    <div className="min-w-0">
                                                        <p className="truncate font-medium">
                                                            {row.productName}
                                                        </p>
                                                        <p className="num text-xs text-muted-foreground">
                                                            {row.rawSku || "—"}
                                                        </p>
                                                    </div>
                                                </TableCell>
                                                <TableCell className="text-right">
                                                    {row.unitPriceGross !==
                                                    null ? (
                                                        <MoneyValue
                                                            value={
                                                                row.unitPriceGross
                                                            }
                                                            display="exact"
                                                            showHint={false}
                                                        />
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            —
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="num text-right text-xs">
                                                    {row.taxRate !== null
                                                        ? formatPasteTaxPercent(
                                                              row.taxRate,
                                                          )
                                                        : "保留原值"}
                                                </TableCell>
                                                <TableCell className="num text-right text-xs">
                                                    {row.availableQuantity !==
                                                    null ? (
                                                        <span>
                                                            {
                                                                row.availableQuantity
                                                            }
                                                            {row.nextConclusion
                                                                ? `（${INQUIRY_CONCLUSION_LABEL[row.nextConclusion]}）`
                                                                : ""}
                                                        </span>
                                                    ) : (
                                                        <span className="text-muted-foreground">
                                                            {row.demandQuantity
                                                                ? `需求 ${row.demandQuantity}`
                                                                : "—"}
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="whitespace-normal">
                                                    {row.error ? (
                                                        <div className="space-y-0.5">
                                                            <StatusBadge
                                                                tone="destructive"
                                                                label="异常"
                                                            />
                                                            <p className="text-xs text-destructive">
                                                                {row.error}
                                                            </p>
                                                        </div>
                                                    ) : (
                                                        <div className="space-y-0.5">
                                                            <StatusBadge
                                                                tone="success"
                                                                label="可回填"
                                                            />
                                                            {row.warning ? (
                                                                <p className="text-xs text-warning-soft-foreground">
                                                                    {
                                                                        row.warning
                                                                    }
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
                        )}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="procurement-feedback-paste-cancel"
                            type="button"
                            variant="outline"
                            onClick={() => setOpen(false)}
                        >
                            取消
                        </Button>
                        <Button
                            id="procurement-feedback-paste-apply"
                            type="button"
                            disabled={disabled || parsed.validCount === 0}
                            onClick={handleApply}
                        >
                            回填 {parsed.validCount} 项商品
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    )
}

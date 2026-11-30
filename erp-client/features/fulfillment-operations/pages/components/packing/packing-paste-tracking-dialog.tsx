"use client"

import { useEffect, useMemo, useState } from "react"
import { OptionCombobox } from "@/components/business"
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
import { Textarea } from "@/components/ui/textarea"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import type {
    DeliveryAddressSnapshot,
    DeliveryPacking,
} from "../../../lib/delivery-packing"
import {
    previewBatchPasteTracking,
    type BatchPasteMatchMode,
} from "../../../lib/packing-allocation"

/** 批量粘贴物流单号弹窗：支持按顺序或按收货人/手机号匹配、识别常见快递前缀、预览冲突并一步撤销。 */
export function PackingPasteTrackingDialog({
    packing,
    source,
    targetDestKeys,
    parcelNumbers,
    scopeLabel,
    disabled,
    onApply,
    onClose,
}: {
    packing: DeliveryPacking
    source: DeliveryAddressSnapshot
    targetDestKeys: readonly string[]
    parcelNumbers: ReadonlyMap<string, number>
    scopeLabel?: string
    disabled?: boolean
    onApply: (next: DeliveryPacking) => void
    onClose: () => void
}) {
    const [rawText, setRawText] = useState("")
    const [onlyEmpty, setOnlyEmpty] = useState(true)
    const [autoDetectCarrier, setAutoDetectCarrier] = useState(true)
    const [defaultCarrier, setDefaultCarrier] = useState("")
    const [matchMode, setMatchMode] = useState<BatchPasteMatchMode>("order")
    const [manualModeSelected, setManualModeSelected] = useState(false)
    const [autoSwitchedRecipient, setAutoSwitchedRecipient] = useState(false)

    const prefix = "fulfillment-packing-paste-tracking"
    const supportsRecipientMode = targetDestKeys.length > 1
    const effectiveMode: BatchPasteMatchMode = supportsRecipientMode
        ? matchMode
        : "order"

    const preview = useMemo(
        () =>
            previewBatchPasteTracking(
                packing,
                source,
                targetDestKeys,
                rawText,
                {
                    onlyEmpty,
                    autoDetectCarrier,
                    defaultCarrier,
                    parcelNumbers,
                    matchMode: effectiveMode,
                },
            ),
        [
            autoDetectCarrier,
            defaultCarrier,
            effectiveMode,
            onlyEmpty,
            packing,
            parcelNumbers,
            rawText,
            source,
            targetDestKeys,
        ],
    )

    const hasConflict = preview.rows.some((row) => Boolean(row.conflict))
    const confirmLabel =
        preview.unmatchedEntries.length > 0
            ? `填入已匹配的 ${preview.rows.length} 个包裹`
            : "应用填充"

    useEffect(() => {
        if (!rawText.trim()) {
            setAutoSwitchedRecipient(false)
            return
        }
        if (
            supportsRecipientMode &&
            !manualModeSelected &&
            matchMode === "order" &&
            preview.looksLikeRecipientTable
        ) {
            setMatchMode("recipient")
            setAutoSwitchedRecipient(true)
        }
    }, [
        manualModeSelected,
        matchMode,
        preview.looksLikeRecipientTable,
        rawText,
        supportsRecipientMode,
    ])

    const scopePrefix = scopeLabel ? `作用范围：${scopeLabel}。` : ""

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
                    <DialogTitle>批量粘贴物流单号</DialogTitle>
                    <DialogDescription>
                        {scopePrefix}
                        {effectiveMode === "recipient"
                            ? "每行输入「收货人或手机号 + 物流公司(可选) + 单号」（支持制表符、逗号或空格分隔）。未指定物流公司时将尝试按单号前缀自动识别。"
                            : "每行一个单号，或「物流公司 + 空格/制表符 + 单号」。未指定物流公司时将尝试按单号前缀自动识别。"}
                    </DialogDescription>
                </DialogHeader>
                <DialogBody className="space-y-4">
                    {supportsRecipientMode ? (
                        <div
                            role="tablist"
                            aria-label="单号匹配方式"
                            className="flex flex-wrap gap-1.5 rounded-md bg-surface-sunken p-1"
                        >
                            <Button
                                id={`${prefix}-mode-order`}
                                type="button"
                                role="tab"
                                aria-selected={effectiveMode === "order"}
                                size="xs"
                                variant={
                                    effectiveMode === "order"
                                        ? "secondary"
                                        : "ghost"
                                }
                                onClick={() => {
                                    setManualModeSelected(true)
                                    setAutoSwitchedRecipient(false)
                                    setMatchMode("order")
                                }}
                            >
                                按顺序填入
                            </Button>
                            <Button
                                id={`${prefix}-mode-recipient`}
                                type="button"
                                role="tab"
                                aria-selected={effectiveMode === "recipient"}
                                size="xs"
                                variant={
                                    effectiveMode === "recipient"
                                        ? "secondary"
                                        : "ghost"
                                }
                                onClick={() => {
                                    setManualModeSelected(true)
                                    setAutoSwitchedRecipient(false)
                                    setMatchMode("recipient")
                                }}
                            >
                                按手机号或收货人匹配
                            </Button>
                        </div>
                    ) : null}

                    {autoSwitchedRecipient && effectiveMode === "recipient" ? (
                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-info-border/70 bg-info-soft/50 px-3 py-2 text-xs text-info-soft-foreground">
                            <span>
                                已自动按手机号或收货人智能匹配，也可切换为「按顺序填入」。
                            </span>
                            <Button
                                id={`${prefix}-switch-order`}
                                type="button"
                                size="xs"
                                variant="secondary"
                                onClick={() => {
                                    setManualModeSelected(true)
                                    setAutoSwitchedRecipient(false)
                                    setMatchMode("order")
                                }}
                            >
                                切回按顺序填入
                            </Button>
                        </div>
                    ) : null}

                    {effectiveMode === "order" &&
                    preview.looksLikeRecipientTable ? (
                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-info-border/70 bg-info-soft/50 px-3 py-2 text-xs text-info-soft-foreground">
                            <span>
                                检测到粘贴文本首列包含收货人或手机号，建议切换为按人或手机号自动匹配包裹。
                            </span>
                            <Button
                                id={`${prefix}-switch-recipient`}
                                type="button"
                                size="xs"
                                variant="secondary"
                                onClick={() => {
                                    setManualModeSelected(true)
                                    setAutoSwitchedRecipient(false)
                                    setMatchMode("recipient")
                                }}
                            >
                                切换匹配方式
                            </Button>
                        </div>
                    ) : null}

                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex flex-wrap items-center gap-4">
                            <Label
                                htmlFor={`${prefix}-only-empty`}
                                className="text-xs font-normal"
                            >
                                <Checkbox
                                    id={`${prefix}-only-empty`}
                                    checked={onlyEmpty}
                                    onCheckedChange={setOnlyEmpty}
                                />
                                仅填入当前尚未填单号的包裹
                            </Label>
                            <Label
                                htmlFor={`${prefix}-auto-carrier`}
                                className="text-xs font-normal"
                            >
                                <Checkbox
                                    id={`${prefix}-auto-carrier`}
                                    checked={autoDetectCarrier}
                                    onCheckedChange={setAutoDetectCarrier}
                                />
                                按单号前缀自动更新物流公司
                            </Label>
                        </div>
                        <div className="flex items-center gap-2">
                            <span className="text-xs text-muted-foreground">
                                兜底物流公司
                            </span>
                            <OptionCombobox
                                id={`${prefix}-default-carrier`}
                                size="sm"
                                options={CARRIER_OPTIONS}
                                value={defaultCarrier || null}
                                disabled={disabled}
                                placeholder="可选"
                                className="w-40"
                                onValueChange={(value) =>
                                    setDefaultCarrier(value ?? "")
                                }
                            />
                        </div>
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor={`${prefix}-input`}>粘贴单号列表</Label>
                        <Textarea
                            id={`${prefix}-input`}
                            rows={5}
                            placeholder={
                                effectiveMode === "recipient"
                                    ? "13800138000\tSF1234567890123\n张三\t中通快递\t75812345678901\n李四 13900139000 JD00123456789"
                                    : "SF1234567890123\n中通快递\t75812345678901\nJD00123456789"
                            }
                            value={rawText}
                            onChange={(event) => setRawText(event.target.value)}
                            className="num"
                            disabled={disabled}
                        />
                    </div>

                    {preview.unmatchedEntries.length > 0 ? (
                        <div className="space-y-1.5 rounded-md border bg-surface-sunken p-2.5 text-xs">
                            <p className="font-medium text-warning-soft-foreground">
                                {preview.unmatchedEntries.length} 行未能匹配：
                            </p>
                            <div className="max-h-36 space-y-1 overflow-y-auto overscroll-contain pr-1">
                                {preview.unmatchedEntries.map((entry) => (
                                    <div
                                        key={`${entry.lineNo}-${entry.rawLine}`}
                                        className="flex flex-wrap items-baseline justify-between gap-2 text-muted-foreground"
                                    >
                                        <span className="num min-w-0 truncate">
                                            第 {entry.lineNo} 行：
                                            {entry.rawLine}
                                        </span>
                                        <span className="shrink-0 text-warning-soft-foreground">
                                            {entry.reason}
                                        </span>
                                    </div>
                                ))}
                            </div>
                        </div>
                    ) : null}

                    {preview.rows.length > 0 ? (
                        <div className="space-y-2">
                            <p className="num text-xs text-muted-foreground">
                                即将填充 {preview.rows.length} 个包裹
                            </p>
                            <div className="max-h-60 overflow-auto rounded-md border">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>包裹</TableHead>
                                            <TableHead>收货人</TableHead>
                                            <TableHead>物流公司</TableHead>
                                            <TableHead>物流单号</TableHead>
                                            <TableHead>状态</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {preview.rows.map((row) => (
                                            <TableRow key={row.parcelId}>
                                                <TableCell className="num">
                                                    包裹 #{row.parcelNo}
                                                </TableCell>
                                                <TableCell>
                                                    {row.recipient}
                                                </TableCell>
                                                <TableCell>
                                                    {row.carrier || "—"}
                                                    {row.carrierGuessed ? (
                                                        <span className="ml-1 text-tiny text-muted-foreground">
                                                            (自动识别)
                                                        </span>
                                                    ) : null}
                                                </TableCell>
                                                <TableCell className="num">
                                                    {row.trackingNo}
                                                </TableCell>
                                                <TableCell>
                                                    {row.conflict ? (
                                                        <span className="text-xs text-destructive">
                                                            {row.conflict}
                                                        </span>
                                                    ) : (
                                                        <span className="text-xs text-success">
                                                            就绪
                                                        </span>
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </div>
                        </div>
                    ) : rawText.trim() &&
                      preview.unmatchedEntries.length === 0 ? (
                        <p className="text-xs text-muted-foreground">
                            当前范围内没有可匹配的包裹，请检查单号或取消勾选「仅填入尚无单号的包裹」。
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
                            disabled || preview.rows.length === 0 || hasConflict
                        }
                        onClick={() => {
                            if (
                                disabled ||
                                preview.rows.length === 0 ||
                                hasConflict
                            ) {
                                return
                            }
                            onApply(preview.nextPacking)
                            onClose()
                        }}
                    >
                        {confirmLabel}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

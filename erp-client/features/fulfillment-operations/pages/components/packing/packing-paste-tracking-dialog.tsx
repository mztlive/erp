"use client"

import { useMemo, useState } from "react"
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
import { previewBatchPasteTracking } from "../../../lib/packing-allocation"

/** 批量粘贴物流单号弹窗：支持识别常见快递前缀、预览冲突并一步撤销。 */
export function PackingPasteTrackingDialog({
    packing,
    source,
    targetDestKeys,
    parcelNumbers,
    disabled,
    onApply,
    onClose,
}: {
    packing: DeliveryPacking
    source: DeliveryAddressSnapshot
    targetDestKeys: readonly string[]
    parcelNumbers: ReadonlyMap<string, number>
    disabled?: boolean
    onApply: (next: DeliveryPacking) => void
    onClose: () => void
}) {
    const [rawText, setRawText] = useState("")
    const [onlyEmpty, setOnlyEmpty] = useState(true)
    const [autoDetectCarrier, setAutoDetectCarrier] = useState(true)
    const [defaultCarrier, setDefaultCarrier] = useState("")

    const prefix = "fulfillment-packing-paste-tracking"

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
                },
            ),
        [
            autoDetectCarrier,
            defaultCarrier,
            onlyEmpty,
            packing,
            parcelNumbers,
            rawText,
            source,
            targetDestKeys,
        ],
    )

    const hasConflict = preview.rows.some((row) => Boolean(row.conflict))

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
                        每行一个单号，或「物流公司 + 空格/制表符 +
                        单号」。未指定物流公司时将尝试按单号前缀自动识别。
                    </DialogDescription>
                </DialogHeader>
                <DialogBody className="space-y-4">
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
                                "SF1234567890123\n中通快递\t75812345678901\nJD00123456789"
                            }
                            value={rawText}
                            onChange={(event) => setRawText(event.target.value)}
                            className="num"
                            disabled={disabled}
                        />
                    </div>

                    {preview.rows.length > 0 ? (
                        <div className="space-y-2">
                            <p className="num text-xs text-muted-foreground">
                                即将填充 {preview.rows.length} 个包裹
                                {preview.unmatchedLines > 0
                                    ? `（另有 ${preview.unmatchedLines} 行超出可用包裹数，已忽略）`
                                    : ""}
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
                    ) : rawText.trim() ? (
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
                        确认填入（{preview.rows.length} 个包裹）
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

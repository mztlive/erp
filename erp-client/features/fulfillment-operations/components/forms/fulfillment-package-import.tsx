"use client"

import { useEffect, useRef, useState } from "react"
import { DownloadIcon, UploadIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import {
    createPackingWorkbook,
    PackingImportValidationError,
    readPackingWorkbook,
    type PackingImportContext,
    type PackingImportErrorItem,
    type PackingImportPreview,
} from "../../lib/packing-import"
import {
    MAX_PACKING_ITEM_LINKS,
    type DeliveryPacking,
} from "../../lib/delivery-packing"
import { downloadBlob } from "@/lib/download-blob"

type ImportProps = PackingImportContext & {
    unit: (id: string) => string
    disabled?: boolean
    size?: "sm" | "xs"
    variant?: "outline" | "ghost"
    open?: boolean
    onOpenChange?: (open: boolean) => void
    hideTrigger?: boolean
    onApply: (packing: DeliveryPacking) => void
}

export function FulfillmentPackageImport(props: ImportProps) {
    const [uncontrolledOpen, setUncontrolledOpen] = useState(false)
    const controlled = props.open !== undefined
    const open = controlled ? Boolean(props.open) : uncontrolledOpen
    const setOpen = (next: boolean) => {
        if (!controlled) setUncontrolledOpen(next)
        props.onOpenChange?.(next)
    }
    return (
        <>
            {!props.hideTrigger ? (
                <Button
                    id="fulfillment-packing-import-open"
                    type="button"
                    variant={props.variant ?? "outline"}
                    size={props.size ?? "sm"}
                    disabled={props.disabled}
                    onClick={() => setOpen(true)}
                >
                    <UploadIcon aria-hidden="true" />
                    Excel 批量覆盖包裹
                </Button>
            ) : null}
            {open && (
                <PackageImportDialog
                    {...props}
                    onClose={() => setOpen(false)}
                />
            )}
        </>
    )
}

/** 文件读取只生成预览；支持箱号分组先导入草稿与全量错误清单展示。 */
function PackageImportDialog({
    onClose,
    ...props
}: ImportProps & { onClose: () => void }) {
    const [busy, setBusy] = useState(false)
    const [error, setError] = useState("")
    const [errorItems, setErrorItems] = useState<PackingImportErrorItem[]>([])
    const [preview, setPreview] = useState<{
        result: PackingImportPreview
        snapshot: string
        filename: string
    } | null>(null)
    const generation = useRef(0)
    useEffect(
        () => () => {
            generation.current++
        },
        [],
    )
    const snapshot = JSON.stringify([
        props.operationId,
        props.source,
        props.packing,
    ])
    const stale = preview !== null && preview.snapshot !== snapshot
    const prefix = "fulfillment-packing-import"
    const message = (reason: unknown) =>
        reason instanceof Error
            ? reason.message
            : "文件处理失败，请重新下载模板后重试"
    const download = async () => {
        const request = ++generation.current
        setBusy(true)
        setError("")
        setErrorItems([])
        try {
            const blob = await createPackingWorkbook(props)
            if (request !== generation.current) return
            downloadBlob(blob, "履约包裹导入模板.xlsx", {
                linkId: `${prefix}-download-file`,
                revokeDelayMs: 1000,
            })
        } catch (reason) {
            if (request === generation.current) setError(message(reason))
        } finally {
            if (request === generation.current) setBusy(false)
        }
    }
    const read = async (file: File) => {
        const request = ++generation.current
        setBusy(true)
        setError("")
        setErrorItems([])
        setPreview(null)
        try {
            const result = await readPackingWorkbook(file, props)
            if (request === generation.current) {
                setPreview({ result, snapshot, filename: file.name })
            }
        } catch (reason) {
            if (request === generation.current) {
                if (reason instanceof PackingImportValidationError) {
                    setError(reason.message)
                    setErrorItems(reason.errors)
                } else {
                    setError(message(reason))
                }
            }
        } finally {
            if (request === generation.current) setBusy(false)
        }
    }
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) onClose()
            }}
        >
            <DialogContent
                size="xl"
                scroll="body"
                closeButtonId={`${prefix}-close`}
            >
                <DialogHeader>
                    <DialogTitle>Excel 批量覆盖包裹</DialogTitle>
                    <DialogDescription>
                        只替换 Excel
                        中出现的地址的全部包裹，其他地址保留。支持先填「包裹分组（箱号）」导入分箱方案，再回页面扫码补单号。
                    </DialogDescription>
                </DialogHeader>
                <DialogBody className="space-y-4">
                    <div className="space-y-3">
                        <Button
                            id={`${prefix}-template`}
                            type="button"
                            variant="outline"
                            disabled={busy || props.disabled}
                            onClick={() => void download()}
                        >
                            <DownloadIcon aria-hidden="true" />
                            下载当前任务模板
                        </Button>
                        <p className="text-xs text-muted-foreground">
                            修改包裹数量、包裹分组（箱号）、物流公司和单号。不需要覆盖的地址请整行删除；拆包请复制完整商品行。单号留空时将按同地址同箱号归组导入，回页面扫码补录单号。
                        </p>
                        <div className="space-y-2">
                            <Label htmlFor={`${prefix}-file`}>
                                上传填写后的 Excel
                            </Label>
                            <Input
                                id={`${prefix}-file`}
                                type="file"
                                accept=".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                                disabled={busy || props.disabled}
                                aria-describedby={`${prefix}-help`}
                                onChange={(event) => {
                                    const file = event.target.files?.[0]
                                    event.target.value = ""
                                    if (file) void read(file)
                                }}
                            />
                            <p
                                id={`${prefix}-help`}
                                className="text-xs text-muted-foreground"
                            >
                                仅支持 .xlsx，最多 5 MB、
                                {MAX_PACKING_ITEM_LINKS}{" "}
                                行包裹商品。物流单号须为文本格式。
                            </p>
                        </div>
                    </div>
                    {busy && (
                        <p
                            role="status"
                            className="text-xs text-muted-foreground"
                        >
                            正在处理 Excel…
                        </p>
                    )}
                    {error && (
                        <div className="space-y-2">
                            <p
                                role="alert"
                                className="text-body-compact text-destructive"
                            >
                                {error}
                            </p>
                            {errorItems.length > 0 ? (
                                <div className="max-h-52 overflow-auto rounded-md border border-destructive/40">
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>位置</TableHead>
                                                <TableHead>原因</TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {errorItems.map((item, idx) => (
                                                <TableRow
                                                    key={`${item.row ?? "addr"}-${idx}`}
                                                >
                                                    <TableCell className="num whitespace-nowrap">
                                                        {item.row
                                                            ? `第 ${item.row} 行 · ${item.location}`
                                                            : item.location}
                                                    </TableCell>
                                                    <TableCell className="text-destructive">
                                                        {item.message}
                                                    </TableCell>
                                                </TableRow>
                                            ))}
                                        </TableBody>
                                    </Table>
                                </div>
                            ) : null}
                        </div>
                    )}
                    {stale && (
                        <p
                            role="alert"
                            className="text-body-compact text-destructive"
                        >
                            页面上的包裹或收货安排已变化，请重新上传并核对预览。
                        </p>
                    )}
                    {preview && !stale && (
                        <div className="min-w-0 space-y-3">
                            <p role="status" className="text-body-compact">
                                {preview.filename}：将覆盖{" "}
                                {preview.result.addresses.length} 个地址，共{" "}
                                {preview.result.rows} 行包裹商品；其余{" "}
                                {props.source.destinations.length -
                                    preview.result.addresses.length}{" "}
                                个地址保留。
                                {preview.result.pendingTrackingCount > 0
                                    ? ` 其中 ${preview.result.pendingTrackingCount} 个包裹待补单号。`
                                    : ""}
                            </p>
                            <div className="max-h-[40dvh] overflow-auto rounded-md border">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>收货地址</TableHead>
                                            <TableHead>包裹变化</TableHead>
                                            <TableHead>导入包裹</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {preview.result.addresses.map(
                                            (entry) => {
                                                const destination =
                                                    props.source.destinations.find(
                                                        (row) =>
                                                            row.key ===
                                                            entry.key,
                                                    )!
                                                const parcels =
                                                    preview.result.packing.packages.filter(
                                                        (row) =>
                                                            row.destination_key ===
                                                            entry.key,
                                                    )
                                                return (
                                                    <TableRow key={entry.key}>
                                                        <TableCell className="min-w-44 align-top whitespace-normal">
                                                            <p>
                                                                {
                                                                    destination.recipient
                                                                }{" "}
                                                                ·{" "}
                                                                {
                                                                    destination.phone
                                                                }
                                                            </p>
                                                            <p className="mt-1 text-xs text-muted-foreground">
                                                                {
                                                                    destination.address
                                                                }
                                                            </p>
                                                        </TableCell>
                                                        <TableCell className="align-top whitespace-nowrap">
                                                            {entry.before} →{" "}
                                                            {entry.after}
                                                        </TableCell>
                                                        <TableCell className="min-w-52 space-y-2 align-top whitespace-normal">
                                                            {parcels.map(
                                                                (parcel) => (
                                                                    <div
                                                                        key={
                                                                            parcel.id
                                                                        }
                                                                    >
                                                                        <p className="break-all">
                                                                            {parcel.carrier ||
                                                                                "待选物流"}{" "}
                                                                            ·{" "}
                                                                            {parcel.tracking_no ||
                                                                                "待补单号"}
                                                                        </p>
                                                                        <p className="text-xs text-muted-foreground">
                                                                            {parcel.items
                                                                                .map(
                                                                                    (
                                                                                        item,
                                                                                    ) =>
                                                                                        `${props.itemName(item.delivery_line_id)} × ${item.quantity} ${props.unit(item.delivery_line_id)}`,
                                                                                )
                                                                                .join(
                                                                                    "；",
                                                                                )}
                                                                        </p>
                                                                    </div>
                                                                ),
                                                            )}
                                                        </TableCell>
                                                    </TableRow>
                                                )
                                            },
                                        )}
                                    </TableBody>
                                </Table>
                            </div>
                            <p className="text-xs text-muted-foreground">
                                确认覆盖后更新页面录入；请再补齐单号、保存草稿或确认发货。
                            </p>
                        </div>
                    )}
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
                        id={`${prefix}-apply`}
                        type="button"
                        disabled={!preview || stale || busy || props.disabled}
                        onClick={() => {
                            if (!preview || stale || busy || props.disabled) {
                                return
                            }
                            props.onApply(preview.result.packing)
                            onClose()
                        }}
                    >
                        确认覆盖包裹
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

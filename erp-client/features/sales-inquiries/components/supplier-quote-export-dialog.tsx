"use client"

import * as React from "react"
import { DownloadIcon } from "lucide-react"
import {
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import {
    BusinessFailureState,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { Alert, AlertDescription } from "@/components/ui/alert"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogHeader,
    DialogTitle,
    DialogDescription,
    DialogFooter,
} from "@/components/ui/dialog"
import {
    useDownloadSupplierQuotes,
    useSupplierQuoteSource,
} from "../hooks/use-supplier-quote-export"
import type { SupplierQuoteRequest } from "../api/supplier-quote-export"
import { selectedSupplierQuotes } from "../lib/supplier-quote-export"
import { SupplierQuoteSelection } from "./supplier-quote-selection"

export function SupplierQuoteExportButton({
    request,
    userId,
    onRefresh,
    open: controlledOpen,
    onOpenChange: controlledOnOpenChange,
    hideTrigger = false,
}: {
    request: SupplierQuoteRequest
    userId: string
    onRefresh: () => void
    open?: boolean
    onOpenChange?: (open: boolean) => void
    hideTrigger?: boolean
}) {
    const [uncontrolledOpen, setUncontrolledOpen] = React.useState(false)
    const open = controlledOpen ?? uncontrolledOpen
    const setOpen = controlledOnOpenChange ?? setUncontrolledOpen
    const [busy, setBusy] = React.useState(false)
    return (
        <>
            {!hideTrigger && (
                <Button
                    id="procurement-inquiry-export-supplier-quotes"
                    variant="ghost"
                    size="sm"
                    className={detailWorkspaceStyles.subtleButton}
                    type="button"
                    onClick={() => setOpen(true)}
                >
                    <DownloadIcon aria-hidden="true" data-icon="inline-start" />
                    生成供应商报价表
                </Button>
            )}
            <Dialog
                open={open}
                onOpenChange={(value) => {
                    if (!busy) setOpen(value)
                }}
            >
                <DialogContent
                    id="supplier-quote-export-dialog"
                    size="xl"
                    scroll="body"
                    closeButtonId="supplier-quote-export-close"
                    showCloseButton={!busy}
                >
                    <DialogHeader>
                        <DialogTitle>生成供应商报价表</DialogTitle>
                        <DialogDescription>
                            按供给关系拆分报价表，打包下载后分别发送给供应商。
                        </DialogDescription>
                    </DialogHeader>
                    {open && (
                        <SupplierQuoteExportContent
                            request={request}
                            userId={userId}
                            onRefresh={onRefresh}
                            onBusyChange={setBusy}
                            onClose={() => setOpen(false)}
                        />
                    )}
                </DialogContent>
            </Dialog>
        </>
    )
}

function SupplierQuoteExportContent({
    request,
    userId,
    onRefresh,
    onBusyChange,
    onClose,
}: {
    request: SupplierQuoteRequest
    userId: string
    onRefresh: () => void
    onBusyChange: (busy: boolean) => void
    onClose: () => void
}) {
    const query = useSupplierQuoteSource(request, userId)
    const download = useDownloadSupplierQuotes(request)
    const [excludedLines, setExcludedLines] = React.useState<string[]>([])
    const [excludedSuppliers, setExcludedSuppliers] = React.useState<string[]>(
        [],
    )
    React.useEffect(() => {
        onBusyChange(download.isPending)
        return () => onBusyChange(false)
    }, [download.isPending, onBusyChange])
    const source = query.data
    const lineIds =
        source?.lines
            .filter((line) => !excludedLines.includes(line.lineId))
            .map((line) => line.lineId) ?? []
    const supplierIds =
        source?.groups
            .filter((group) => !excludedSuppliers.includes(group.supplierId))
            .map((group) => group.supplierId) ?? []
    const groups = source
        ? selectedSupplierQuotes(source, lineIds, supplierIds)
        : []
    const covered = new Set(
        groups.flatMap((group) => group.lines.map((line) => line.lineId)),
    )
    const missing = lineIds.filter((id) => !covered.has(id)).length
    const invalid =
        source?.lines.filter(
            (line) => lineIds.includes(line.lineId) && line.issue,
        ).length ?? 0
    const disabled =
        download.isPending ||
        query.isFetching ||
        query.isError ||
        !groups.length ||
        missing > 0 ||
        invalid > 0 ||
        groups.length > 200
    const refresh = () => {
        download.reset()
        onRefresh()
        void query.refetch()
    }
    return (
        <>
            <DialogBody className="space-y-4">
                {query.isPending && (
                    <p
                        role="status"
                        className="py-8 text-xs text-muted-foreground"
                    >
                        正在读取当前商品和供给关系…
                    </p>
                )}
                {query.isError && (
                    <BusinessFailureState
                        id="supplier-quote-source-retry"
                        title="报价表资料读取失败"
                        error={query.error}
                        onRetry={refresh}
                    />
                )}
                {source && (
                    <>
                        <SupplierQuoteSelection
                            source={source}
                            lineIds={lineIds}
                            supplierIds={supplierIds}
                            disabled={download.isPending || query.isFetching}
                            onLinesChange={(ids) => {
                                download.reset()
                                setExcludedLines(
                                    source.lines
                                        .filter(
                                            (line) =>
                                                !ids.includes(line.lineId),
                                        )
                                        .map((line) => line.lineId),
                                )
                            }}
                            onSuppliersChange={(ids) => {
                                download.reset()
                                setExcludedSuppliers(
                                    source.groups
                                        .filter(
                                            (group) =>
                                                !ids.includes(group.supplierId),
                                        )
                                        .map((group) => group.supplierId),
                                )
                            }}
                        />
                        <p className="text-xs text-muted-foreground">
                            将生成{" "}
                            <span className="font-medium text-foreground">
                                {groups.length} 张报价表
                            </span>
                            ，每家均按完整需求数量询价，黄色区域供供应商填写。
                        </p>
                        {(missing > 0 ||
                            invalid > 0 ||
                            groups.length > 200) && (
                            <Alert variant="warning">
                                <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
                                    <span>
                                        {missing > 0 &&
                                            `${missing} 条所选商品没有匹配到已选供应商，请补齐供给关系、勾选供应商或取消相应商品。`}
                                        {invalid > 0 &&
                                            `${invalid} 条所选商品资料不完整，请处理商品提示或取消勾选。`}
                                        {groups.length > 200 &&
                                            "一次最多生成 200 家供应商的报价表，请减少所选供应商。"}
                                    </span>
                                    {(missing > 0 || invalid > 0) && (
                                        <Button
                                            id="supplier-quote-export-exclude-invalid"
                                            type="button"
                                            size="xs"
                                            variant="outline"
                                            disabled={
                                                download.isPending ||
                                                query.isFetching
                                            }
                                            onClick={() => {
                                                download.reset()
                                                const badIds = source.lines
                                                    .filter(
                                                        (line) =>
                                                            Boolean(
                                                                line.issue,
                                                            ) ||
                                                            !covered.has(
                                                                line.lineId,
                                                            ),
                                                    )
                                                    .map((line) => line.lineId)
                                                setExcludedLines((prev) => [
                                                    ...new Set([
                                                        ...prev,
                                                        ...badIds,
                                                    ]),
                                                ])
                                            }}
                                        >
                                            一键取消无供给/异常商品
                                        </Button>
                                    )}
                                </AlertDescription>
                            </Alert>
                        )}
                    </>
                )}
                {download.isError &&
                    !isDuplicateActiveTransferError(download.error) &&
                    !isCancelledTransferError(download.error) && (
                        <BusinessFailureState
                            id="supplier-quote-download-retry"
                            title="报价表生成失败，本次未下载"
                            error={download.error}
                            onRetry={refresh}
                            retryLabel="刷新预览"
                        />
                    )}
            </DialogBody>
            <DialogFooter className="sm:items-center">
                <Button
                    id="supplier-quote-preview-refresh"
                    type="button"
                    variant="ghost"
                    className="sm:mr-auto"
                    disabled={download.isPending || query.isFetching}
                    onClick={refresh}
                >
                    刷新预览
                </Button>
                <Button
                    id="supplier-quote-export-cancel"
                    type="button"
                    variant="outline"
                    disabled={download.isPending}
                    onClick={onClose}
                >
                    关闭
                </Button>
                <Button
                    id="supplier-quote-export-download"
                    type="button"
                    disabled={disabled}
                    onClick={() => {
                        if (source)
                            download.mutate({ source, lineIds, supplierIds })
                    }}
                >
                    {download.isPending ? "正在生成 ZIP…" : "下载 ZIP"}
                </Button>
            </DialogFooter>
        </>
    )
}

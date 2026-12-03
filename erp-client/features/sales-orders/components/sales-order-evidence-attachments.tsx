"use client"

import { useMemo, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"

import {
    DetailWorkspaceSection,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { FilePreviewDialog } from "@/components/ui/file-preview-dialog"
import { LoadingButton } from "@/components/ui/loading-button"
import { fetchSalesOrderEvidenceBlob } from "@/features/sales-orders/api/sales-order-evidence"
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
import { useSalesOrderEvidenceDownload } from "@/features/sales-orders/hooks/use-sales-order-evidence"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { fileUploadText } from "@/lib/ui-text"

/** 归档开单凭证按销售单授权预览和下载。 */
export function SalesOrderEvidenceAttachments({
    salesOrderId,
    files,
}: {
    salesOrderId: string
    files: Array<{ id: string; fileName: string }>
}) {
    const download = useSalesOrderEvidenceDownload(salesOrderId)
    const queryClient = useQueryClient()
    const [previewId, setPreviewId] = useState<string>()
    const [previewOpen, setPreviewOpen] = useState(false)
    const preview = files.find(({ id }) => id === previewId)
    const loadPreview = useMemo(
        () =>
            previewId
                ? (signal: AbortSignal) =>
                      queryClient.fetchQuery({
                          queryKey: [
                              ...salesOrderKeys.detail(salesOrderId),
                              "evidence",
                              previewId,
                          ],
                          queryFn: ({ signal: querySignal }) =>
                              fetchSalesOrderEvidenceBlob(
                                  salesOrderId,
                                  previewId,
                                  AbortSignal.any([signal, querySignal]),
                              ),
                          staleTime: 0,
                          gcTime: 0,
                          retry: false,
                      })
                : undefined,
        [previewId, queryClient, salesOrderId],
    )

    return (
        <DetailWorkspaceSection width="form" title="开单凭证">
            {files.length ? (
                <ul className="divide-y divide-border/60 border-y border-border/60">
                    {files.map((file) => {
                        const idPrefix = `sales-order-evidence-${toAutomationIdSegment(file.id)}`
                        return (
                            <li
                                key={file.id}
                                className="flex flex-wrap items-center justify-between gap-2 py-3 text-body-compact"
                            >
                                <span className="min-w-0 break-all text-foreground">
                                    {file.fileName}
                                </span>
                                <div className="flex shrink-0 items-center gap-2">
                                    <Button
                                        id={`${idPrefix}-preview`}
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        aria-label={`${fileUploadText.preview} ${file.fileName}`}
                                        aria-haspopup="dialog"
                                        className={
                                            detailWorkspaceStyles.subtleButton
                                        }
                                        onClick={() => {
                                            setPreviewId(file.id)
                                            setPreviewOpen(true)
                                        }}
                                    >
                                        {fileUploadText.preview}
                                    </Button>
                                    <LoadingButton
                                        id={`${idPrefix}-download`}
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className={
                                            detailWorkspaceStyles.subtleButton
                                        }
                                        loading={
                                            download.isPending &&
                                            download.variables?.id === file.id
                                        }
                                        disabled={download.isPending}
                                        onClick={() => download.mutate(file)}
                                    >
                                        {fileUploadText.download}
                                    </LoadingButton>
                                </div>
                            </li>
                        )
                    })}
                </ul>
            ) : (
                <p className="text-xs text-muted-foreground">
                    本单没有开单凭证。
                </p>
            )}
            {preview ? (
                <FilePreviewDialog
                    key={preview.id}
                    open={previewOpen}
                    onOpenChange={setPreviewOpen}
                    idPrefix={`sales-order-evidence-${toAutomationIdSegment(preview.id)}`}
                    name={preview.fileName}
                    loadBlob={loadPreview}
                />
            ) : null}
        </DetailWorkspaceSection>
    )
}

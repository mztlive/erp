"use client"
import { useMemo, useState } from "react"
import { DownloadIcon, EyeIcon, FileTextIcon } from "lucide-react"
import {
    UnifiedMaterialViewer,
    type MaterialFileItem,
} from "@/components/business/unified-material-viewer"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import type { FinancialFile } from "../api/business-finance-files"

function fileKey(file: FinancialFile): string {
    return `${file.document_id}:${file.file_asset_id}`
}

function isPreviewableFinancialFile(file: FinancialFile): boolean {
    const mime = file.content_type.split(";")[0]?.trim().toLowerCase() ?? ""
    if (mime === "application/pdf") return true
    if (mime.startsWith("image/") && mime !== "image/svg+xml") return true
    return /\.(?:pdf|png|jpe?g|webp)$/i.test(file.file_name)
}

export function FinancialFileList({
    files,
    idPrefix,
    onDownload,
    loadPreview,
    pendingAssetId,
    showDocumentNumber = true,
    density = "default",
}: {
    files: FinancialFile[]
    idPrefix: string
    onDownload: (file: FinancialFile) => void | Promise<void>
    /** 传入时启用受控 Blob 在线预览（PDF/图片灯箱），预览按钮固定排在下载前。 */
    loadPreview?: (file: FinancialFile, signal: AbortSignal) => Promise<Blob>
    showDocumentNumber?: boolean
    pendingAssetId?: string
    density?: "default" | "compact"
}) {
    const [previewKey, setPreviewKey] = useState<string | null>(null)
    const viewerItems = useMemo<readonly MaterialFileItem[]>(() => {
        if (!loadPreview) return []
        return files.map((file) => ({
            id: fileKey(file),
            name: file.file_name,
            mimeType: file.content_type,
            sizeBytes: file.byte_size,
            loadPreview: (signal) => loadPreview(file, signal),
            onDownload: () => Promise.resolve(onDownload(file)),
        }))
    }, [files, loadPreview, onDownload])

    return (
        <>
            <ul
                className={cn(
                    "divide-y divide-border/70",
                    density === "compact" && "rounded-md bg-muted/40 px-3",
                )}
            >
                {files.map((file) => {
                    const key = fileKey(file)
                    const segment = toAutomationIdSegment(
                        `${file.document_id}-${file.file_asset_id}`,
                    )
                    const canPreview = Boolean(
                        loadPreview && isPreviewableFinancialFile(file),
                    )
                    return (
                        <li
                            key={key}
                            className={cn(
                                "flex items-center justify-between gap-3 py-3",
                                density === "compact" && "py-1.5",
                            )}
                        >
                            {density === "compact" ? (
                                <FileTextIcon
                                    aria-hidden="true"
                                    className="size-4 shrink-0 text-muted-foreground"
                                />
                            ) : null}
                            <div className="min-w-0 flex-1">
                                <p
                                    className={
                                        showDocumentNumber
                                            ? "truncate text-body-compact"
                                            : "text-body-compact wrap-anywhere"
                                    }
                                >
                                    {file.file_name}
                                </p>
                                {showDocumentNumber ? (
                                    <p className="text-xs text-muted-foreground">
                                        {file.document_no}
                                    </p>
                                ) : null}
                            </div>
                            <div className="flex shrink-0 items-center gap-1">
                                {canPreview ? (
                                    <Button
                                        id={`${idPrefix}-${segment}-preview`}
                                        type="button"
                                        size="sm"
                                        variant={
                                            density === "compact"
                                                ? "ghost"
                                                : "outline"
                                        }
                                        aria-label={`预览 ${file.file_name}`}
                                        onClick={() => setPreviewKey(key)}
                                    >
                                        <EyeIcon data-icon="inline-start" />
                                        预览
                                    </Button>
                                ) : null}
                                <LoadingButton
                                    id={`${idPrefix}-${segment}-download`}
                                    type="button"
                                    size="sm"
                                    variant={
                                        density === "compact"
                                            ? "ghost"
                                            : "outline"
                                    }
                                    className="shrink-0"
                                    aria-label={`下载 ${file.file_name}`}
                                    loading={
                                        pendingAssetId === file.file_asset_id
                                    }
                                    disabled={
                                        pendingAssetId !== undefined &&
                                        pendingAssetId !== file.file_asset_id
                                    }
                                    onClick={() => {
                                        void Promise.resolve(
                                            onDownload(file),
                                        ).catch(() => undefined)
                                    }}
                                >
                                    <DownloadIcon data-icon="inline-start" />
                                    下载
                                </LoadingButton>
                            </div>
                        </li>
                    )
                })}
            </ul>
            {loadPreview && viewerItems.length > 0 ? (
                <UnifiedMaterialViewer
                    mode="dialog"
                    files={viewerItems}
                    activeFileId={previewKey ?? undefined}
                    onActiveFileChange={setPreviewKey}
                    open={previewKey !== null}
                    onOpenChange={(open) => {
                        if (!open) setPreviewKey(null)
                    }}
                    idPrefix={`${idPrefix}-viewer`}
                />
            ) : null}
        </>
    )
}

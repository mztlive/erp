"use client"

import * as React from "react"
import {
    EyeIcon,
    FileTextIcon,
    ImageIcon,
    Maximize2Icon,
    RefreshCwIcon,
    Trash2Icon,
    TriangleAlertIcon,
} from "lucide-react"
import {
    Attachment,
    AttachmentAction,
    AttachmentActions,
    AttachmentContent,
    AttachmentDescription,
    AttachmentGroup,
    AttachmentMedia,
    AttachmentTitle,
    AttachmentTrigger,
} from "@/components/ui/attachment"
import {
    FilePreviewDialog,
    getFilePreviewKind,
    useFilePreviewUrl,
} from "@/components/ui/file-preview-dialog"
import type { FileUploadItem } from "@/components/ui/file-upload"
import { Spinner } from "@/components/ui/spinner"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatFileSize } from "@/lib/file-selection"
import { fileUploadText } from "@/lib/ui-text"
import { cn } from "@/lib/utils"

const attachmentStates = {
    pending: "idle",
    uploading: "uploading",
    uploaded: "done",
    saved: "done",
    error: "error",
} as const

const statusText = {
    pending: fileUploadText.selected,
    uploading: fileUploadText.uploading,
    uploaded: fileUploadText.uploadedUnsaved,
    saved: fileUploadText.saved,
    error: fileUploadText.uploadFailed,
}

type Presentation = "list" | "card" | "tile"

function getItemAutomationSegments(items: readonly FileUploadItem[]) {
    const segments = items.map(
        (item) => item.automationSegment || toAutomationIdSegment(item.id),
    )
    const counts = new Map<string, number>()
    for (const segment of segments) {
        counts.set(segment, (counts.get(segment) ?? 0) + 1)
    }

    return segments.map((segment, index) => {
        if (counts.get(segment) === 1) return segment

        // 同一清洗结果使用未折叠的文件身份区分，避免操作 ID 随列表排序变化。
        const identity = Array.from(items[index].id, (character) =>
            character.codePointAt(0)?.toString(16),
        ).join("-")
        let distinct = `${segment}--${identity}`
        while (counts.has(distinct)) distinct += "-"
        return distinct
    })
}

function UploadItem({
    item,
    baseId,
    disabled,
    readOnly,
    presentation,
    previewFit,
    showPreviewStatus,
    selectAction,
    onOpenPreview,
    onItemRemove,
}: {
    item: FileUploadItem
    baseId?: string
    disabled: boolean
    readOnly: boolean
    presentation: Presentation
    previewFit: "cover" | "contain"
    showPreviewStatus: boolean
    selectAction?: React.ReactNode
    onOpenPreview: () => void
    onItemRemove: (item: FileUploadItem) => void
}) {
    const { file, name, thumbnailSrc } = item
    const kind =
        getFilePreviewKind(name, item.mimeType || file?.type) ??
        (thumbnailSrc ? "image" : undefined)
    const localThumbnail = useFilePreviewUrl(
        kind === "image" && !thumbnailSrc ? file : undefined,
    )
    const thumbnail = thumbnailSrc ?? localThumbnail
    const canPreview = Boolean(
        item.onPreview || item.loadPreview || (kind && (file || thumbnail)),
    )
    const previewLabel = item.previewLabel ?? fileUploadText.preview
    const onPreview = item.onPreview ?? onOpenPreview
    const isTile = presentation === "tile"
    const isCard = presentation === "card"
    const uploading = item.status === "uploading"
    const status = item.statusText ?? statusText[item.status]
    const size = item.size ?? file?.size
    const showStatus = showPreviewStatus || item.status === "error"
    const errorMessage = item.status === "error" ? item.errorMessage : undefined
    const tileNotice = isTile && (uploading || item.status === "error")
    const iconSize = isTile ? "icon-xs" : "icon-sm"
    const tileActionClass = isTile ? "size-5 rounded-sm shadow-xs" : undefined
    const ThumbnailIcon = kind === "image" ? ImageIcon : FileTextIcon
    const showThumbnail = kind === "image" && Boolean(thumbnail)
    const showInlineSpinner = uploading && (showThumbnail || isCard || isTile)

    return (
        <Attachment
            className={cn(
                "w-full",
                isCard &&
                    "grid min-w-0 grid-cols-[minmax(0,1fr)_auto] gap-0 overflow-hidden",
                isTile && "aspect-square min-w-0 gap-0 overflow-hidden",
            )}
            state={attachmentStates[item.status]}
            aria-label={name}
            title={isTile ? (errorMessage ?? name) : undefined}
        >
            <AttachmentMedia
                variant={showThumbnail ? "image" : "icon"}
                className={cn(
                    isCard &&
                        "col-span-full h-40 w-full flex-col gap-1 rounded-none",
                    isTile && "absolute inset-0 size-full rounded-none",
                )}
            >
                {showThumbnail ? (
                    // eslint-disable-next-line @next/next/no-img-element -- 本地文件缩略图使用 Blob URL。
                    <img
                        src={thumbnail}
                        alt=""
                        className={cn(
                            (isCard || isTile) && "absolute inset-0 h-full",
                            isCard &&
                                previewFit === "contain" &&
                                "object-contain!",
                        )}
                    />
                ) : uploading && !showInlineSpinner ? (
                    <Spinner aria-hidden="true" />
                ) : (
                    <>
                        <ThumbnailIcon
                            className={isCard ? "size-8" : undefined}
                            aria-hidden="true"
                        />
                        {isCard && kind === "pdf" ? (
                            <span className="text-xs text-muted-foreground">
                                {fileUploadText.pdfPreview}
                            </span>
                        ) : null}
                    </>
                )}
                {canPreview && (showThumbnail || isCard || isTile) ? (
                    <AttachmentTrigger
                        id={
                            baseId
                                ? `${baseId}-${isTile ? "preview" : "thumbnail"}`
                                : undefined
                        }
                        className={
                            isTile
                                ? "group/tile-preview flex items-end justify-end p-0.5"
                                : undefined
                        }
                        aria-label={`${previewLabel} ${name}`}
                        onClick={onPreview}
                    >
                        {isTile ? (
                            <span className="rounded-sm bg-card/95 p-0.5 text-foreground opacity-0 transition-opacity group-hover/tile-preview:opacity-100 group-focus-visible/tile-preview:opacity-100">
                                <Maximize2Icon
                                    className="size-3"
                                    aria-hidden="true"
                                />
                            </span>
                        ) : null}
                    </AttachmentTrigger>
                ) : null}
            </AttachmentMedia>
            {tileNotice ? (
                <span
                    className="pointer-events-none absolute start-0.5 bottom-0.5 z-10 flex size-4 items-center justify-center rounded-sm bg-card/95"
                    aria-hidden="true"
                >
                    {uploading ? (
                        <Spinner className="size-3" />
                    ) : (
                        <TriangleAlertIcon className="size-3 text-destructive" />
                    )}
                </span>
            ) : null}
            <AttachmentContent className={isTile ? "sr-only" : undefined}>
                <AttachmentTitle title={name}>{name}</AttachmentTitle>
                {(showStatus || size !== undefined || showInlineSpinner) && (
                    <AttachmentDescription
                        className="whitespace-normal"
                        aria-live="polite"
                    >
                        {showInlineSpinner && !isTile ? (
                            <Spinner
                                className="me-1 inline-block size-3"
                                aria-hidden="true"
                            />
                        ) : null}
                        {showStatus ? status : null}
                        {size !== undefined ? (
                            <>
                                {showStatus ? " · " : null}
                                <span className="num">
                                    {formatFileSize(size)}
                                </span>
                            </>
                        ) : null}
                    </AttachmentDescription>
                )}
                {errorMessage ? (
                    <AttachmentDescription
                        className="wrap-anywhere whitespace-normal"
                        role="alert"
                    >
                        {errorMessage}
                    </AttachmentDescription>
                ) : null}
            </AttachmentContent>
            <AttachmentActions
                className={cn(
                    isCard && "me-2",
                    isTile &&
                        "pointer-events-none absolute end-0.5 top-0.5 max-w-full flex-wrap justify-end gap-0.5 *:pointer-events-auto",
                    isTile &&
                        item.status !== "error" &&
                        "[@media(hover:hover)]:opacity-0 [@media(hover:hover)]:group-hover/attachment:opacity-100 [@media(hover:hover)]:group-focus-within/attachment:opacity-100",
                )}
            >
                {canPreview && !isTile ? (
                    <AttachmentAction
                        id={baseId ? `${baseId}-preview` : undefined}
                        type="button"
                        size={item.previewLabel ? "xs" : iconSize}
                        aria-label={`${previewLabel} ${name}`}
                        title={previewLabel}
                        onClick={onPreview}
                    >
                        {item.previewLabel ?? <EyeIcon aria-hidden="true" />}
                    </AttachmentAction>
                ) : null}
                {selectAction}
                {!readOnly && item.status === "error" && item.onRetry ? (
                    <AttachmentAction
                        id={baseId ? `${baseId}-retry` : undefined}
                        type="button"
                        size={iconSize}
                        className={cn(tileActionClass, isTile && "bg-card/95")}
                        disabled={disabled}
                        aria-label={`${fileUploadText.retry} ${name}`}
                        title={fileUploadText.retry}
                        onClick={item.onRetry}
                    >
                        <RefreshCwIcon aria-hidden="true" />
                    </AttachmentAction>
                ) : null}
                {!readOnly && item.onRemove ? (
                    <AttachmentAction
                        id={baseId ? `${baseId}-remove` : undefined}
                        type="button"
                        size={iconSize}
                        className={tileActionClass}
                        variant="destructive"
                        disabled={disabled}
                        aria-label={`${fileUploadText.remove} ${name}`}
                        title={fileUploadText.remove}
                        onClick={() => onItemRemove(item)}
                    >
                        <Trash2Icon aria-hidden="true" />
                    </AttachmentAction>
                ) : null}
                {item.actions}
            </AttachmentActions>
        </Attachment>
    )
}

export function FileUploadSelection({
    items,
    idPrefix,
    multiple,
    disabled,
    readOnly,
    legacySelectedFiles = false,
    presentation,
    previewFit = "contain",
    showPreviewStatus = true,
    selectAction,
    onItemRemove,
}: {
    items: readonly FileUploadItem[]
    idPrefix?: string
    multiple: boolean
    disabled: boolean
    readOnly: boolean
    legacySelectedFiles?: boolean
    presentation: Presentation
    previewFit?: "cover" | "contain"
    showPreviewStatus?: boolean
    selectAction?: React.ReactNode
    onItemRemove: (item: FileUploadItem) => void
}) {
    const [previewId, setPreviewId] = React.useState<string | null>(null)
    const [previewOpen, setPreviewOpen] = React.useState(false)
    const preview = items.find(
        (item) =>
            item.id === previewId &&
            (item.file || item.thumbnailSrc || item.loadPreview),
    )
    if (previewId !== null && !preview) {
        setPreviewId(null)
        setPreviewOpen(false)
    }
    const segments = idPrefix ? getItemAutomationSegments(items) : []

    return (
        <div className="min-w-0 space-y-1">
            {multiple && legacySelectedFiles ? (
                <p className="text-xs text-muted-foreground" role="status">
                    {fileUploadText.selected}{" "}
                    <span className="num">{items.length}</span> 个文件
                </p>
            ) : null}
            <AttachmentGroup
                className={cn(
                    "flex-col overflow-visible",
                    presentation === "tile" && "py-0",
                )}
            >
                {items.map((item, index) => {
                    const useFieldIds =
                        !multiple &&
                        items.length === 1 &&
                        (legacySelectedFiles || item.automationSegment === "")
                    const baseId =
                        idPrefix &&
                        (useFieldIds
                            ? idPrefix
                            : `${idPrefix}-${segments[index]}`)
                    return (
                        <UploadItem
                            key={item.id}
                            item={item}
                            baseId={baseId}
                            disabled={disabled}
                            readOnly={readOnly}
                            presentation={presentation}
                            previewFit={previewFit}
                            showPreviewStatus={showPreviewStatus}
                            selectAction={selectAction}
                            onItemRemove={onItemRemove}
                            onOpenPreview={() => {
                                setPreviewId(item.id)
                                setPreviewOpen(true)
                            }}
                        />
                    )
                })}
            </AttachmentGroup>
            {preview ? (
                <FilePreviewDialog
                    key={preview.id}
                    open={previewOpen}
                    onOpenChange={setPreviewOpen}
                    name={preview.name}
                    description={
                        preview.errorMessage ??
                        preview.statusText ??
                        statusText[preview.status]
                    }
                    mimeType={preview.mimeType}
                    file={preview.file}
                    src={preview.thumbnailSrc}
                    loadBlob={preview.loadPreview}
                    idPrefix={idPrefix}
                />
            ) : null}
        </div>
    )
}

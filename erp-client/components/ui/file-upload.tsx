"use client"

import * as React from "react"
import { FileUpIcon, RefreshCwIcon, UploadCloudIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { FileUploadSelection } from "@/components/ui/file-upload-selection"
import { useClipboardFilePaste } from "@/components/ui/use-clipboard-file-paste"
import { cn } from "@/lib/utils"
import { fileSelectionError, selectedFileKey } from "@/lib/file-selection"
import { fileUploadText } from "@/lib/ui-text"

export type FileUploadItemStatus =
    | "pending"
    | "uploading"
    | "uploaded"
    | "saved"
    | "error"

export type FileUploadItem = Readonly<{
    id: string
    name: string
    size?: number
    mimeType?: string
    status: FileUploadItemStatus
    statusText?: string
    errorMessage?: string
    file?: File
    thumbnailSrc?: string
    onPreview?: () => void
    loadPreview?: (signal: AbortSignal) => Promise<Blob>
    onRetry?: () => void
    onRemove?: () => void
    previewLabel?: string
    /** 单文件字段可传空字符串，沿用字段级操作 ID。 */
    automationSegment?: string
    /** 领域操作由调用方控制可用状态。 */
    actions?: React.ReactNode
}>

type FileUploadPresentation = "list" | "card" | "tile"

/** 仅把浏览器可直接访问的字符串识别为图片预览源。 */
function imagePreviewSource(value?: string | null): string | undefined {
    const source = value?.trim()
    if (!source) return undefined
    return /^(https?:\/\/|\/|blob:|data:image\/)/i.test(source)
        ? source
        : undefined
}

function FileUpload({
    onFilesSelected,
    accept,
    multiple = true,
    disabled = false,
    label = fileUploadText.upload,
    description = fileUploadText.hint,
    density = "default",
    previewFit,
    showPreviewStatus = true,
    idPrefix,
    name,
    inputId,
    selectId,
    selectLabel,
    items,
    presentation,
    allowPaste = false,
    respectWorkspaceFrame = false,
    selectedFiles,
    onFileRemove,
    fileKey = selectedFileKey,
    maxFileSize,
    validateFiles,
    readOnly = false,
    className,
    controlClassName,
    showTileLabel = false,
    selectedDescription = fileUploadText.selected,
    "aria-describedby": ariaDescribedby,
    "aria-invalid": ariaInvalid,
}: {
    onFilesSelected: (files: File[]) => void
    accept?: string
    multiple?: boolean
    disabled?: boolean
    label?: React.ReactNode
    description?: React.ReactNode
    density?: "default" | "compact" | "tile" | "hero" | "button"
    previewFit?: "cover" | "contain"
    /** 是否显示预览状态文案（已上传、已保存等）。 */
    showPreviewStatus?: boolean
    idPrefix?: string
    /** 透传给可见上传/更换按钮，支持服务端字段错误自动聚焦。 */
    name?: string
    /** 迁移旧入口时保留原生 input 和触发按钮的自动化 ID。 */
    inputId?: string
    selectId?: string
    selectLabel?: string
    /** 条目由调用方维护，传入后优先使用。 */
    items?: readonly FileUploadItem[]
    presentation?: FileUploadPresentation
    allowPaste?: boolean
    respectWorkspaceFrame?: boolean
    /** 受控的待提交文件列表；不代表服务端已上传。 */
    selectedFiles?: readonly File[]
    onFileRemove?: (file: File) => void
    fileKey?: (file: File) => string
    maxFileSize?: number
    validateFiles?: (files: readonly File[]) => string | null | undefined
    /** 仅展示文件，禁止新增、替换、移除和重试上传。 */
    readOnly?: boolean
    className?: string
    /** 只约束上传框尺寸；错误与预览操作保留在框外。 */
    controlClassName?: string
    /** 大尺寸图片入口显示动作和说明，小缩略图入口保持紧凑。 */
    showTileLabel?: boolean
    /** 本地文件下一步的业务动作，由保存或导入入口提供。 */
    selectedDescription?: string
    "aria-describedby"?: string
    "aria-invalid"?: boolean | string
}) {
    const inputRef = React.useRef<HTMLInputElement>(null)
    const [dragging, setDragging] = React.useState(false)
    const [selectionError, setSelectionError] = React.useState<string | null>(
        null,
    )
    const errorId = idPrefix ? `${idPrefix}-selection-error` : undefined
    const descriptionId = idPrefix
        ? `${idPrefix}-upload-description`
        : undefined
    const visibleDescription =
        (items?.length ?? selectedFiles?.length) &&
        description === fileUploadText.hint
            ? undefined
            : description
    const describedBy =
        [
            ariaDescribedby,
            visibleDescription ? descriptionId : undefined,
            selectionError ? errorId : undefined,
        ]
            .filter(Boolean)
            .join(" ") || undefined
    const selectFiles = (files: FileList | null) => {
        if (
            disabled ||
            readOnly ||
            inputRef.current?.matches(":disabled") ||
            !files?.length
        )
            return
        const selectedFiles = Array.from(files)
        const error =
            fileSelectionError(selectedFiles, {
                accept,
                multiple,
                maxFileSize,
            }) || validateFiles?.(selectedFiles)
        setSelectionError(
            error
                ? `${error}${multiple && selectedFiles.length > 1 ? ` ${fileUploadText.batchRejected}` : ""}`
                : null,
        )
        if (error) return
        onFilesSelected(selectedFiles)
    }

    useClipboardFilePaste({
        enabled: allowPaste && !disabled && !readOnly,
        respectWorkspaceFrame,
        inputRef,
        onFiles: selectFiles,
    })

    const selection: readonly FileUploadItem[] =
        items ??
        selectedFiles?.map((file) => ({
            id: fileKey(file),
            name: file.name,
            size: file.size,
            mimeType: file.type,
            file,
            status: "pending",
            statusText: selectedDescription,
            onRemove: onFileRemove ? () => onFileRemove(file) : undefined,
        })) ??
        []
    const hasSelection = selection.length > 0
    const selectionPresentation =
        selection.length > 1 ? "list" : (presentation ?? "list")
    const shapedSelection = hasSelection && selectionPresentation !== "list"
    const effectiveDensity = hasSelection
        ? "button"
        : presentation === "tile"
          ? "tile"
          : density
    const resolvedSelectId =
        selectId ?? (idPrefix ? `${idPrefix}-select` : undefined)
    const invalid =
        Boolean(selectionError) ||
        ariaInvalid === true ||
        ariaInvalid === "true"
    const actionLabel =
        selectLabel ??
        (hasSelection
            ? multiple
                ? fileUploadText.add
                : fileUploadText.replace
            : fileUploadText.select)
    const selectAction =
        shapedSelection && !readOnly ? (
            <Button
                id={resolvedSelectId}
                name={name}
                type="button"
                variant={
                    selectionPresentation === "tile" ? "secondary" : "ghost"
                }
                size={selectionPresentation === "tile" ? "icon-xs" : "sm"}
                disabled={disabled}
                className={
                    selectionPresentation === "tile" ? "size-5 p-0" : undefined
                }
                title={actionLabel}
                aria-label={actionLabel}
                aria-describedby={describedBy}
                aria-invalid={invalid}
                onClick={() => inputRef.current?.click()}
            >
                <RefreshCwIcon
                    data-icon={
                        selectionPresentation === "tile"
                            ? undefined
                            : "inline-start"
                    }
                    aria-hidden="true"
                />
                {selectionPresentation === "tile" ? null : actionLabel}
            </Button>
        ) : null

    return (
        <div
            id={idPrefix ? `${idPrefix}-dropzone` : undefined}
            data-slot="file-upload"
            data-dragging={dragging || undefined}
            className={cn(
                "min-w-0 space-y-2",
                hasSelection &&
                    "rounded-lg data-dragging:bg-accent data-dragging:ring-3 data-dragging:ring-ring",
                className,
            )}
            onDragEnter={(event) => {
                if (!event.currentTarget.contains(event.target as Node)) return
                event.preventDefault()
                if (
                    !disabled &&
                    !readOnly &&
                    !inputRef.current?.matches(":disabled") &&
                    event.dataTransfer.types.includes("Files")
                )
                    setDragging(true)
            }}
            onDragOver={(event) => {
                if (event.currentTarget.contains(event.target as Node)) {
                    event.preventDefault()
                }
            }}
            onDragLeave={(event) => {
                if (
                    !event.currentTarget.contains(
                        event.relatedTarget as Node | null,
                    )
                ) {
                    setDragging(false)
                }
            }}
            onDrop={(event) => {
                if (!event.currentTarget.contains(event.target as Node)) return
                event.preventDefault()
                setDragging(false)
                selectFiles(event.dataTransfer.files)
            }}
        >
            <input
                id={inputId ?? (idPrefix ? `${idPrefix}-input` : undefined)}
                ref={inputRef}
                hidden
                type="file"
                accept={accept}
                multiple={multiple}
                disabled={disabled || readOnly}
                aria-describedby={describedBy}
                aria-invalid={invalid}
                onChange={(event) => {
                    selectFiles(event.target.files)
                    event.target.value = ""
                }}
                aria-label={typeof label === "string" ? label : "选择上传文件"}
            />
            {shapedSelection && visibleDescription ? (
                <span id={descriptionId} className="sr-only">
                    {visibleDescription}
                </span>
            ) : null}
            {hasSelection ? (
                <FileUploadSelection
                    items={selection}
                    idPrefix={idPrefix}
                    multiple={multiple}
                    disabled={disabled}
                    readOnly={readOnly}
                    legacySelectedFiles={items === undefined}
                    presentation={selectionPresentation}
                    previewFit={
                        previewFit ??
                        (selectionPresentation === "tile" ? "cover" : "contain")
                    }
                    showPreviewStatus={showPreviewStatus}
                    selectAction={selectAction}
                    onItemRemove={(item) => {
                        setSelectionError(null)
                        item.onRemove?.()
                    }}
                />
            ) : null}
            {!shapedSelection && !readOnly ? (
                <div
                    data-dragging={dragging || undefined}
                    className={cn(
                        "relative flex min-w-0 items-center justify-center rounded-lg border border-dashed bg-surface-sunken transition-colors data-dragging:border-primary data-dragging:bg-accent data-dragging:ring-3 data-dragging:ring-ring",
                        effectiveDensity === "hero"
                            ? "min-h-64 flex-col gap-5 px-5 py-10 text-center sm:min-h-72 lg:min-h-90"
                            : effectiveDensity === "button"
                              ? "flex-row flex-wrap justify-start gap-3 border-0 bg-transparent p-0 text-left"
                              : effectiveDensity === "tile"
                                ? "aspect-square w-full flex-col gap-2 p-2 text-center"
                                : effectiveDensity === "compact"
                                  ? "flex-row gap-2 p-2 text-left"
                                  : "flex-col gap-3 p-6 text-center",
                        effectiveDensity !== "button" &&
                            "has-[button:enabled:hover]:border-primary/55 has-[button:enabled:hover]:bg-accent has-[button:focus-visible]:border-primary has-[button:focus-visible]:ring-3 has-[button:focus-visible]:ring-ring",
                        disabled && "cursor-not-allowed opacity-50",
                        controlClassName,
                    )}
                >
                    {effectiveDensity !== "tile" &&
                    effectiveDensity !== "button" ? (
                        <div
                            className={cn(
                                "flex shrink-0 items-center justify-center bg-muted text-foreground",
                                effectiveDensity === "compact"
                                    ? "size-8 rounded-lg"
                                    : "size-10 rounded-xl",
                            )}
                        >
                            <UploadCloudIcon
                                className={
                                    effectiveDensity === "compact"
                                        ? "size-4"
                                        : "size-5"
                                }
                                aria-hidden="true"
                            />
                        </div>
                    ) : null}
                    <div
                        className={cn(
                            effectiveDensity === "compact" && "min-w-0 flex-1",
                            effectiveDensity === "tile" &&
                                "min-w-0 leading-none",
                        )}
                    >
                        <div
                            className={cn(
                                "font-medium text-foreground",
                                effectiveDensity === "hero" &&
                                    "text-section-title font-semibold tracking-tight",
                                (effectiveDensity === "tile" &&
                                    !showTileLabel) ||
                                    effectiveDensity === "button"
                                    ? "sr-only"
                                    : effectiveDensity === "compact"
                                      ? "text-xs"
                                      : effectiveDensity === "hero"
                                        ? undefined
                                        : "text-body-compact",
                            )}
                        >
                            {label}
                        </div>
                        <div
                            id={descriptionId}
                            className={cn(
                                "text-xs text-muted-foreground",
                                effectiveDensity === "tile" && !showTileLabel
                                    ? "sr-only"
                                    : effectiveDensity === "compact"
                                      ? "break-words"
                                      : "mt-1",
                            )}
                        >
                            {visibleDescription}
                        </div>
                    </div>
                    <Button
                        id={resolvedSelectId}
                        name={name}
                        type="button"
                        variant={
                            effectiveDensity === "hero"
                                ? "default"
                                : effectiveDensity === "button"
                                  ? "ghost"
                                  : "outline"
                        }
                        // 扩展原生按钮的命中区域，保留键盘与 fieldset 禁用语义。
                        // 不使用按压位移，避免按钮成为伪元素的定位容器。
                        className={cn(
                            effectiveDensity === "button"
                                ? "order-first"
                                : "static cursor-pointer after:absolute after:inset-0 after:rounded-lg active:not-aria-[haspopup]:translate-none",
                        )}
                        size={
                            effectiveDensity === "hero"
                                ? "lg"
                                : effectiveDensity === "tile" && !showTileLabel
                                  ? "icon-sm"
                                  : effectiveDensity === "compact"
                                    ? "xs"
                                    : "sm"
                        }
                        disabled={disabled || readOnly}
                        aria-describedby={describedBy}
                        aria-invalid={invalid}
                        aria-label={
                            effectiveDensity === "tile"
                                ? `选择${typeof label === "string" ? label : "上传文件"}`
                                : undefined
                        }
                        onClick={() => inputRef.current?.click()}
                    >
                        <FileUpIcon
                            data-icon={
                                effectiveDensity === "tile"
                                    ? undefined
                                    : "inline-start"
                            }
                            aria-hidden="true"
                        />
                        {effectiveDensity === "tile" && !showTileLabel ? (
                            <span className="sr-only">选择文件</span>
                        ) : (
                            actionLabel
                        )}
                    </Button>
                </div>
            ) : null}

            {readOnly && !hasSelection ? (
                <p className="text-body-compact text-muted-foreground">
                    {fileUploadText.empty}
                </p>
            ) : null}

            {selectionError ? (
                <p
                    id={errorId}
                    role="alert"
                    className="text-xs text-destructive"
                >
                    {selectionError}
                </p>
            ) : null}
        </div>
    )
}

export { FileUpload, imagePreviewSource }

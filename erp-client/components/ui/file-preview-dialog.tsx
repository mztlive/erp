"use client"

import {
    useEffect,
    useMemo,
    useState,
    type KeyboardEventHandler,
    type ReactNode,
} from "react"
import { MinusIcon, PlusIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { PdfDocumentCanvas } from "@/components/ui/pdf-document-canvas"
import { Spinner } from "@/components/ui/spinner"
import { fileUploadText } from "@/lib/ui-text"

export type FilePreviewDialogProps = Readonly<{
    open: boolean
    onOpenChange: (open: boolean) => void
    name: string
    description?: ReactNode
    mimeType?: string
    file?: File | null
    blob?: Blob | null
    src?: string
    loadBlob?: (signal: AbortSignal) => Promise<Blob>
    onDownload?: () => void
    idPrefix?: string
    closeButtonId?: string
    children?: ReactNode
    footer?: ReactNode
    onKeyDown?: KeyboardEventHandler<HTMLDivElement>
}>

export function getFilePreviewKind(name: string, mimeType?: string) {
    const mime = mimeType?.toLowerCase().split(";")[0]?.trim()
    if (mime === "application/pdf") return "pdf"
    if (mime?.startsWith("image/")) return "image"
    if (mime && mime !== "application/octet-stream") return undefined
    if (/\.pdf$/i.test(name)) return "pdf"
    if (/\.(avif|bmp|gif|jpe?g|png|svg|webp)$/i.test(name)) return "image"
    return undefined
}

export function useFilePreviewUrl(blob?: Blob | null) {
    const [source, setSource] = useState<{ blob: Blob; url: string }>()

    useEffect(() => {
        if (!blob) {
            setSource(undefined)
            return
        }
        const url = URL.createObjectURL(blob)
        setSource({ blob, url })
        return () => URL.revokeObjectURL(url)
    }, [blob])

    return source?.blob === blob ? source?.url : undefined
}

type PreviewLoadResult = Readonly<{
    loadBlob?: FilePreviewDialogProps["loadBlob"]
    pdfSrc?: string
    attempt: number
    blob?: Blob
    failed?: boolean
}>

function PreviewContents({
    name,
    mimeType,
    file,
    blob,
    src,
    loadBlob,
    onDownload,
    idPrefix,
}: Omit<
    FilePreviewDialogProps,
    "open" | "onOpenChange" | "closeButtonId" | "description"
>) {
    const [attempt, setAttempt] = useState(0)
    const [result, setResult] = useState<PreviewLoadResult>()
    const [failedImageUrl, setFailedImageUrl] = useState<string>()
    const [scale, setScale] = useState(1)

    const localBlob = file ?? blob
    const expectedKind =
        getFilePreviewKind(name, mimeType) ??
        getFilePreviewKind(src?.split(/[?#]/)[0] ?? "", mimeType)
    const pdfSrc = expectedKind === "pdf" ? src : undefined
    const needsLoad = !localBlob && Boolean(loadBlob || pdfSrc)
    const currentResult =
        result?.loadBlob === loadBlob &&
        result?.pdfSrc === pdfSrc &&
        result?.attempt === attempt
            ? result
            : undefined
    const previewBlob = localBlob ?? currentResult?.blob
    const blobMimeType = previewBlob?.type
    const kind =
        blobMimeType && blobMimeType !== "application/octet-stream"
            ? getFilePreviewKind(name, blobMimeType)
            : expectedKind
    const objectUrlBlob = useMemo(() => {
        // Pin the media type for the URL opened in a separate browsing context.
        if (kind === "pdf" && previewBlob?.type !== "application/pdf") {
            return previewBlob?.slice(0, previewBlob.size, "application/pdf")
        }
        return kind ? previewBlob : undefined
    }, [kind, previewBlob])
    const objectUrl = useFilePreviewUrl(objectUrlBlob)
    const imageUrl = needsLoad || localBlob ? objectUrl : src
    const loading =
        (needsLoad && !currentResult) ||
        (kind === "image" && Boolean(previewBlob) && !imageUrl)
    const failed =
        (needsLoad && currentResult?.failed) ||
        Boolean(imageUrl && failedImageUrl === imageUrl)
    const previewId = idPrefix ? `${idPrefix}-preview` : undefined

    useEffect(() => {
        if (!needsLoad) return
        const controller = new AbortController()
        const { signal } = controller

        void (async () => {
            // 等待试运行的 effect 清理，避免下一次预览共用已取消的请求。
            await Promise.resolve()
            if (signal.aborted) return
            if (loadBlob) return loadBlob(signal)
            if (!pdfSrc) return
            const response = await fetch(pdfSrc, { signal })
            if (!response.ok) throw new Error(fileUploadText.previewFailed)
            return response.blob()
        })().then(
            (blob) => {
                if (signal.aborted) return
                setResult({ loadBlob, pdfSrc, attempt, blob })
            },
            () => {
                if (signal.aborted) return
                setResult({ loadBlob, pdfSrc, attempt, failed: true })
            },
        )

        return () => controller.abort()
    }, [attempt, loadBlob, needsLoad, pdfSrc])

    return (
        <DialogBody className="space-y-3">
            {(previewBlob && kind === "pdf") || onDownload ? (
                <div className="flex flex-wrap items-center gap-2">
                    {previewBlob && kind === "pdf" ? (
                        <>
                            <Button
                                id={previewId && `${previewId}-zoom-out`}
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label={fileUploadText.zoomOut}
                                title={fileUploadText.zoomOut}
                                disabled={scale <= 0.5}
                                onClick={() => setScale(scale - 0.25)}
                            >
                                <MinusIcon aria-hidden="true" />
                            </Button>
                            <span className="num" aria-live="polite">
                                {scale * 100}%
                            </span>
                            <Button
                                id={previewId && `${previewId}-zoom-in`}
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label={fileUploadText.zoomIn}
                                title={fileUploadText.zoomIn}
                                disabled={scale >= 2}
                                onClick={() => setScale(scale + 0.25)}
                            >
                                <PlusIcon aria-hidden="true" />
                            </Button>
                            {objectUrl ? (
                                <a
                                    id={previewId && `${previewId}-open`}
                                    href={objectUrl}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="text-primary underline underline-offset-2"
                                >
                                    {fileUploadText.openInNewWindow}
                                </a>
                            ) : null}
                        </>
                    ) : null}
                    {onDownload ? (
                        <Button
                            id={previewId && `${previewId}-download`}
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={onDownload}
                        >
                            {fileUploadText.download}
                        </Button>
                    ) : null}
                </div>
            ) : null}
            {loading ? (
                <p
                    role="status"
                    className="flex min-h-24 items-center justify-center gap-2 text-muted-foreground"
                >
                    <Spinner aria-hidden="true" />
                    {fileUploadText.previewLoading}
                </p>
            ) : failed ? (
                <div className="flex flex-wrap items-center gap-3 py-4">
                    <p role="alert" className="text-destructive">
                        {fileUploadText.previewFailed}
                    </p>
                    {needsLoad ? (
                        <Button
                            id={previewId && `${previewId}-retry`}
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() => {
                                setFailedImageUrl(undefined)
                                setAttempt(attempt + 1)
                            }}
                        >
                            {fileUploadText.retry}
                        </Button>
                    ) : null}
                </div>
            ) : previewBlob && kind === "pdf" ? (
                <PdfDocumentCanvas
                    idPrefix={previewId}
                    blob={previewBlob}
                    scale={scale}
                    className="h-[65dvh]"
                    canvasContainerClassName="justify-center-safe"
                />
            ) : imageUrl && (kind === "image" || !previewBlob) ? (
                <div className="flex justify-center overflow-hidden rounded-lg bg-surface-sunken">
                    {/* eslint-disable-next-line @next/next/no-img-element -- 预览浏览器临时文件和调用方给定的图片地址。 */}
                    <img
                        key={imageUrl}
                        src={imageUrl}
                        alt={name}
                        className="max-h-[75dvh] max-w-full object-contain"
                        onError={() => setFailedImageUrl(imageUrl)}
                    />
                </div>
            ) : (
                <p className="py-4 text-muted-foreground">
                    {fileUploadText.previewUnsupported}
                </p>
            )}
        </DialogBody>
    )
}

export function FilePreviewDialog({
    open,
    onOpenChange,
    description,
    closeButtonId,
    children,
    footer,
    onKeyDown,
    ...contents
}: FilePreviewDialogProps) {
    const { idPrefix, name, mimeType, file, blob } = contents
    const kind = getFilePreviewKind(name, file?.type || blob?.type || mimeType)

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                size={kind === "pdf" ? "2xl" : "xl"}
                scroll="body"
                closeButtonId={
                    closeButtonId ?? (idPrefix && `${idPrefix}-preview-close`)
                }
                onKeyDown={onKeyDown}
            >
                <DialogHeader>
                    <DialogTitle className="break-all">{name}</DialogTitle>
                    {description ? (
                        <DialogDescription>{description}</DialogDescription>
                    ) : null}
                </DialogHeader>
                {open &&
                    (children ? (
                        <DialogBody>{children}</DialogBody>
                    ) : (
                        <PreviewContents {...contents} />
                    ))}
                {footer ? <DialogFooter>{footer}</DialogFooter> : null}
            </DialogContent>
        </Dialog>
    )
}

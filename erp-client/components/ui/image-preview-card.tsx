"use client"

import { useState } from "react"
import { ImageIcon, Maximize2Icon } from "lucide-react"

import {
    FilePreviewDialog,
    useFilePreviewUrl,
} from "@/components/ui/file-preview-dialog"
import { Spinner } from "@/components/ui/spinner"
import { fileUploadText } from "@/lib/ui-text"
import { cn } from "@/lib/utils"

export function ImagePreviewCard({
    name,
    src,
    blob,
    loading = false,
    error,
    idPrefix,
    className,
}: Readonly<{
    name: string
    src?: string | null
    blob?: Blob | null
    loading?: boolean
    error?: string | null
    idPrefix?: string
    className?: string
}>) {
    const [activeUrl, setActiveUrl] = useState<string>()
    const [failedUrl, setFailedUrl] = useState<string>()
    const url = useFilePreviewUrl(blob) ?? src ?? undefined
    const message =
        error ??
        (url && url === failedUrl ? fileUploadText.previewFailed : undefined)
    const previewable = url && !message

    return (
        <div
            data-slot="image-preview-card"
            className={cn(
                "overflow-hidden rounded-lg border border-border bg-surface-sunken",
                className,
            )}
        >
            {previewable ? (
                <button
                    id={idPrefix && `${idPrefix}-preview`}
                    type="button"
                    aria-label={`${fileUploadText.preview} ${name}`}
                    className="group relative flex min-h-24 w-full cursor-zoom-in items-center justify-center outline-none focus-visible:ring-3 focus-visible:ring-ring focus-visible:ring-inset"
                    onClick={() => setActiveUrl(url)}
                >
                    {/* eslint-disable-next-line @next/next/no-img-element -- 预览可能来自调用方提供的临时 Blob。 */}
                    <img
                        key={url}
                        src={url}
                        alt=""
                        className="absolute inset-0 size-full object-contain p-2"
                        onError={() => {
                            setFailedUrl(url)
                            setActiveUrl(undefined)
                        }}
                    />
                    <span className="absolute inset-0 flex items-center justify-center bg-overlay text-primary-foreground opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">
                        <Maximize2Icon className="size-4" aria-hidden="true" />
                    </span>
                </button>
            ) : (
                <div className="flex min-h-24 flex-col items-center justify-center gap-1 p-2 text-center text-xs text-muted-foreground">
                    {message ? (
                        <p role="alert" className="text-destructive">
                            {message}
                        </p>
                    ) : loading ? (
                        <p role="status" className="flex items-center gap-2">
                            <Spinner aria-hidden="true" />
                            {fileUploadText.previewLoading}
                        </p>
                    ) : (
                        <>
                            <ImageIcon className="size-5" aria-hidden="true" />
                            <span className="line-clamp-2 break-all">
                                {name}
                            </span>
                        </>
                    )}
                </div>
            )}
            {previewable ? (
                <FilePreviewDialog
                    open={activeUrl === url}
                    onOpenChange={(open) =>
                        setActiveUrl(open ? url : undefined)
                    }
                    name={name}
                    mimeType="image/*"
                    src={url}
                    idPrefix={idPrefix}
                />
            ) : null}
        </div>
    )
}

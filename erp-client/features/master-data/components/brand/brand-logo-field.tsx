"use client"

import { MediaSingleField } from "@/features/master-data/components/shared/action-dialog-shared"
import { fileUploadText } from "@/lib/ui-text"

export function BrandLogoField({
    id,
    value,
    previewUrl,
    disabled,
    onChange,
    onFilesSelected,
}: {
    id: string
    value: string
    previewUrl: string
    disabled: boolean
    onChange: (value: string) => void
    onFilesSelected: (files: File[]) => void
}) {
    return (
        <MediaSingleField
            id={id}
            label="品牌 Logo（选填）"
            uploadLabel="上传品牌 Logo"
            hint="建议使用 1:1 方形图片，支持 JPG、PNG、WebP"
            selectedHint={fileUploadText.pendingSave}
            value={value}
            previewUrl={previewUrl}
            disabled={disabled}
            onChange={onChange}
            onFilesSelected={onFilesSelected}
        />
    )
}

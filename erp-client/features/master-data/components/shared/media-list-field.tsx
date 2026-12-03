"use client"

import { useMemo } from "react"

import { FileUpload, type FileUploadItem } from "@/components/ui/file-upload"
import { Label } from "@/components/ui/label"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { useFileAssetPreview } from "@/features/file-assets/hooks/use-file-asset-preview"
import { masterDataCopy } from "@/features/master-data/lib/copy"
import {
    joinMediaList,
    parseMediaList,
} from "@/features/master-data/lib/resource-fields"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { fileNameConflictError, selectedFileKey } from "@/lib/file-selection"
import { hasPermission } from "@/lib/permissions"
import { fileUploadText } from "@/lib/ui-text"

export function MediaListField({
    idPrefix,
    label,
    hint,
    value,
    onChange,
    accept = "image/jpeg,image/png,image/webp",
    urlByFileName,
    assetIdByFileName,
    pendingFiles,
    disabled = false,
    existingFileNames,
    compact = false,
}: {
    idPrefix?: string
    label: string
    hint?: string
    value: string
    onChange: (next: string) => void
    accept?: string
    urlByFileName?: Readonly<Record<string, string>>
    assetIdByFileName?: Readonly<Record<string, string>>
    /** 编辑器按文件名暂存原件，保存时与供应商资料一并提交。 */
    pendingFiles: Map<string, File>
    /** 禁止新增和移除文件；已登记文件仍可查看。 */
    disabled?: boolean
    existingFileNames?: readonly string[]
    compact?: boolean
}) {
    const basePrefix =
        idPrefix ?? `master-data-media-${toAutomationIdSegment(label)}`
    const account = useAccountProfileQuery()
    const canPreviewAsset =
        account.isSuccess &&
        hasPermission(account.data.permissions, "file_asset:preview")
    const loadAssetPreview = useFileAssetPreview()
    const previewLoaders = useMemo(
        () =>
            new Map(
                canPreviewAsset
                    ? Object.entries(assetIdByFileName ?? {}).flatMap(
                          ([name, rawId]) => {
                              const assetId = rawId.trim()
                              return assetId
                                  ? [
                                        [
                                            name,
                                            (signal: AbortSignal) =>
                                                loadAssetPreview(
                                                    assetId,
                                                    signal,
                                                ),
                                        ] as const,
                                    ]
                                  : []
                          },
                      )
                    : [],
            ),
        [assetIdByFileName, canPreviewAsset, loadAssetPreview],
    )
    const names = parseMediaList(value)
    const usedSegments = new Set<string>()
    const items = names.map((name, index): FileUploadItem => {
        const assetId = assetIdByFileName?.[name]?.trim()
        const url = urlByFileName?.[name]?.trim()
        const file = !assetId && !url ? pendingFiles.get(name) : undefined
        const id = assetId
            ? `asset-${assetId}`
            : file
              ? selectedFileKey(file)
              : encodeURIComponent(name)
        const baseSegment = `item-${toAutomationIdSegment(id)}`
        let segment = baseSegment
        let occurrence = 1
        while (usedSegments.has(segment)) {
            occurrence += 1
            segment = `${baseSegment}-copy-${occurrence}`
        }
        usedSegments.add(segment)
        return {
            id: segment,
            automationSegment: segment,
            name,
            file,
            thumbnailSrc: url || undefined,
            loadPreview: url ? undefined : previewLoaders.get(name),
            status: file ? "pending" : "saved",
            statusText: file ? fileUploadText.pendingSave : undefined,
            onRemove: () => {
                const next = names.filter((_, position) => position !== index)
                if (!next.includes(name)) pendingFiles.delete(name)
                onChange(joinMediaList(next))
            },
        }
    })
    const selectId = `${basePrefix}-upload-select`

    return (
        <div className="space-y-2">
            <div className="flex items-center justify-between gap-2">
                <Label
                    htmlFor={disabled ? undefined : selectId}
                    className="font-medium"
                >
                    {label}
                </Label>
                {!compact ? (
                    <span className="text-xs text-muted-foreground">
                        {masterDataCopy.mediaCount(names.length)}
                        {hint ? ` · ${hint}` : null}
                    </span>
                ) : null}
            </div>
            {!compact && names.length === 0 && !disabled ? (
                <p className="text-xs text-muted-foreground">
                    {masterDataCopy.mediaEmpty}（
                    {masterDataCopy.mediaAllowEmpty}）
                </p>
            ) : null}
            <FileUpload
                idPrefix={basePrefix}
                inputId={`${basePrefix}-upload-input`}
                selectId={selectId}
                items={items}
                accept={accept}
                multiple
                readOnly={disabled}
                disabled={disabled}
                label={`添加${label}`}
                description={compact ? null : masterDataCopy.mediaUploadHint}
                selectLabel={
                    compact && names.length === 0
                        ? fileUploadText.upload
                        : undefined
                }
                validateFiles={(files) => {
                    const invalid = files.find(
                        (file) =>
                            file.name.includes(",") ||
                            file.name !== file.name.trim(),
                    )
                    if (invalid) {
                        return `「${invalid.name}」含逗号或首尾空格，请重命名后重新添加。`
                    }
                    return fileNameConflictError(
                        files,
                        existingFileNames ?? names,
                    )
                }}
                onFilesSelected={(files) => {
                    for (const file of files) pendingFiles.set(file.name, file)
                    onChange(
                        joinMediaList([
                            ...names,
                            ...files.map(({ name }) => name),
                        ]),
                    )
                }}
                density={compact ? "button" : "compact"}
            />
        </div>
    )
}

"use client"

import { useMemo, useState } from "react"

import {
    MaterialFileList,
    UnifiedMaterialViewer,
    WorkspaceFactGroup,
    type MaterialFileItem,
} from "@/components/business"
import {
    downloadFileAsset,
    fetchFileAssetPreviewBlob,
} from "@/features/file-assets/api"

/**
 * 售后退货任务通用异常凭证区：统一复用 `MaterialFileList`（LoadingButton 下载）
 * 与 `UnifiedMaterialViewer`（支持缩放/旋转/PDF 画布/多图切换）。
 */
export function WorkspaceReturnEvidence({
    attachmentIds,
    returnNo,
    idPrefix,
    title = "客户异常凭证",
    divider = true,
}: {
    attachmentIds: readonly string[] | undefined
    returnNo?: string
    idPrefix: string
    title?: string
    divider?: boolean
}) {
    const [viewerOpen, setViewerOpen] = useState(false)
    const [activeFileId, setActiveFileId] = useState<string | undefined>()

    const files = useMemo<MaterialFileItem[]>(() => {
        if (!attachmentIds?.length) return []
        const prefix = returnNo?.trim() || "售后凭证"
        return attachmentIds.map((assetId, index) => ({
            id: assetId,
            name: `异常凭证 ${index + 1}`,
            loadPreview: () => fetchFileAssetPreviewBlob(assetId),
            onDownload: async () => {
                await downloadFileAsset(assetId, `${prefix}-凭证-${index + 1}`)
            },
        }))
    }, [attachmentIds, returnNo])

    if (files.length === 0) return null

    return (
        <>
            <WorkspaceFactGroup
                title={`${title}（${files.length}）`}
                divider={divider}
            >
                <MaterialFileList
                    files={files}
                    idPrefix={`${idPrefix}-evidence`}
                    canPreview={() => true}
                    onPreview={(file) => {
                        setActiveFileId(file.id)
                        setViewerOpen(true)
                    }}
                />
            </WorkspaceFactGroup>
            <UnifiedMaterialViewer
                mode="dialog"
                open={viewerOpen}
                onOpenChange={setViewerOpen}
                files={files}
                activeFileId={activeFileId}
                onActiveFileChange={setActiveFileId}
                idPrefix={`${idPrefix}-evidence-viewer`}
            />
        </>
    )
}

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
} from "@/features/file-assets/api/file-assets"

/** 构造售后退货异常凭证列表，供正文列表与右侧对照轨共用。 */
export function buildReturnEvidenceFiles(
    attachmentIds: readonly string[] | undefined,
    returnNo?: string,
): MaterialFileItem[] {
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
}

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
    layout = "group",
    activeFileId: controlledActiveFileId,
    onPreviewFile,
}: {
    attachmentIds: readonly string[] | undefined
    returnNo?: string
    idPrefix: string
    title?: string
    divider?: boolean
    /** `group`：独立小节（13px 标题）；`field`：作为所在分组内的一个字段（12px 标签），不再另起小节与分割线。 */
    layout?: "group" | "field"
    /** 外部受控当前高亮预览的文件 ID（例如宽屏右侧对照轨联动时）。 */
    activeFileId?: string
    /** 传入时接管预览动作（如在宽屏展开右侧对照轨），未传时默认打开本地灯箱。 */
    onPreviewFile?: (file: MaterialFileItem) => void
}) {
    const [viewerOpen, setViewerOpen] = useState(false)
    const [activeFileId, setActiveFileId] = useState<string | undefined>()

    const files = useMemo<MaterialFileItem[]>(
        () => buildReturnEvidenceFiles(attachmentIds, returnNo),
        [attachmentIds, returnNo],
    )

    if (files.length === 0) return null

    const list = (
        <MaterialFileList
            files={files}
            activeFileId={controlledActiveFileId}
            idPrefix={`${idPrefix}-evidence`}
            canPreview={() => true}
            onPreview={(file) => {
                if (onPreviewFile) {
                    onPreviewFile(file)
                    return
                }
                setActiveFileId(file.id)
                setViewerOpen(true)
            }}
        />
    )

    return (
        <>
            {layout === "field" ? (
                <div className="min-w-0 space-y-1">
                    <p className="text-xs font-medium text-muted-foreground">
                        {`${title}（${files.length}）`}
                    </p>
                    {list}
                </div>
            ) : (
                <WorkspaceFactGroup
                    title={`${title}（${files.length}）`}
                    divider={divider}
                >
                    {list}
                </WorkspaceFactGroup>
            )}
            {!onPreviewFile ? (
                <UnifiedMaterialViewer
                    mode="dialog"
                    open={viewerOpen}
                    onOpenChange={setViewerOpen}
                    files={files}
                    activeFileId={activeFileId}
                    onActiveFileChange={setActiveFileId}
                    idPrefix={`${idPrefix}-evidence-viewer`}
                />
            ) : null}
        </>
    )
}

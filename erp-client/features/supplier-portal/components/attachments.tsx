"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import { useMutation, useQueryClient } from "@tanstack/react-query"
import { Button } from "@/components/ui/button"
import { FileUpload, type FileUploadItem } from "@/components/ui/file-upload"
import { commandFailureDisposition } from "@/lib/api/command-recovery"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { downloadBlob } from "@/lib/download-blob"
import { selectedFileKey } from "@/lib/file-selection"
import { portalFile, portalUpload } from "../api"
import { portalKeys, usePortalApplication } from "../hooks/queries"
import { commandKey } from "../lib/presentation"
import type { PortalUpload } from "../types"
import { PortalCommandConflict } from "./command-conflict"
import { PortalError } from "./surface"

const imageTypes = ["image/jpeg", "image/png", "image/webp"]
const documentTypes = [...imageTypes, "application/pdf"]
const maxFileSize = 5 * 1024 * 1024

type UploadIntent = {
    rows: { file: File; version: number; key: string; result?: PortalUpload }[]
    originalIds: string[]
}

export function PortalAttachments({
    applicationId,
    expectedVersion,
    onVersionChange,
    onBusyChange,
    assetIds,
    onChange,
    prefix = "supplier-portal-images",
    disabled = false,
    imageOnly = true,
}: {
    applicationId: string
    expectedVersion: number
    onVersionChange: (version: number) => void
    onBusyChange: (busy: boolean) => void
    assetIds: string[]
    onChange: (ids: string[]) => void
    prefix?: string
    disabled?: boolean
    imageOnly?: boolean
}) {
    const [filesById, setFilesById] = useState(() => new Map<string, File>())
    const [conflictVersion, setConflictVersion] = useState<number | null>(null)
    const application = usePortalApplication(applicationId)
    const queryClient = useQueryClient()
    const intent = useRef<UploadIntent | null>(null)
    const executing = useRef(false)
    const source = useMemo(
        () => ({ request_id: applicationId }),
        [applicationId],
    )
    const previewLoaders = useMemo(
        () =>
            new Map(
                assetIds.map((id) => [
                    id,
                    (signal: AbortSignal) =>
                        queryClient.fetchQuery({
                            queryKey: [
                                ...portalKeys.all,
                                "file-preview",
                                source,
                                id,
                            ],
                            queryFn: ({ signal: querySignal }) =>
                                portalFile(
                                    source,
                                    id,
                                    AbortSignal.any([signal, querySignal]),
                                ),
                            staleTime: 0,
                            gcTime: 0,
                            retry: false,
                        }),
                ]),
            ),
        [assetIds, queryClient, source],
    )
    const acceptedTypes = imageOnly ? imageTypes : documentTypes
    const upload = useMutation({
        mutationFn: async (batch: UploadIntent) => {
            // 重试沿用首个未确认文件的原始版本和操作号。
            let version =
                batch.rows.find((row) => !row.result)?.version ??
                expectedVersion
            const linkedIds = new Set(batch.originalIds)
            for (const row of batch.rows) {
                if (row.result) {
                    linkedIds.add(row.result.id)
                    continue
                }
                row.version = version
                const result = await portalUpload(
                    applicationId,
                    row.file,
                    row.version,
                    row.key,
                )
                row.result = result
                version = result.request_version
                linkedIds.add(result.id)
                setFilesById((value) => new Map(value).set(result.id, row.file))
                onVersionChange(version)
                onChange(Array.from(linkedIds))
            }
        },
        onSuccess: () => {
            intent.current = null
            onBusyChange(false)
        },
        onError: (cause) => {
            if (commandFailureDisposition(cause) === "rejected") {
                intent.current = null
                onBusyChange(false)
            }
        },
        onSettled: () => {
            executing.current = false
            setConflictVersion(null)
        },
        retry: false,
    })
    useEffect(() => {
        if (intent.current) return
        setFilesById((current) => {
            const retained = new Map(
                Array.from(current).filter(([id]) => assetIds.includes(id)),
            )
            return retained.size === current.size ? current : retained
        })
    }, [assetIds, upload.isPending])

    const download = useMutation({
        mutationFn: async (id: string) => {
            const blob = await portalFile(source, id)
            downloadBlob(
                blob,
                filesById.get(id)?.name ??
                    (blob.type === "application/pdf"
                        ? "商品资料.pdf"
                        : imageOnly
                          ? "商品图片"
                          : "商品资料"),
                { revokeDelayMs: 1000 },
            )
        },
        retry: false,
    })
    const execute = (batch: UploadIntent) => {
        if (executing.current) return
        executing.current = true
        onBusyChange(true)
        upload.mutate(batch)
    }
    const locked = disabled || upload.isPending || !!intent.current
    const conflict = commandFailureDisposition(upload.error) === "conflict"
    const unconfirmed = intent.current?.rows.filter((row) => !row.result) ?? []
    const visibleIds = new Set(assetIds)
    for (const row of intent.current?.rows ?? []) {
        if (row.result) visibleIds.add(row.result.id)
    }

    const items: FileUploadItem[] = Array.from(visibleIds, (id, index) => {
        const file = filesById.get(id)
        const segment = toAutomationIdSegment(id)
        return {
            id,
            name: file?.name ?? `${imageOnly ? "图片" : "资料"} ${index + 1}`,
            file,
            mimeType: file?.type ?? (imageOnly ? "image/*" : undefined),
            status: file ? "uploaded" : "saved",
            statusText: file ? "已上传 · 保存后生效" : undefined,
            loadPreview: previewLoaders.get(id),
            actions: (
                <>
                    <Button
                        id={`${prefix}-download-${segment}`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        onClick={() => download.mutate(id)}
                        disabled={download.isPending}
                    >
                        下载查看
                    </Button>
                    <Button
                        id={`${prefix}-remove-${segment}`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        disabled={locked}
                        onClick={() =>
                            onChange(assetIds.filter((asset) => asset !== id))
                        }
                    >
                        移除引用
                    </Button>
                </>
            ),
        }
    })
    unconfirmed.forEach(({ file }, index) => {
        const first = index === 0
        items.push({
            id: `local:${selectedFileKey(file)}`,
            name: file.name,
            file,
            status: upload.isPending
                ? first
                    ? "uploading"
                    : "pending"
                : "error",
            statusText: upload.isPending
                ? first
                    ? undefined
                    : "等待上传完成"
                : conflict
                  ? "请先核对当前申请"
                  : "尚未确认 · 需重试",
            actions: first && (
                <Button
                    id={`${prefix}-retry`}
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={upload.isPending || conflict}
                    onClick={() => {
                        if (intent.current) execute(intent.current)
                    }}
                >
                    重试原文件上传
                </Button>
            ),
        })
    })

    return (
        <div className="space-y-3">
            <PortalError error={upload.error ?? download.error} />
            <PortalCommandConflict
                error={upload.error}
                id={`${prefix}-reload-conflict`}
                disabled={upload.isPending}
                currentSummary="当前申请仍可维护。已上传文件继续保留，请核对后重传未完成的原文件。"
                onRecheck={async () => {
                    const result = await application.refetch()
                    if (!result.data || result.isError)
                        throw (
                            result.error ??
                            new Error("申请资料暂不可用，请重新读取")
                        )
                    if (
                        !["draft", "returned", "withdrawn"].includes(
                            result.data.status,
                        )
                    )
                        throw new Error("申请已进入采购确认，请先核对当前状态")
                    setConflictVersion(result.data.version)
                }}
                onConfirmed={() => {
                    if (conflictVersion == null || !intent.current) return
                    for (const row of intent.current.rows)
                        if (!row.result) {
                            row.version = conflictVersion
                            row.key = commandKey("asset")
                        }
                    onVersionChange(conflictVersion)
                    upload.reset()
                    setConflictVersion(null)
                }}
            />
            <FileUpload
                items={items}
                idPrefix={`${prefix}-upload`}
                accept={[...acceptedTypes, ...(imageOnly ? [] : [".pdf"])].join(
                    ",",
                )}
                multiple
                disabled={locked}
                maxFileSize={maxFileSize}
                label={imageOnly ? "添加商品图片" : "添加商品资料"}
                description={
                    imageOnly
                        ? "支持 JPG、PNG、WebP，每个文件最多 5 MB。上传后需保存申请。"
                        : "支持 JPG、PNG、WebP、PDF，每个文件最多 5 MB。上传后需保存申请。"
                }
                validateFiles={(files) => {
                    if (
                        files.some((file) => !acceptedTypes.includes(file.type))
                    ) {
                        return imageOnly
                            ? "请选择 JPG、PNG 或 WebP 图片"
                            : "请选择 JPG、PNG、WebP 图片或 PDF 资料"
                    }
                    const keys = files.map(selectedFileKey)
                    return new Set(keys).size !== keys.length
                        ? "本次选择包含重复文件，请每个文件只选择一次"
                        : null
                }}
                onFilesSelected={(files) => {
                    if (locked || intent.current || executing.current) return
                    const batch: UploadIntent = {
                        originalIds: [...assetIds],
                        rows: files.map((file) => ({
                            file,
                            version: expectedVersion,
                            key: commandKey("image"),
                        })),
                    }
                    intent.current = batch
                    execute(batch)
                }}
            />
        </div>
    )
}

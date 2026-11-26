"use client"

import { useEffect, useState } from "react"
import { useSelector } from "@tanstack/react-form"
import { FileTextIcon } from "lucide-react"

import { ReasonTextareaField } from "@/components/business/reason-textarea-field"
import { toFieldErrors } from "@/components/form/utils"
import {
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
} from "@/components/ui/field"
import { FileUpload } from "@/components/ui/file-upload"
import { RequiredMark } from "@/components/ui/required-mark"
import { fileUploadText } from "@/lib/ui-text"
import { cn } from "@/lib/utils"
import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"
import type { AcceptanceFormApi } from "@/features/sales-orders/hooks/use-acceptance-form"
import { ACCEPTANCE_REASON_MAX_BYTES } from "@/features/sales-orders/lib/acceptance-model"

const ACCEPTED_EVIDENCE_MIME = new Set([
    "application/pdf",
    "image/jpeg",
    "image/png",
    "image/webp",
])
const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024

/** 核对确认态共用的签收单预览：图片展示本地缩略图，PDF 展示文档图标与文件名。 */
export function ConfirmEvidencePreview({ file }: { file: File | null }) {
    const [previewUrl, setPreviewUrl] = useState<string | null>(null)
    const isImage = Boolean(file && file.type.startsWith("image/"))

    useEffect(() => {
        if (!file || !file.type.startsWith("image/")) {
            setPreviewUrl(null)
            return
        }
        const url = URL.createObjectURL(file)
        setPreviewUrl(url)
        return () => URL.revokeObjectURL(url)
    }, [file])

    if (!file) {
        return <span className="text-muted-foreground">已选择</span>
    }

    if (isImage && previewUrl) {
        return (
            <div className="flex min-w-0 items-center gap-2.5">
                {/* eslint-disable-next-line @next/next/no-img-element -- 本地签收单 blob URL 预览 */}
                <img
                    src={previewUrl}
                    alt={file.name}
                    className="size-10 shrink-0 rounded-md border border-border/80 bg-card object-cover"
                />
                <span className="min-w-0 truncate text-foreground">
                    {file.name}
                </span>
            </div>
        )
    }

    return (
        <span className="inline-flex min-w-0 items-center gap-1.5 text-foreground">
            <FileTextIcon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-muted-foreground"
            />
            <span className="min-w-0 truncate">{file.name}</span>
        </span>
    )
}

type AcceptanceEvidencePanelSummary = {
    totalCount: number
    includedCount: number
    passCount: number
    exceptionCount: number
    skippedCount: number
}

export function AcceptanceEvidencePanel({
    form,
    canPost,
    busy,
    active,
    layout,
    idPrefix = "sales-orders-acceptance",
    dateId,
    respectWorkspaceFrame = false,
    pulse,
    summary,
}: {
    form: AcceptanceFormApi
    canPost: boolean
    busy: boolean
    /** 仅在编辑态开启剪贴板图片粘贴监听。 */
    active: boolean
    layout: "horizontal" | "rail"
    idPrefix?: string
    dateId?: string
    /** 工作台内联任务页启用，防止后台未激活页签拦截剪贴板粘贴。 */
    respectWorkspaceFrame?: boolean
    pulse?: (id: string) => string | false
    summary?: AcceptanceEvidencePanelSummary
}) {
    const [pasteError, setPasteError] = useState<string | null>(null)
    const commentValue = useSelector(
        form.store,
        (state) => state.values.comment,
    )
    const resolvedDateId = dateId ?? `${idPrefix}-accepted-at`
    const evidenceIdPrefix = `${idPrefix}-evidence`
    const commentId = `${idPrefix}-comment`

    useEffect(() => {
        if (!active || !canPost || busy) return
        const handlePaste = (event: ClipboardEvent) => {
            if (respectWorkspaceFrame) {
                if (!isWorkspaceFrameActive()) return
                if (
                    document.querySelector(
                        '[role="dialog"]:not([data-closed]):not([data-slot="toast"]):not([data-business-component="task-action-sheet"]), [role="alertdialog"]:not([data-closed])',
                    )
                ) {
                    return
                }
            }
            const files = event.clipboardData?.files
            if (!files || files.length === 0) return
            const candidate = Array.from(files).find(
                (file) =>
                    file.type.startsWith("image/") ||
                    file.type === "application/pdf",
            )
            if (!candidate) return
            event.preventDefault()
            if (!ACCEPTED_EVIDENCE_MIME.has(candidate.type)) {
                setPasteError("粘贴的凭证仅支持 PDF、JPG、PNG 或 WebP 格式")
                return
            }
            if (candidate.size === 0 || candidate.size > MAX_EVIDENCE_BYTES) {
                setPasteError("粘贴的凭证文件不能超过 5 MB")
                return
            }
            setPasteError(null)
            form.setFieldValue("evidenceFile", candidate)
            void form.validateField("evidenceFile", "change")
        }
        window.addEventListener("paste", handlePaste)
        return () => window.removeEventListener("paste", handlePaste)
    }, [active, busy, canPost, form, respectWorkspaceFrame])

    const dateField = (
        <form.AppField name="acceptedAt">
            {(field) => (
                <field.DateTimeField
                    id={resolvedDateId}
                    label="客户验收时间"
                    required
                    clearable={false}
                    disabled={!canPost || busy}
                    showTimeZone={false}
                    className={cn("rounded-md", pulse?.(resolvedDateId))}
                    inputClassName="w-full"
                />
            )}
        </form.AppField>
    )

    const evidenceField = (
        <form.AppField name="evidenceFile">
            {(field) => {
                const file = field.state.value
                const isImage = Boolean(file && file.type.startsWith("image/"))
                const fieldErrors = toFieldErrors(field.state.meta.errors)
                return (
                    <Field
                        className={cn(
                            "rounded-md",
                            pulse?.(`${evidenceIdPrefix}-input`),
                        )}
                        data-invalid={
                            fieldErrors.length > 0 ||
                            Boolean(pasteError) ||
                            undefined
                        }
                    >
                        <FieldLabel htmlFor={`${evidenceIdPrefix}-input`}>
                            签收单凭证
                            <RequiredMark />
                        </FieldLabel>
                        <FileUpload
                            idPrefix={evidenceIdPrefix}
                            accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                            multiple={false}
                            density="compact"
                            disabled={!canPost || busy}
                            label="上传签收单凭证"
                            description="点击、拖拽或粘贴图片 / PDF"
                            previewSelectedImage
                            previewFit="contain"
                            selectedImageFile={file}
                            selectedDescription={
                                isImage && file
                                    ? file.name
                                    : fileUploadText.pendingSubmit
                            }
                            selectedFiles={file ? [file] : []}
                            maxFileSize={MAX_EVIDENCE_BYTES}
                            controlClassName={
                                isImage
                                    ? layout === "rail"
                                        ? "min-h-32"
                                        : "min-h-24"
                                    : undefined
                            }
                            onPreviewRemove={() => {
                                setPasteError(null)
                                field.handleChange(null)
                            }}
                            onFileRemove={() => {
                                setPasteError(null)
                                field.handleChange(null)
                            }}
                            onFilesSelected={(files) => {
                                setPasteError(null)
                                field.handleChange(files[0] ?? null)
                                field.handleBlur()
                            }}
                        />
                        {!file ? (
                            <FieldDescription>
                                支持 PDF、JPG、PNG、WebP（≤ 5 MB），可直接{" "}
                                <span className="font-medium text-foreground">
                                    Ctrl / ⌘+V
                                </span>{" "}
                                粘贴截图。
                            </FieldDescription>
                        ) : null}
                        {pasteError ? (
                            <p
                                role="alert"
                                className="text-xs text-destructive"
                            >
                                {pasteError}
                            </p>
                        ) : null}
                        <FieldError errors={fieldErrors} />
                    </Field>
                )
            }}
        </form.AppField>
    )

    const commentField = (
        <details
            open={commentValue.trim().length > 0 || undefined}
            className="min-w-0"
        >
            <summary
                id={`${commentId}-toggle`}
                className="w-fit cursor-pointer rounded-sm text-xs text-muted-foreground outline-none select-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
                添加内部备注（选填）
            </summary>
            <form.AppField name="comment">
                {(field) => {
                    const errors = toFieldErrors(field.state.meta.errors)
                    return (
                        <ReasonTextareaField
                            id={commentId}
                            mode="utf8-bytes"
                            max={ACCEPTANCE_REASON_MAX_BYTES}
                            label="内部备注"
                            className={cn(
                                "mt-2 rounded-md",
                                pulse?.(commentId),
                            )}
                            placeholder="仅内部可见，可不填"
                            rows={2}
                            disabled={!canPost || busy}
                            value={field.state.value}
                            error={errors[0]?.message}
                            onBlur={field.handleBlur}
                            onChange={(next) => field.handleChange(next)}
                        />
                    )
                }}
            </form.AppField>
        </details>
    )

    if (layout === "rail") {
        return (
            <div className="flex min-w-0 flex-col gap-4">
                {summary ? (
                    <section
                        aria-label="本次登记汇总"
                        className="rounded-lg border border-border/80 bg-card p-3"
                    >
                        <div className="flex items-baseline justify-between gap-2">
                            <span className="text-xs font-medium text-muted-foreground">
                                本次纳入批次
                            </span>
                            <span className="num text-body-compact font-semibold text-foreground">
                                {summary.includedCount} / {summary.totalCount}{" "}
                                批
                            </span>
                        </div>
                        <dl className="mt-2 grid grid-cols-3 gap-1.5 border-t border-border/60 pt-2 text-center">
                            <div className="rounded-md bg-surface-sunken px-1.5 py-1">
                                <dt className="text-tiny text-muted-foreground">
                                    通过
                                </dt>
                                <dd className="num text-xs font-semibold text-foreground">
                                    {summary.passCount}
                                </dd>
                            </div>
                            <div
                                className={cn(
                                    "rounded-md px-1.5 py-1",
                                    summary.exceptionCount > 0
                                        ? "bg-warning-soft text-warning-soft-foreground"
                                        : "bg-surface-sunken",
                                )}
                            >
                                <dt className="text-tiny opacity-80">异常</dt>
                                <dd className="num text-xs font-semibold">
                                    {summary.exceptionCount}
                                </dd>
                            </div>
                            <div className="rounded-md bg-surface-sunken px-1.5 py-1">
                                <dt className="text-tiny text-muted-foreground">
                                    不登记
                                </dt>
                                <dd className="num text-xs font-semibold text-muted-foreground">
                                    {summary.skippedCount}
                                </dd>
                            </div>
                        </dl>
                    </section>
                ) : null}

                {dateField}
                {evidenceField}
                <div className="border-t border-border/60 pt-3">
                    {commentField}
                </div>
            </div>
        )
    }

    return (
        <div className="flex min-w-0 flex-col gap-3">
            <div className="grid min-w-0 grid-cols-1 gap-4 sm:grid-cols-[minmax(0,1fr)_13.5rem] sm:items-start">
                <div className="min-w-0">{evidenceField}</div>
                <div className="min-w-0">{dateField}</div>
            </div>
            <div className="pt-0.5">{commentField}</div>
        </div>
    )
}

"use client"

import { useEffect, useMemo, useRef } from "react"
import { useSelector } from "@tanstack/react-form"

import { toFieldErrors } from "@/components/form"
import {
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
} from "@/components/ui/field"
import { FileUpload, type FileUploadItem } from "@/components/ui/file-upload"
import { RequiredMark } from "@/components/ui/required-mark"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { useFileAssetPreview } from "@/features/file-assets/hooks/use-file-asset-preview"
import { useSalesOrderEvidenceUpload } from "@/features/sales-orders/hooks/use-sales-order-evidence"
import type { SalesOrderCreateFormApi } from "@/features/sales-orders/lib/sales-order-create-form-types"
import { getErrorMessage } from "@/lib/api/errors"
import { selectedFileKey } from "@/lib/file-selection"
import { hasPermission } from "@/lib/permissions"
import { fileUploadText } from "@/lib/ui-text"

/** 无合同开单的凭证上传；表单保留资产身份，本次会话保留原文件供预览。 */
export function SalesOrderCreateEvidenceField({
    form,
    locked = false,
}: {
    form: SalesOrderCreateFormApi
    locked?: boolean
}) {
    const filesById = useRef(new Map<string, File>())
    const evidence = useSelector(
        form.store,
        (state) => state.values.evidenceAttachments,
    )
    const account = useAccountProfileQuery()
    const canLoadPreview =
        account.isSuccess &&
        hasPermission(account.data.permissions, "file_asset:preview")
    const loadAsset = useFileAssetPreview()
    const upload = useSalesOrderEvidenceUpload(form, (id, file) => {
        filesById.current.set(id, file)
    })

    useEffect(() => {
        const sessionFiles = filesById.current
        return () => sessionFiles.clear()
    }, [])

    useEffect(() => {
        const retained = new Set(evidence?.map(({ id }) => id))
        for (const id of filesById.current.keys()) {
            if (!retained.has(id)) filesById.current.delete(id)
        }
    }, [evidence])

    const uploaded = useMemo(
        () =>
            (evidence ?? []).map(({ id, fileName }): FileUploadItem => {
                const file = filesById.current.get(id)
                return {
                    id,
                    name: fileName,
                    file,
                    status: locked ? "saved" : "uploaded",
                    loadPreview:
                        !file && canLoadPreview
                            ? (signal) => loadAsset(id, signal)
                            : undefined,
                    onRemove: locked
                        ? undefined
                        : () => {
                              filesById.current.delete(id)
                              form.setFieldValue(
                                  "evidenceAttachments",
                                  (current) =>
                                      (current ?? []).filter(
                                          (item) => item.id !== id,
                                      ),
                              )
                          },
                }
            }),
        [canLoadPreview, evidence, form, loadAsset, locked],
    )
    const current = !locked ? upload.variables : undefined
    const items: readonly FileUploadItem[] =
        current && (upload.isPending || upload.isError)
            ? [
                  ...uploaded,
                  {
                      id: selectedFileKey(current),
                      name: current.name,
                      file: current,
                      status: upload.isPending ? "uploading" : "error",
                      errorMessage: upload.isError
                          ? getErrorMessage(
                                upload.error,
                                fileUploadText.uploadFailed,
                            )
                          : undefined,
                      onRetry: upload.isError
                          ? () => upload.mutate(current)
                          : undefined,
                      onRemove: upload.isError ? upload.reset : undefined,
                  },
              ]
            : uploaded

    return (
        <form.AppField name="evidenceAttachments">
            {(field) => {
                const invalid =
                    field.state.meta.isTouched && !field.state.meta.isValid
                return (
                    <Field data-invalid={invalid || undefined}>
                        <FieldLabel htmlFor="sales-orders-create-evidence-input">
                            开单材料
                            <RequiredMark />
                        </FieldLabel>
                        <FileUpload
                            idPrefix="sales-orders-create-evidence"
                            accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                            maxFileSize={5 * 1024 * 1024}
                            multiple={false}
                            density="compact"
                            controlClassName="border-border/80 bg-surface-sunken/70 px-3 py-2.5"
                            disabled={upload.isPending}
                            readOnly={locked}
                            items={items}
                            label="添加开单凭证"
                            selectLabel={
                                items.length ? fileUploadText.add : undefined
                            }
                            description="支持 PDF、JPG、PNG、WebP，单文件不超过 5 MB"
                            onFilesSelected={([file]) => {
                                if (file) upload.mutate(file)
                                field.handleBlur()
                            }}
                            aria-invalid={invalid || undefined}
                            aria-describedby="sales-orders-create-evidence-description"
                        />
                        <FieldDescription id="sales-orders-create-evidence-description">
                            {locked
                                ? "创建销售单时上传的开单依据已保留。"
                                : "上传订单确认单、未签章合同等业务凭证；签完合同后可在销售单详情补录。"}
                        </FieldDescription>
                        {invalid ? (
                            <FieldError
                                errors={toFieldErrors(field.state.meta.errors)}
                            />
                        ) : null}
                    </Field>
                )
            }}
        </form.AppField>
    )
}

"use client"

import * as React from "react"
import { useSelector } from "@tanstack/react-form"
import { z } from "zod"

import { useAppForm } from "@/components/form"
import type { ValidationIssue } from "@/components/business"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import {
    ACCEPTANCE_REASON_MAX_BYTES,
    collectBatchRegisterIssues,
    todayLocalDateTimeInput,
    type AcceptanceBatchSelection,
} from "@/features/sales-orders/lib/acceptance-model"

const draftHeaderSchema = z.object({
    acceptedAt: z.string().min(1, "请填写客户验收时间"),
    comment: z
        .string()
        .refine(
            (value) => utf8ByteLength(value) <= ACCEPTANCE_REASON_MAX_BYTES,
            `内部备注不能超过 ${ACCEPTANCE_REASON_MAX_BYTES} 字节`,
        ),
    evidenceFile: z
        .custom<File | null>()
        .refine((file) => file != null, "请上传签收单凭证（图片或 PDF）")
        .refine(
            (file) =>
                !file ||
                [
                    "application/pdf",
                    "image/jpeg",
                    "image/png",
                    "image/webp",
                ].includes(file.type),
            "凭证仅支持 PDF、JPG、PNG 或 WebP",
        )
        .refine(
            (file) => !file || (file.size > 0 && file.size <= 5 * 1024 * 1024),
            "请选择不超过 5 MB 的非空凭证文件",
        ),
})

export type AcceptanceFormApi = ReturnType<typeof useAcceptanceForm>["form"]

export function useAcceptanceForm({
    selected,
    onValidSubmit,
}: {
    selected: AcceptanceBatchSelection
    onValidSubmit: () => void
}) {
    const [clientIssues, setClientIssues] = React.useState<ValidationIssue[]>(
        [],
    )
    const selectedRef = React.useRef(selected)
    selectedRef.current = selected
    const onValidSubmitRef = React.useRef(onValidSubmit)
    onValidSubmitRef.current = onValidSubmit

    const form = useAppForm({
        defaultValues: {
            acceptedAt: todayLocalDateTimeInput(),
            comment: "",
            evidenceFile: null as File | null,
        },
        validators: { onChange: draftHeaderSchema },
        onSubmit: async () => {
            const batchIssues = collectBatchRegisterIssues(selectedRef.current)
            const mapped: ValidationIssue[] = batchIssues.map((issue) => {
                const segment = issue.factId
                    ? toAutomationIdSegment(issue.factId)
                    : ""
                const targetId =
                    issue.factId && issue.field === "qty"
                        ? `sales-orders-acceptance-batch-${segment}-qty`
                        : issue.factId && issue.field === "exc"
                          ? `sales-orders-acceptance-batch-${segment}-exception-qty`
                          : issue.factId && issue.field === "reason"
                            ? `sales-orders-acceptance-batch-${segment}-reason`
                            : "acceptance-register-list"
                return {
                    id: issue.id,
                    label: issue.label,
                    message: issue.message,
                    targetId,
                }
            })
            setClientIssues(mapped)
            if (mapped.length > 0) return
            onValidSubmitRef.current()
        },
    })

    const formDirty = useSelector(form.store, (state) => state.isDirty)

    return { form, formDirty, clientIssues, setClientIssues }
}

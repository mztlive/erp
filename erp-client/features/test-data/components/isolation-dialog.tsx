"use client"

import { BusinessFailureState } from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription } from "@/components/ui/alert"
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
import { LoadingButton } from "@/components/ui/loading-button"
import type { IsolationBatch } from "@/features/test-data/api"
import { IsolationItems } from "@/features/test-data/components/isolation-items"
import {
    useIsolationCommands,
    usePreviewIsolation,
} from "@/features/test-data/hooks/queries"

function splitOrderNumbers(value: string) {
    return [...new Set(value.split(/[\s,，、;；]+/).filter(Boolean))]
}

export function IsolationDialog({
    canManage,
    onClose,
    onIsolated,
}: {
    canManage: boolean
    onClose: () => void
    onIsolated: (batch: IsolationBatch) => void
}) {
    const preview = usePreviewIsolation()
    const { isolate } = useIsolationCommands()
    const busy = preview.isPending || isolate.isPending
    const result = preview.data
    const form = useAppForm({
        defaultValues: { orderNumbers: "", reason: "" },
        onSubmit: ({ value }) => {
            if (!result) {
                preview.mutate(splitOrderNumbers(value.orderNumbers))
                return
            }
            if (canManage && result.preview_token && value.reason.trim()) {
                isolate.mutate(
                    {
                        order_numbers: result.order_numbers,
                        preview_token: result.preview_token,
                        reason: value.reason,
                    },
                    { onSuccess: onIsolated },
                )
            }
        },
    })

    return (
        <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
            <DialogContent
                size={result ? "xl" : "lg"}
                scroll="body"
                closeButtonId="test-data-isolation-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>
                        {result ? "核对隔离范围" : "预览测试单据"}
                    </DialogTitle>
                    <DialogDescription>
                        {result
                            ? "确认这些单据属于测试业务。隔离后可从隔离记录整批恢复。"
                            : "输入已确认为测试用途的销售单号，系统会查找关联记录。"}
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="test-data-isolation-form"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                />
                <DialogBody className="space-y-4">
                    {result ? (
                        <>
                            {!result.preview_token ? (
                                <Alert variant="warning" role="status">
                                    <AlertDescription>
                                        本批存在需核对的记录。处理提示事项或修改销售单号后，重新预览。
                                    </AlertDescription>
                                </Alert>
                            ) : null}
                            <IsolationItems items={result.items} />
                            {canManage && result.preview_token ? (
                                <form.AppField
                                    name="reason"
                                    validators={{
                                        onSubmit: ({ value }) =>
                                            value.trim()
                                                ? undefined
                                                : "请输入隔离原因",
                                    }}
                                >
                                    {(field) => (
                                        <field.TextareaField
                                            id="test-data-isolation-reason"
                                            label="隔离原因"
                                            required
                                            rows={2}
                                            maxLength={200}
                                            disabled={busy}
                                        />
                                    )}
                                </form.AppField>
                            ) : null}
                        </>
                    ) : (
                        <form.AppField
                            name="orderNumbers"
                            validators={{
                                onSubmit: ({ value }) => {
                                    const numbers = splitOrderNumbers(value)
                                    return numbers.length < 1 ||
                                        numbers.length > 20
                                        ? "每批请输入 1 至 20 个销售单号"
                                        : undefined
                                },
                            }}
                        >
                            {(field) => (
                                <field.TextareaField
                                    id="test-data-isolation-orders"
                                    label="销售单号"
                                    required
                                    rows={5}
                                    description="每批最多 20 个，可用换行或逗号分隔。"
                                    maxLength={2600}
                                    disabled={busy}
                                />
                            )}
                        </form.AppField>
                    )}
                    {preview.isError || isolate.isError ? (
                        <BusinessFailureState
                            error={preview.error ?? isolate.error}
                        />
                    ) : null}
                </DialogBody>
                <DialogFooter>
                    <Button
                        id="test-data-isolation-back"
                        type="button"
                        variant="outline"
                        disabled={busy}
                        onClick={() => {
                            if (!result) {
                                onClose()
                                return
                            }
                            preview.reset()
                            isolate.reset()
                        }}
                    >
                        {result ? "返回修改" : "取消"}
                    </Button>
                    {!result || (canManage && result.preview_token) ? (
                        <LoadingButton
                            id="test-data-isolation-submit"
                            type="submit"
                            form="test-data-isolation-form"
                            loading={busy}
                            disabled={busy}
                        >
                            {result ? "确认隔离" : "预览影响范围"}
                        </LoadingButton>
                    ) : null}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}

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
    IsolationOrderField,
    MAX_ISOLATION_ORDERS,
    type IsolationOrderOption,
} from "@/features/test-data/components/isolation-order-field"
import {
    useIsolationCommands,
    usePreviewIsolation,
} from "@/features/test-data/hooks/queries"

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
        defaultValues: { orders: [] as IsolationOrderOption[], reason: "" },
        onSubmit: ({ value }) => {
            if (!result) {
                preview.mutate(value.orders.map((order) => order.orderNumber))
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
                            ? "请确认本批单据均为 ERP 内模拟，未发生实际发货、收付款或开票。隔离后可整批恢复。"
                            : "选择已确认为测试用途的销售单，预览关联记录。"}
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
                                        本批存在需核对的记录。处理提示事项或调整所选销售单后，重新预览。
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
                            name="orders"
                            validators={{
                                onSubmit: ({ value }) =>
                                    value.length < 1 ||
                                    value.length > MAX_ISOLATION_ORDERS
                                        ? `每批请选择 1 至 ${MAX_ISOLATION_ORDERS} 张销售单`
                                        : undefined,
                            }}
                        >
                            {() => <IsolationOrderField disabled={busy} />}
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

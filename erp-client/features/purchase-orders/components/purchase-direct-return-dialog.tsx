"use client"

import { useRef, useState } from "react"
import { CircleAlertIcon, TriangleAlertIcon } from "lucide-react"
import { z } from "zod"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"

import { DetailFormGrid } from "@/components/business"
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
import { commandFailureDisposition } from "@/lib/api/command-recovery"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compactFixed, compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import type {
    DirectReturnPlan,
    DirectReturnRequest,
} from "../direct-return-types"
import { useConfirmDirectReturnMutation } from "../hooks/queries"

export function PurchaseDirectReturnDialog({
    purchaseOrderId,
    version,
    plan,
    unitNamesByLine,
    onClose,
}: {
    purchaseOrderId: string
    version: number
    plan: DirectReturnPlan
    unitNamesByLine: ReadonlyMap<string, string | undefined>
    onClose: () => void
}) {
    const { names } = useProductUnitNames([], plan.lines.length > 0)
    const unitName = (line: DirectReturnPlan["lines"][number]) =>
        unitNamesByLine.get(line.purchase_line_id) ??
        names.get(line.unit.trim()) ??
        ""
    const mutation = useConfirmDirectReturnMutation()
    const [error, setError] = useState<string | null>(null)
    const [unknown, setUnknown] = useState(false)
    const submitted = useRef<DirectReturnRequest | null>(null)
    const busy = useRef(false)
    const [source] = useState(() => ({ plan, version }))
    const eligible = source.plan.lines.filter(
        (line) => compareDecimal(line.max_direct_return, "0", 6) > 0,
    )
    const form = useAppForm({
        defaultValues: {
            reason: "销售减量，客户直退供应商",
            receipt: "",
            quantities: eligible.map((line) => ({
                id: line.purchase_line_id,
                quantity: "0",
            })),
        },
        validators: {
            onChange: z.object({
                reason: z.string().trim().min(1, "请填写退货原因").max(500),
                receipt: z
                    .string()
                    .trim()
                    .min(1, "请填写供应商收货凭据或核实说明")
                    .max(500),
                quantities: z
                    .array(z.object({ id: z.string(), quantity: z.string() }))
                    .refine((lines) => {
                        try {
                            return (
                                lines.some(
                                    (line) =>
                                        compareDecimal(line.quantity, "0", 6) >
                                        0,
                                ) &&
                                lines.every((line) => {
                                    parseDecimal(line.quantity, { maxScale: 6 })
                                    const option = eligible.find(
                                        (item) =>
                                            item.purchase_line_id === line.id,
                                    )
                                    return (
                                        !!option &&
                                        compareDecimal(line.quantity, "0", 6) >=
                                            0 &&
                                        compareDecimal(
                                            line.quantity,
                                            option.max_direct_return,
                                            6,
                                        ) <= 0
                                    )
                                })
                            )
                        } catch {
                            return false
                        }
                    }, "请填写至少一项实际退回数量，不得超过可直退量；未退回的项填 0"),
            }),
        },
        onSubmit: async ({ value }) => {
            if (busy.current) return
            busy.current = true
            setError(null)
            const request = submitted.current ?? {
                expected_version: source.version,
                idempotency_key: crypto.randomUUID(),
                reason: value.reason.trim(),
                receipt_reference: value.receipt.trim(),
                lines: value.quantities
                    .filter((line) => compareDecimal(line.quantity, "0", 6) > 0)
                    .map((line) => ({
                        purchase_line_id: line.id,
                        quantity: line.quantity,
                    })),
            }
            submitted.current = request
            try {
                await mutation.mutateAsync({ purchaseOrderId, request })
                onClose()
            } catch (cause) {
                const uncertain = commandFailureDisposition(cause) === "unknown"
                setUnknown(uncertain)
                if (!uncertain) submitted.current = null
                setError(getErrorMessage(cause, "登记未完成，请核对后重试。"))
            } finally {
                busy.current = false
            }
        },
    })
    const pending = mutation.isPending
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !pending && !unknown) onClose()
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId="purchase-direct-return-close"
                showCloseButton={!pending && !unknown}
            >
                <DialogHeader>
                    <DialogTitle>登记供应商收到的退货</DialogTitle>
                    <DialogDescription>
                        先与客户、供应商核实实物已退回并由供应商接收，再填写本次实际数量。可分批登记；未退回的商品填
                        0。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-direct-return-form"
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="space-y-4">
                        <div className="divide-y divide-border/60 border-y border-border/60">
                            {eligible.map((line, index) => (
                                <div
                                    key={line.purchase_line_id}
                                    className="grid gap-3 py-3 sm:grid-cols-[1fr_11rem] sm:items-start"
                                >
                                    <div>
                                        <p className="text-body-compact font-medium">
                                            {line.item_name}
                                        </p>
                                        <p className="num mt-1 text-xs text-muted-foreground">
                                            已登记退回{" "}
                                            {compactFixed(
                                                line.returned_quantity,
                                            )}{" "}
                                            · 还需退回{" "}
                                            {compactFixed(line.required_return)}{" "}
                                            {unitName(line)}
                                        </p>
                                    </div>
                                    <form.AppField
                                        name={`quantities[${index}].quantity`}
                                        children={(field) => (
                                            <field.TextField
                                                id={`purchase-direct-return-quantity-${toAutomationIdSegment(line.purchase_line_id)}`}
                                                label="本次供应商实际收到"
                                                required
                                                inputMode="decimal"
                                                disabled={pending || unknown}
                                                description={`最多 ${compactFixed(line.max_direct_return)} ${unitName(line)}`}
                                            />
                                        )}
                                    />
                                </div>
                            ))}
                        </div>
                        <DetailFormGrid layout="stack">
                            <form.AppField
                                name="receipt"
                                children={(field) => (
                                    <field.TextareaField
                                        id="purchase-direct-return-receipt"
                                        label="供应商收货凭据或核实说明"
                                        required
                                        disabled={pending || unknown}
                                        placeholder="例如：物流单号、供应商签收日期、确认人和接收结果"
                                    />
                                )}
                            />
                            <form.AppField
                                name="reason"
                                children={(field) => (
                                    <field.TextareaField
                                        id="purchase-direct-return-reason"
                                        label="退货原因"
                                        required
                                        disabled={pending || unknown}
                                    />
                                )}
                            />
                        </DetailFormGrid>
                        <form.Subscribe
                            selector={(state) => state.errors}
                            children={(errors) =>
                                errors.length ? (
                                    <Alert variant="destructive" role="alert">
                                        <TriangleAlertIcon aria-hidden="true" />
                                        <AlertDescription>
                                            请核对实际退回数量、原因及收货凭据后提交。
                                        </AlertDescription>
                                    </Alert>
                                ) : null
                            }
                        />
                        {error ? (
                            <Alert variant="destructive" role="alert">
                                <TriangleAlertIcon aria-hidden="true" />
                                <AlertDescription>{error}</AlertDescription>
                            </Alert>
                        ) : null}
                        {unknown ? (
                            <Alert variant="warning">
                                <CircleAlertIcon aria-hidden="true" />
                                <AlertDescription>
                                    登记结果尚未确认，请保持内容不变，点击“核对登记结果”。
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="purchase-direct-return-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={pending || unknown}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                id="purchase-direct-return-submit"
                                size="sm"
                                loading={pending}
                                label={
                                    unknown
                                        ? "核对登记结果"
                                        : "确认并登记退货收货结果"
                                }
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

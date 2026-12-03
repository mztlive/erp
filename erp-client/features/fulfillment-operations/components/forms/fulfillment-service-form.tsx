"use client"

import { RequiredMark } from "@/components/ui/required-mark"

import { OptionCombobox } from "@/components/business"
import { DateTimeRangeLocalPicker } from "@/components/ui/date-picker"
import { fileUploadText } from "@/lib/ui-text"
import { FileUpload } from "@/components/ui/file-upload"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Textarea } from "@/components/ui/textarea"
import {
    displayText,
    lineItemTitle,
} from "@/features/fulfillment-operations/lib/readable-label"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type {
    FulfillmentDraft,
    FulfillmentOperation,
    ServiceFulfillmentResultCode,
} from "@/features/fulfillment-operations/types"
import {
    SERVICE_EVIDENCE_PENDING_REFERENCE,
    SERVICE_RESULT_OPTIONS,
} from "@/features/fulfillment-operations/types"

/**
 * 线下服务表单。先选择成功或失败，再登记现场、凭证和完成数量。
 *
 * @param operation 服务履约工作单。
 * @param draft 线下服务草稿。
 * @param onChange 草稿变更回调。
 * @param disabled 只读或提交中禁用。
 */
export function FulfillmentServiceForm({
    operation,
    draft,
    onChange,
    disabled,
}: {
    operation: FulfillmentOperation
    draft: Extract<FulfillmentDraft, { type: "SERVICE" }>
    onChange: (d: FulfillmentDraft) => void
    disabled?: boolean
}) {
    const failed = draft.result === "FAILURE"
    return (
        <div className="space-y-6" aria-label="线下服务表单">
            <section className="space-y-3">
                <h3 className="font-semibold">服务项目</h3>
                {draft.lines.map((line, i) => {
                    const src = operation.lines.find(
                        (item) =>
                            item.salesOrderLineId === line.salesOrderLineId,
                    )
                    const remaining = displayText(src?.remainingQuantity)
                    const unit = displayText(src?.unitName)
                    return (
                        <div
                            key={line.salesOrderLineId}
                            className="space-y-3 rounded-xl border border-border p-3"
                        >
                            <div className="space-y-0.5">
                                <p className="text-body-compact font-medium">
                                    {lineItemTitle(src?.itemName, i)}
                                </p>
                                {remaining ? (
                                    <p className="text-xs text-muted-foreground">
                                        还剩{" "}
                                        <span className="num">{remaining}</span>
                                        {unit} 待完成
                                    </p>
                                ) : null}
                            </div>
                            <div className="space-y-1.5">
                                <Label
                                    htmlFor={`fulfillment-operations-service-form-quantity-${toAutomationIdSegment(line.salesOrderLineId)}`}
                                >
                                    本次完成数量
                                    <RequiredMark />
                                </Label>
                                <Input
                                    id={`fulfillment-operations-service-form-quantity-${toAutomationIdSegment(line.salesOrderLineId)}`}
                                    className="num"
                                    inputMode="decimal"
                                    value={line.quantity}
                                    disabled={disabled}
                                    onChange={(e) => {
                                        const lines = draft.lines.map(
                                            (item, idx) =>
                                                idx === i
                                                    ? {
                                                          ...item,
                                                          quantity:
                                                              e.target.value,
                                                      }
                                                    : item,
                                        )
                                        onChange({ ...draft, lines })
                                    }}
                                />
                            </div>
                        </div>
                    )
                })}
            </section>
            <section className="space-y-3">
                <div className="grid gap-4 sm:grid-cols-2">
                    <div className="space-y-1.5">
                        <Label htmlFor="fulfillment-operations-service-form-result">
                            履约结果
                            <span className="text-destructive">*</span>
                        </Label>
                        <OptionCombobox
                            id="fulfillment-operations-service-form-result"
                            value={draft.result || null}
                            onValueChange={(next) =>
                                onChange({
                                    ...draft,
                                    result: (next ?? "") as
                                        | ServiceFulfillmentResultCode
                                        | "",
                                })
                            }
                            options={SERVICE_RESULT_OPTIONS}
                            allowClear={false}
                            required
                            disabled={disabled}
                            aria-label="履约结果"
                            placeholder="请选择成功或失败"
                        />
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="fulfillment-operations-service-form-service-time">
                            服务时间
                            <span className="text-destructive">*</span>
                        </Label>
                        <DateTimeRangeLocalPicker
                            id="fulfillment-operations-service-form-service-time"
                            value={{
                                from: draft.startedAt || undefined,
                                to: draft.endedAt || undefined,
                            }}
                            disabled={disabled}
                            showTimeZone={false}
                            placeholder="选择开始到结束时间"
                            onValueChange={(next) =>
                                onChange({
                                    ...draft,
                                    startedAt: next?.from ?? "",
                                    endedAt: next?.to ?? "",
                                })
                            }
                        />
                    </div>
                    <div className="space-y-1.5 sm:col-span-2">
                        <Label htmlFor="fulfillment-operations-service-form-service-location">
                            服务地点
                            <span className="text-destructive">*</span>
                        </Label>
                        <Input
                            id="fulfillment-operations-service-form-service-location"
                            value={draft.serviceLocation}
                            disabled={disabled}
                            placeholder="客户现场或安装地址"
                            onChange={(e) =>
                                onChange({
                                    ...draft,
                                    serviceLocation: e.target.value,
                                })
                            }
                        />
                    </div>
                </div>
            </section>

            <section className="space-y-3">
                <div
                    className="space-y-1.5"
                    id="fulfillment-operations-service-form-evidence"
                >
                    <Label htmlFor="fulfillment-operations-service-form-evidence-input">
                        图片凭证
                        <span className="text-destructive">*</span>
                    </Label>
                    <FileUpload
                        maxFileSize={5 * 1024 * 1024}
                        selectedDescription={fileUploadText.pendingSubmit}
                        idPrefix="fulfillment-operations-service-form-evidence"
                        accept="image/jpeg,image/png,image/webp,.jpg,.jpeg,.png,.webp"
                        multiple={false}
                        disabled={disabled}
                        density="compact"
                        label="上传现场图片"
                        description="支持 JPG、PNG、WebP，单张不超过 5 MB"
                        presentation="card"
                        selectedFiles={
                            draft.evidenceFile ? [draft.evidenceFile] : []
                        }
                        onFilesSelected={(files) => {
                            const file = files[0]
                            onChange({
                                ...draft,
                                evidenceFile: file,
                                evidenceAttachmentId: file
                                    ? SERVICE_EVIDENCE_PENDING_REFERENCE
                                    : "",
                            })
                        }}
                        onFileRemove={() =>
                            onChange({
                                ...draft,
                                evidenceFile: undefined,
                                evidenceAttachmentId: "",
                            })
                        }
                    />
                </div>
                <div className="space-y-1.5">
                    <Label htmlFor="fulfillment-operations-service-form-completion-note">
                        完成说明
                        <span className="text-destructive">*</span>
                    </Label>
                    <Textarea
                        id="fulfillment-operations-service-form-completion-note"
                        value={draft.completionNote}
                        disabled={disabled}
                        rows={3}
                        placeholder={
                            failed
                                ? "例如：客户不在现场，未能完成安装"
                                : "例如：已上门安装并完成现场验收"
                        }
                        onChange={(e) =>
                            onChange({
                                ...draft,
                                completionNote: e.target.value,
                            })
                        }
                    />
                </div>
            </section>
        </div>
    )
}

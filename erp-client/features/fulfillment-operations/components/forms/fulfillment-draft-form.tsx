"use client"

import type { Ref } from "react"
import type { FulfillmentDeliveryFormHandle } from "./fulfillment-delivery-form"

import type {
    FulfillmentDraft,
    FulfillmentOperationType,
    FulfillmentOperation,
} from "@/features/fulfillment-operations/types"

import {
    QuantityValue,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
} from "@/components/business"
import {
    RESULT_LABEL,
    SERVICE_RESULT_LABEL,
} from "@/features/fulfillment-operations/types"
import { toAutomationIdSegment } from "@/lib/automation-id"

/**
 * 切到下一条时把光标放在「第一个真的要动手填的框」上。
 * 入库的数量是带出来的，聚焦后全选即可直接改写；
 * 仓发/直发的物流单号是空的；服务先选成功或失败。
 */
export const FIRST_INPUT_ID: Record<FulfillmentOperationType, string> = {
    RECEIPT: "fulfillment-operations-receipt-form-received-quantity-0",
    WAREHOUSE_SHIP: "",
    SUPPLIER_DIRECT: "",
    ELECTRONIC: "fulfillment-operations-electronic-form-quantity-0",
    SERVICE: "fulfillment-operations-service-form-result",
}

export function getFirstInputId(operation: FulfillmentOperation): string {
    switch (operation.operationType) {
        case "RECEIPT": {
            const first = operation.lines[0] as
                | { purchaseRevisionLineId?: string }
                | undefined
            const segment = first?.purchaseRevisionLineId
                ? toAutomationIdSegment(first.purchaseRevisionLineId)
                : "0"
            return `fulfillment-operations-receipt-form-received-quantity-${segment}`
        }
        case "WAREHOUSE_SHIP":
        case "SUPPLIER_DIRECT": {
            const draft = operation.draft
            if (
                (draft.type === "WAREHOUSE_SHIP" ||
                    draft.type === "SUPPLIER_DIRECT") &&
                draft.packing &&
                draft.addressSnapshot
            ) {
                const parcel = draft.packing.packages[0]
                if (parcel)
                    return `fulfillment-packing-package-${toAutomationIdSegment(parcel.id)}-carrier`
                const destination = draft.addressSnapshot.destinations.find(
                    (row) => !row.pending_address && row.items.length,
                )
                return destination
                    ? `fulfillment-packing-${toAutomationIdSegment(destination.key)}-${toAutomationIdSegment(destination.items[0].delivery_line_id)}-quantity`
                    : "fulfillment-packing-form"
            }
            const kind =
                operation.operationType === "WAREHOUSE_SHIP" ? "ship" : "direct"
            const line = operation.lines[0]
            return line
                ? `fulfillment-operations-${kind}-form-line-${toAutomationIdSegment(line.salesOrderLineId)}-${operation.lines.length === 1 ? "tracking-no" : "toggle"}`
                : ""
        }
        case "ELECTRONIC": {
            const first = operation.lines[0] as
                | { salesOrderLineId?: string }
                | undefined
            const segment = first?.salesOrderLineId
                ? toAutomationIdSegment(first.salesOrderLineId)
                : "0"
            return `fulfillment-operations-electronic-form-quantity-${segment}`
        }
        case "SERVICE":
            return "fulfillment-operations-service-form-result"
        default:
            return FIRST_INPUT_ID[operation.operationType] ?? ""
    }
}
import { FulfillmentDirectForm } from "./fulfillment-direct-form"
import { FulfillmentElectronicForm } from "./fulfillment-electronic-form"
import { FulfillmentReceiptForm } from "./fulfillment-receipt-form"
import { FulfillmentServiceForm } from "./fulfillment-service-form"
import { FulfillmentShipForm } from "./fulfillment-ship-form"

/**
 * 按作业类型分派受控表单。
 * 草稿是可辨识联合，分派后各表单拿到收窄类型，不再各自 narrow。
 * Delivery 为 NO_APPROVAL，仓发/直发只走业务表单，不接入审批区。
 * ElectronicDelivery 为 NO_APPROVAL，电子交付只走业务表单，不接入审批区。
 * ServiceFulfillment 为 NO_APPROVAL，服务履约只走业务表单，不接入审批区。
 * CustomerAcceptance 为 NO_APPROVAL，本页不处理客户验收草稿，也不接入审批区。
 */
export function FulfillmentDraftForm({
    operation,
    draft,
    onChange,
    disabled,
    deliveryRef,
    embeddedInTask,
    inspectorMode,
    fullPageHref,
}: {
    operation: FulfillmentOperation
    draft: FulfillmentDraft
    onChange: (d: FulfillmentDraft) => void
    disabled?: boolean
    deliveryRef?: Ref<FulfillmentDeliveryFormHandle>
    embeddedInTask?: boolean
    inspectorMode?: boolean
    fullPageHref?: string
}) {
    switch (draft.type) {
        case "RECEIPT":
            return (
                <FulfillmentReceiptForm
                    operation={operation}
                    draft={draft}
                    onChange={onChange}
                    disabled={disabled}
                />
            )
        case "WAREHOUSE_SHIP":
            return (
                <FulfillmentShipForm
                    ref={deliveryRef}
                    operation={operation}
                    draft={draft}
                    onChange={onChange}
                    disabled={disabled}
                    embeddedInTask={embeddedInTask}
                    inspectorMode={inspectorMode}
                    fullPageHref={fullPageHref}
                />
            )
        case "SUPPLIER_DIRECT":
            return (
                <FulfillmentDirectForm
                    ref={deliveryRef}
                    operation={operation}
                    draft={draft}
                    onChange={onChange}
                    disabled={disabled}
                    embeddedInTask={embeddedInTask}
                    inspectorMode={inspectorMode}
                    fullPageHref={fullPageHref}
                />
            )
        case "ELECTRONIC":
            return (
                <FulfillmentElectronicForm
                    operation={operation}
                    draft={draft}
                    onChange={onChange}
                    disabled={disabled}
                />
            )
        case "SERVICE":
            return (
                <FulfillmentServiceForm
                    operation={operation}
                    draft={draft}
                    onChange={onChange}
                    disabled={disabled}
                />
            )
    }
}

export function FulfillmentDraftReadOnly({
    operation,
    draft,
}: {
    operation: FulfillmentOperation
    draft: FulfillmentDraft
}) {
    const delivery =
        draft.type === "WAREHOUSE_SHIP" || draft.type === "SUPPLIER_DIRECT"
            ? draft
            : undefined
    const note = "evidenceNote" in draft ? draft.evidenceNote : undefined
    return (
        <section
            aria-label="履约明细"
            className="flex flex-col gap-4 text-body-compact"
        >
            <WorkspaceFactGroup title="履约明细">
                <ul className="divide-y divide-border/60">
                    {operation.lines.map((line) => {
                        const receipt =
                            draft.type === "RECEIPT"
                                ? draft.lines.find(
                                      (item) =>
                                          item.purchaseRevisionLineId ===
                                          line.purchaseRevisionLineId,
                                  )
                                : undefined
                        const saved =
                            draft.type !== "RECEIPT"
                                ? draft.lines.find(
                                      (item) =>
                                          item.salesOrderLineId ===
                                          line.salesOrderLineId,
                                  )
                                : undefined
                        return (
                            <li
                                key={line.lineId}
                                className="flex flex-col gap-1 py-2.5 first:pt-0 last:pb-0"
                            >
                                <div className="flex flex-wrap items-baseline justify-between gap-2">
                                    <span className="font-medium text-foreground">
                                        {line.itemName}
                                    </span>
                                    <span className="num text-xs text-muted-foreground">
                                        待处理{" "}
                                        <QuantityValue
                                            value={line.remainingQuantity}
                                            unit={line.unitName}
                                        />
                                    </span>
                                </div>
                                {receipt ? (
                                    <p className="num text-xs text-muted-foreground">
                                        实收{" "}
                                        <QuantityValue
                                            value={receipt.receivedQuantity}
                                            unit={line.unitName}
                                        />{" "}
                                        · 合格{" "}
                                        <QuantityValue
                                            value={receipt.qualifiedQuantity}
                                            unit={line.unitName}
                                        />{" "}
                                        · 不合格{" "}
                                        <QuantityValue
                                            value={receipt.rejectedQuantity}
                                            unit={line.unitName}
                                        />
                                    </p>
                                ) : null}
                                {saved ? (
                                    <p className="num text-xs text-muted-foreground">
                                        已填数量{" "}
                                        <QuantityValue
                                            value={saved.quantity}
                                            unit={line.unitName}
                                        />
                                    </p>
                                ) : null}
                                {receipt?.evidenceNote ? (
                                    <p className="text-xs text-muted-foreground">
                                        {receipt.evidenceNote}
                                    </p>
                                ) : null}
                                {saved &&
                                "evidenceNote" in saved &&
                                typeof saved.evidenceNote === "string" &&
                                saved.evidenceNote ? (
                                    <p className="text-xs text-muted-foreground">
                                        {saved.evidenceNote}
                                    </p>
                                ) : null}
                            </li>
                        )
                    })}
                </ul>
            </WorkspaceFactGroup>
            {draft.type === "ELECTRONIC" ? (
                <WorkspaceFactGroup title="电子交付信息" divider>
                    <WorkspaceFactGrid columns={3}>
                        <WorkspaceFactItem
                            label="接收方"
                            value={draft.recipientMasked || "—"}
                        />
                        <WorkspaceFactItem
                            label="交付结果"
                            value={RESULT_LABEL[draft.result]}
                        />
                        {note ? (
                            <WorkspaceFactItem
                                label="凭证说明"
                                value={note}
                                span="full"
                            />
                        ) : null}
                    </WorkspaceFactGrid>
                </WorkspaceFactGroup>
            ) : null}
            {draft.type === "SERVICE" ? (
                <WorkspaceFactGroup title="服务完成信息" divider>
                    <WorkspaceFactGrid columns={3}>
                        <WorkspaceFactItem
                            label="服务地点"
                            value={draft.serviceLocation || "—"}
                        />
                        <WorkspaceFactItem
                            label="服务结果"
                            value={
                                draft.result
                                    ? SERVICE_RESULT_LABEL[draft.result]
                                    : "—"
                            }
                        />
                        {draft.completionNote ? (
                            <WorkspaceFactItem
                                label="完成说明"
                                value={draft.completionNote}
                                span="full"
                            />
                        ) : null}
                    </WorkspaceFactGrid>
                </WorkspaceFactGroup>
            ) : null}
            {draft.type !== "ELECTRONIC" && draft.type !== "SERVICE" && note ? (
                <WorkspaceFactGroup title="补充说明" divider>
                    <p className="text-body-compact whitespace-pre-wrap text-foreground">
                        {note}
                    </p>
                </WorkspaceFactGroup>
            ) : null}
            {delivery?.addressSnapshot?.destinations.map((destination) => {
                const parcels =
                    delivery.packing?.packages.filter(
                        (parcel) => parcel.destination_key === destination.key,
                    ) ?? []
                return (
                    <WorkspaceFactGroup
                        key={destination.key}
                        title={
                            destination.recipient
                                ? `收货地址 · ${destination.recipient}`
                                : "收货地址"
                        }
                        divider
                    >
                        <WorkspaceFactGrid columns={3}>
                            <WorkspaceFactItem
                                label="收件人"
                                value={destination.recipient || "—"}
                            />
                            <WorkspaceFactItem
                                label="联系电话"
                                value={destination.phone || "—"}
                                numeric
                                selectable
                            />
                            <WorkspaceFactItem
                                label="收货地址"
                                value={destination.address || "—"}
                                span="full"
                            />
                            {parcels.length > 0 ? (
                                <WorkspaceFactItem label="物流包裹" span="full">
                                    <ul className="space-y-1">
                                        {parcels.map((parcel) => (
                                            <li key={parcel.id} className="num">
                                                {parcel.carrier || "物流"} ·{" "}
                                                {parcel.tracking_no || "—"}
                                            </li>
                                        ))}
                                    </ul>
                                </WorkspaceFactItem>
                            ) : null}
                        </WorkspaceFactGrid>
                    </WorkspaceFactGroup>
                )
            })}
            {!delivery?.packing?.packages.length &&
            delivery?.trackingEntries?.length ? (
                <WorkspaceFactGroup title="已登记物流" divider>
                    <ul className="space-y-1">
                        {delivery.trackingEntries.map((entry) => (
                            <li
                                key={`${entry.salesOrderLineId}:${entry.carrier}:${entry.trackingNo}`}
                                className="num text-body-compact"
                            >
                                {entry.carrier || "物流单号"} ·{" "}
                                {entry.trackingNo}
                            </li>
                        ))}
                    </ul>
                </WorkspaceFactGroup>
            ) : null}
        </section>
    )
}

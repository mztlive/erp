/**
 * W08 采购单 · 后端 wire 对象 → 前端契约视图映射。
 * 契约形状保持 features/purchase-orders/types.ts 与 queries.ts 不变；
 * 缺口登记见 docs/dev-plan/p4-evidence/F4.md。
 */

import type {
    PurchaseChangeOrderSummary,
    PurchaseCreationBasis,
    PurchaseOrderCenterView,
    PurchaseOrderListItem,
    PurchaseSourceUpdateView,
} from "@/features/purchase-orders/types"
import {
    PO_STATUS_LABEL,
    PO_STATUS_TONE,
    PURCHASE_EXPENSE_CATEGORY_LABEL,
    REVIEW_STATUS_LABEL,
    type PurchaseExpenseCategory,
    type PurchaseExpenseDetail,
} from "@/features/purchase-orders/types"
import {
    mapPurchaseChangeOrderApproval,
    purchaseChangeOrderStatusLabel,
    purchaseChangeOrderStatusTone,
} from "@/features/purchase-orders/lib/purchase-change-order-approval"
import { mapPurchaseOrderApproval } from "@/features/purchase-orders/lib/purchase-order-approval"
import { mapSourceImpactReasons } from "@/features/purchase-orders/lib/source-impact"
import { compactFixed, compareDecimal, sumFixed } from "@/lib/fixed-decimal"
import { mapPurchaseSourceSalesOrder } from "./purchase-source-sales-mapping"
import {
    deriveAllowedActions,
    fromBackendReviewStatus,
    fromBackendStatus,
    mapFulfillment,
    mapPurchaseType,
    parsePaymentTermSnapshot,
    paymentTermLabel,
    progressDisplay,
    secsToIso,
} from "./purchase-order-status"
import type {
    BackendBasis,
    BackendCenter,
    BackendExpenseDetail,
    BackendListItem,
    BackendPurchaseChangeOrder,
    BackendPurchaseSourceUpdate,
} from "./purchase-order-wire-types"

/** 费用行内容映射；类别未知时归为其他。 */
export function mapExpenseDetail(
    expense: BackendExpenseDetail | null | undefined,
): PurchaseExpenseDetail | undefined {
    if (!expense) return undefined
    const category = (
        expense.category in PURCHASE_EXPENSE_CATEGORY_LABEL
            ? expense.category
            : "other"
    ) as PurchaseExpenseCategory
    return {
        expenseLineId: expense.expense_line_id,
        category,
        description: expense.description,
        salesOrderLineId: expense.sales_order_line_id ?? undefined,
    }
}

/** 费用行展示名：类别与说明；历史费用行缺少内容时显示「费用」。 */
export function expenseLineName(expense: PurchaseExpenseDetail | undefined) {
    return expense
        ? `${PURCHASE_EXPENSE_CATEGORY_LABEL[expense.category]}：${expense.description}`
        : "费用"
}

/** 从明细中取最早的预计交付日（YYYY-MM-DD 字典序即时间序）。 */
function earliestExpectedDate(
    lines: readonly { expectedDeliveryDate?: string }[],
): string | undefined {
    let earliest: string | undefined
    for (const line of lines) {
        const value = line.expectedDeliveryDate?.trim()
        if (!value) continue
        if (!earliest || value < earliest) earliest = value
    }
    return earliest
}

/** 展示名称缺失或误填为关联主键时，保留明确的可读占位。 */
function readableName(
    value: string | null | undefined,
    objectId: string | null | undefined,
    fallback: string,
): string {
    const name = value?.trim()
    return name && name !== objectId?.trim() ? name : fallback
}

export function mapListItem(row: BackendListItem): PurchaseOrderListItem {
    const status = fromBackendStatus(row.status)
    const reviewStatus = fromBackendReviewStatus(row.review_status, status)
    const overSettled =
        compareDecimal(row.payable_over_settled_total ?? "0", "0", 2) > 0
    const overInvoiced =
        compareDecimal(row.payable_over_invoiced_total ?? "0", "0", 2) > 0
    return {
        purchaseOrderId: row.id,
        purchaseNo: row.purchase_no || undefined,
        draftLabel:
            status === "DRAFT"
                ? row.purchase_no?.trim()
                    ? `草稿 · ${row.purchase_no.trim()}`
                    : "采购草稿"
                : undefined,
        revisionNo: undefined,
        status,
        statusLabel: PO_STATUS_LABEL[status],
        statusTone: PO_STATUS_TONE[status],
        reviewStatus,
        reviewLabel: REVIEW_STATUS_LABEL[reviewStatus],
        salesOrderId: row.sales_order_id,
        salesOrderNo: row.sales_order_no,
        salesOwnerName: row.sales_owner_name?.trim() || undefined,
        customerName: row.customer_name?.trim() || undefined,
        supplierId: row.supplier_id,
        supplierName: readableName(
            row.supplier_name,
            row.supplier_id,
            "供应商名称未提供",
        ),
        purchaseType: mapPurchaseType(String(row.purchase_type)),
        fulfillmentResponsibility: mapFulfillment(
            String(row.fulfillment_responsibility),
        ),
        paymentTermCode: row.payment_term_code ?? "",
        paymentTermLabel: paymentTermLabel(row.payment_term_code ?? ""),
        ownerUserId: row.owner_user_id ?? undefined,
        ownerName: readableName(
            row.owner_name,
            row.owner_user_id,
            "负责人名称未提供",
        ),
        grossAmount: row.gross_amount ?? "0",
        netAmount: row.net_amount ?? "0",
        taxAmount: row.tax_amount ?? "0",
        costMasked: false,
        paymentProgress: overSettled
            ? "超付待退"
            : progressDisplay(row.payment_progress, "payment"),
        invoiceProgress: overInvoiced
            ? "超收待进项红票"
            : progressDisplay(row.invoice_progress, "invoice"),
        fulfillmentProgress: progressDisplay(
            row.fulfillment_progress,
            "fulfillment",
        ),
        payableOverSettledTotal: row.payable_over_settled_total,
        payableOverInvoicedTotal: row.payable_over_invoiced_total,
        // 缺口：后端列表无先款门禁
        paymentGate: "NOT_APPLICABLE" as const,
        expectedDate: undefined,
        updatedAt: secsToIso(row.created_at),
        allowedActions: deriveAllowedActions(status),
        actionBlockers: [],
    }
}

function sumOptionalQuantities(
    values: readonly (string | null | undefined)[],
): string | undefined {
    const present = values.filter(
        (value): value is string =>
            typeof value === "string" && value.trim().length > 0,
    )
    if (present.length === 0) return undefined
    try {
        return compactFixed(sumFixed(present, { maxScale: 6, outputScale: 6 }))
    } catch {
        return undefined
    }
}

function isPositiveQtyText(value: string | null | undefined): boolean {
    if (!value?.trim()) return false
    try {
        return compareDecimal(value.trim(), "0", 6) > 0
    } catch {
        return false
    }
}

/**
 * 结合采购单聚合 `fulfillment_progress` 与实际行级履约事实（含供应商直发已发/剩余数量）
 * 推导准确的履约进度，避免直发履约已发货/已验收后仍误显「未开始」。
 */
function resolveFulfillmentOverview(center: BackendCenter): {
    progressCode: string
    progressLabel: string
    progressTone: "success" | "info" | "neutral"
    inboundQty: string
    shippedQty: string
    remainingQty: string
} {
    const quantities = center.fulfillment_quantities ?? []
    const responsibility = mapFulfillment(
        String(center.fulfillment_responsibility),
    )
    const inboundQty =
        sumOptionalQuantities(
            quantities.map((line) => line.inbound_quantity),
        ) ?? "—"
    const shippedQty =
        sumOptionalQuantities(
            quantities.map((line) => line.shipped_quantity),
        ) ?? "—"
    const remainingQty =
        sumOptionalQuantities(
            quantities.map((line) => line.remaining_quantity),
        ) ?? "—"

    let progressCode = (center.fulfillment_progress ?? "NONE").toUpperCase()
    if (progressCode === "NONE" && quantities.length > 0) {
        const progressed =
            responsibility === "SUPPLIER_DIRECT"
                ? quantities.some((line) =>
                      isPositiveQtyText(line.shipped_quantity),
                  )
                : quantities.some(
                      (line) =>
                          isPositiveQtyText(line.inbound_quantity) ||
                          isPositiveQtyText(line.shipped_quantity),
                  )
        if (progressed) {
            const allCompleted = quantities.every((line) => {
                if (!line.remaining_quantity?.trim()) return false
                try {
                    return (
                        compareDecimal(
                            line.remaining_quantity.trim(),
                            "0",
                            6,
                        ) <= 0
                    )
                } catch {
                    return false
                }
            })
            progressCode = allCompleted ? "COMPLETED" : "PARTIAL"
        }
    }

    const progressLabel = progressDisplay(progressCode, "fulfillment")
    const progressTone =
        progressCode === "COMPLETED"
            ? "success"
            : progressCode === "PARTIAL"
              ? "info"
              : "neutral"

    return {
        progressCode,
        progressLabel,
        progressTone,
        inboundQty,
        shippedQty,
        remainingQty,
    }
}

/**
 * 把对象中心 wire 转成详情视图，并映射只读审批投影。
 *
 * 缺省审批结构保持 undefined，不得补默认审批人或节点。
 */
export function mapCenter(center: BackendCenter): PurchaseOrderCenterView {
    const status = fromBackendStatus(center.status)
    const reviewStatus = fromBackendReviewStatus(center.review_status, status)
    const contentSource =
        center.content_source === "SUBMISSION" ||
        center.content_source === "REVISION"
            ? center.content_source
            : "DRAFT"

    const sourceSalesOrder = mapPurchaseSourceSalesOrder(
        center.source_sales_order,
    )
    const salesLines = new Map(
        sourceSalesOrder?.lines.map((line) => [
            line.salesOrderRevisionLineId,
            line,
        ]),
    )
    const salesLineIdsByPurchaseLine = new Map(
        center.allocations?.map((allocation) => [
            allocation.purchase_order_revision_line_id,
            allocation.sales_order_revision_line_id,
        ]),
    )
    const returnQuantitiesByLine = new Map(
        center.line_return_quantities?.map((line) => [line.line_id, line]),
    )

    const lines = (center.lines ?? []).map((line) => {
        const salesLineId =
            line.sales_order_revision_line_id ??
            salesLineIdsByPurchaseLine.get(line.line_id)
        const salesLine = salesLineId ? salesLines.get(salesLineId) : undefined
        const expense = mapExpenseDetail(line.expense)
        const returnQuantities = returnQuantitiesByLine.get(line.line_id)
        return {
            lineId: line.line_id,
            lineType:
                line.line_type === "LOGISTICS_FEE"
                    ? ("LOGISTICS_FEE" as const)
                    : ("ITEM_SERVICE" as const),
            procurementConfirmationLineId:
                line.procurement_confirmation_line_id ?? undefined,
            inquiryQuoteSource: line.inquiry_quote_source ?? undefined,
            itemName:
                line.product_name ??
                (line.line_type === "LOGISTICS_FEE"
                    ? expenseLineName(expense)
                    : "采购明细"),
            itemSku: line.specification ?? undefined,
            skuId: line.sku_id ?? undefined,
            quantity: line.quantity ?? undefined,
            returnedQuantity: returnQuantities?.returned_quantity,
            netEffectiveQuantity: returnQuantities?.net_effective_quantity,
            unit: line.base_unit_code ?? undefined,
            unitName: line.unit_name?.trim() || undefined,
            unitCostGross: line.unit_cost_gross ?? "0",
            inputTaxRate: line.input_tax_rate ?? "0",
            grossAmount: line.gross_amount ?? "0",
            netAmount: line.net_amount ?? "0",
            taxAmount: line.tax_amount ?? "0",
            expectedDeliveryDate: line.expected_delivery_date ?? undefined,
            deliveryAllocations: line.delivery_allocations ?? [],
            salesOrderLineId: line.sales_order_line_id ?? undefined,
            logisticsFeeReason: undefined,
            salesAllocationLabel: salesLine
                ? `销售明细 ${salesLine.lineNo}`
                : line.sales_order_submission_line_id
                  ? "已关联销售明细"
                  : undefined,
            salesUnitPriceGross:
                line.line_type === "LOGISTICS_FEE"
                    ? undefined
                    : salesLine?.unitPriceGross,
            expense,
            expenseOccurrence: line.expense_occurrence
                ? {
                      occurredOn: line.expense_occurrence.occurred_on,
                      confirmedBy: line.expense_occurrence.confirmed_by,
                      evidenceAttachmentId:
                          line.expense_occurrence.evidence_attachment_id,
                      grossAmount: line.expense_occurrence.gross_amount,
                  }
                : undefined,
        }
    })

    const fulfillmentOverview = resolveFulfillmentOverview(center)
    const fulfillmentLabel = fulfillmentOverview.progressLabel
    const approval = mapPurchaseOrderApproval(center.approval)
    const summary = center.payable_summary
    const payableSummary = summary
        ? {
              payableAccountId: summary.payable_account_id,
              payableOpenAmount: summary.payable_open_amount,
              paidAllocatedAmount: summary.paid_allocated_amount,
              overSettledTotal: summary.over_settled_total ?? "0",
              returnRefundAvailableTotal: summary.return_refund_available_total,
              purchaseInvoiceAllocatedAmount:
                  summary.purchase_invoice_allocated_amount,
              overInvoicedTotal: summary.over_invoiced_total ?? "0",
          }
        : undefined
    const overSettled =
        compareDecimal(payableSummary?.overSettledTotal ?? "0", "0", 2) > 0
    const overInvoiced =
        compareDecimal(payableSummary?.overInvoicedTotal ?? "0", "0", 2) > 0
    const hasActiveChange = (center.changes ?? []).some(
        (change) =>
            change.status === "DRAFT" ||
            change.status === "IN_APPROVAL" ||
            change.status === "REJECTED",
    )

    return {
        identity: {
            purchaseOrderId: center.id,
            purchaseNo: center.purchase_no || undefined,
            draftLabel:
                status === "DRAFT"
                    ? center.purchase_no?.trim()
                        ? `草稿 · ${center.purchase_no.trim()}`
                        : "采购草稿"
                    : undefined,
            status,
            statusLabel: PO_STATUS_LABEL[status],
            statusTone: PO_STATUS_TONE[status],
            reviewStatus,
            reviewLabel: REVIEW_STATUS_LABEL[reviewStatus],
            lockVersion: center.version,
            currentSubmissionId: center.current_submission_id ?? undefined,
            currentRevisionId: center.current_revision_id ?? undefined,
            revisionNo: center.revision_no ?? undefined,
            subjectHash: center.current_submission_id ?? undefined,
        },
        header: {
            salesOrderId: center.sales_order_id,
            salesOrderNo: center.sales_order_no,
            supplierId: center.supplier_id,
            supplierSnapshot: readableName(
                center.supplier_name,
                center.supplier_id,
                "供应商名称未提供",
            ),
            purchaseType: mapPurchaseType(String(center.purchase_type)),
            fulfillmentResponsibility: mapFulfillment(
                String(center.fulfillment_responsibility),
            ),
            paymentTermCode: center.payment_term_code,
            paymentTermLabel: paymentTermLabel(center.payment_term_code),
            ownerUserId: center.owner_user_id,
            ownerName: readableName(
                center.owner_name,
                center.owner_user_id,
                "负责人名称未提供",
            ),
            targetWarehouseId: center.target_warehouse_id ?? undefined,
            targetWarehouseName: center.target_warehouse_name ?? undefined,
            submittedBy: undefined,
            submittedAt: undefined,
            expectedDate: earliestExpectedDate(lines),
            createdAt: center.created_at
                ? secsToIso(center.created_at)
                : undefined,
            creationBasisId: undefined,
        },
        progress: {
            payment: overSettled
                ? "超付待退"
                : progressDisplay(center.payment_progress, "payment"),
            invoice: overInvoiced
                ? "超收待进项红票"
                : progressDisplay(center.invoice_progress, "invoice"),
            fulfillment: fulfillmentLabel,
            // 缺口：对象中心无 prepayment_gate 投影
            prepaymentGate: {
                state: "NOT_APPLICABLE",
                message:
                    "暂无法确认预付款要求，请刷新后重试；如仍失败，请联系财务或支持人员。",
                required: "0",
                allocated: "0",
                gap: "0",
                updatedAt: secsToIso(center.created_at),
            },
        },
        currentContent: {
            source: contentSource,
            version: center.revision_no ?? center.version,
            subjectHash: center.current_submission_id ?? undefined,
            lines,
            totals: {
                gross: center.totals?.gross ?? "0",
                net: center.totals?.net ?? "0",
                tax: center.totals?.tax ?? "0",
            },
            costMasked: false,
        },
        allocations: (center.allocations ?? []).map((a, index) => ({
            lineId: a.purchase_order_revision_line_id,
            salesOrderLineLabel: `销售分配 ${index + 1}`,
            allocatedQuantity: a.allocated_quantity,
        })),
        sourceSalesOrder,
        sourceUpdate: mapPurchaseSourceUpdate(center.source_update),
        pendingDirectReturnNumbers: center.pending_direct_return_numbers,
        delivery: center.delivery
            ? {
                  priceBasis: center.delivery.price_basis,
                  lines: center.delivery.lines.map((line) => ({
                      salesOrderLineId: line.sales_order_line_id,
                      templateName: line.template_name ?? undefined,
                      freightExtra: line.freight_extra,
                      freightPending: line.freight_pending,
                      waiver: line.waiver
                          ? {
                                reason: line.waiver.reason,
                                waivedBy: line.waiver.waived_by,
                                waivedAt: new Date(
                                    line.waiver.waived_at * 1000,
                                ).toISOString(),
                            }
                          : undefined,
                  })),
              }
            : undefined,
        payableSummary,
        returnRefundRecords: (center.return_refund_records ?? []).map(
            (record) => ({
                id: record.id,
                refundNo: record.refund_no,
                supplierPaymentId: record.supplier_payment_id,
                amount: record.amount,
                settlementMode: record.settlement_mode,
                status: record.status,
                createdAt:
                    typeof record.created_at === "number"
                        ? secsToIso(record.created_at)
                        : record.created_at,
            }),
        ),
        fulfillmentSummary: {
            progressLabel: fulfillmentOverview.progressLabel,
            progressTone: fulfillmentOverview.progressTone,
            inboundQty: fulfillmentOverview.inboundQty,
            shippedQty: fulfillmentOverview.shippedQty,
            remainingQty: fulfillmentOverview.remainingQty,
        },
        apiExecutions: center.api_executions?.map((execution) => ({
            orderId: execution.order_id,
            orderNo: execution.order_no,
            // 旧响应只在履约单存在时返回业务单号，兼容先升级客户端的部署顺序。
            detailAvailable:
                execution.detail_available ??
                execution.order_no.trim().length > 0,
            stage: execution.stage,
            blocker: execution.blocker,
            currentOrderCount: execution.current_order_count,
            confirmedOrderCount: execution.confirmed_order_count,
        })),
        apiExecutionFunds: center.api_execution_funds?.map((funds) => ({
            executionGroupId: funds.execution_group_id,
            status: funds.status,
            reconciliationRequired: funds.reconciliation_required,
            approvedAmount: funds.approved_amount,
            reservedAmount: funds.reserved_amount,
            verifiedDebitAmount: funds.verified_debit_amount,
            settledAmount: funds.settled_amount,
            returnedAmount: funds.returned_amount,
            pendingReturnAmount: funds.pending_return_amount,
        })),
        fulfillmentQuantities: center.fulfillment_quantities?.map((line) => ({
            lineId: line.line_id,
            productName: line.product_name,
            unit: line.unit,
            orderedQuantity: line.ordered_quantity,
            inboundQuantity: line.inbound_quantity,
            shippedQuantity: line.shipped_quantity,
            remainingQuantity: line.remaining_quantity,
            blocker: line.blocker,
        })),
        changes: (center.changes ?? []).map((c) => ({
            changeId: c.change_id,
            label: c.reason || "采购变更",
            statusLabel: purchaseChangeOrderStatusLabel(c.status),
            tone: purchaseChangeOrderStatusTone(c.status),
            baseRevisionNo: undefined,
            createdAt: c.created_at ? secsToIso(c.created_at) : undefined,
        })),
        workflow: [],
        approval,
        allowedActions: Array.from(
            new Set([
                ...deriveAllowedActions(status).filter(
                    (action) => !hasActiveChange || action !== "START_CHANGE",
                ),
                ...(approval?.allowedActions ?? []),
            ]),
        ),
        actionBlockers: hasActiveChange
            ? [
                  {
                      action: "START_CHANGE",
                      code: "CHANGE_IN_PROGRESS",
                      message: "已有进行中的采购变更，请先处理现有变更。",
                  },
              ]
            : [],
        fieldVisibility: {},
    }
}

/**
 * 把采购变更单 wire 转成页面摘要，只透传服务端审批投影。
 *
 * @param row 列表行或详情。
 */
export function mapPurchaseChangeOrder(
    row: BackendPurchaseChangeOrder,
): PurchaseChangeOrderSummary {
    return {
        id: row.id,
        purchaseOrderId: row.purchase_order_id,
        statusLabel: purchaseChangeOrderStatusLabel(row.status),
        statusTone: purchaseChangeOrderStatusTone(row.status),
        statusCode: row.status,
        version: row.version,
        reason: row.reason,
        baseRevisionId: row.base_revision_id,
        createdAt: secsToIso(row.created_at),
        approval: mapPurchaseChangeOrderApproval(row.approval),
        coverageEffects: (row.coverage_effects ?? []).map((effect) => ({
            salesOrderLineId: effect.sales_order_line_id,
            lineNo: effect.line_no,
            itemName: effect.item_name,
            baseQuantity: effect.base_quantity,
            targetQuantity: effect.target_quantity,
            salesQuantity: effect.sales_quantity,
            otherCoveredQuantity: effect.other_covered_quantity,
            gapQuantity: effect.gap_quantity,
            excessQuantity: effect.excess_quantity,
        })),
    }
}

export function mapBasis(basis: BackendBasis): PurchaseCreationBasis {
    const sourceType =
        basis.source_type === "EXISTING_STOCK" ? "EXISTING_STOCK" : "PURCHASE"
    const paymentTerm = parsePaymentTermSnapshot(
        basis.payment_term_code || "POSTPAY_NET30",
    )
    return {
        basisId: basis.basis_id,
        sourceType,
        inquirySource: basis.inquiry_source ?? undefined,
        hasSourceInquiry: basis.has_source_inquiry ?? false,
        recommendationReason: basis.recommendation_reason ?? undefined,
        workItemId: basis.work_item_id,
        salesOrderId: basis.sales_order_id,
        salesOrderNo: basis.sales_order_no,
        customerName: basis.customer_name,
        contractNumber: basis.contract_no ?? undefined,
        salesOwnerName: basis.sales_owner_name ?? undefined,
        salesOrderRevisionId: basis.sales_order_revision_id,
        supplierId: basis.supplier_id,
        supplierName: readableName(
            basis.supplier_name,
            basis.supplier_id,
            "供应商名称未提供",
        ),
        stockBalanceId: basis.stock_balance_id ?? undefined,
        warehouseId: basis.warehouse_id ?? undefined,
        warehouseName: basis.warehouse_id
            ? readableName(
                  basis.warehouse_name,
                  basis.warehouse_id,
                  "仓库名称未提供",
              )
            : basis.warehouse_name?.trim() || undefined,
        sourceAvailableQuantity: basis.source_available_quantity ?? undefined,
        purchaseType: mapPurchaseType(basis.purchase_type ?? "PHYSICAL"),
        fulfillmentResponsibility: mapFulfillment(
            basis.fulfillment_responsibility ?? "WAREHOUSE",
        ),
        paymentTermCode:
            sourceType === "EXISTING_STOCK"
                ? ""
                : basis.payment_term_code || "POSTPAY_NET30",
        paymentTermLabel:
            sourceType === "EXISTING_STOCK"
                ? "不适用"
                : paymentTerm.paymentTerm,
        businessCategory:
            sourceType === "EXISTING_STOCK"
                ? undefined
                : basis.business_category?.trim() ||
                  paymentTerm.businessCategory ||
                  undefined,
        priceBasis: basis.price_basis ?? undefined,
        lines: (basis.lines ?? []).map((line) => {
            const salesQuantity = String(
                line.sales_quantity ?? line.confirmed_quantity ?? "0",
            )
            const coveredQuantity = String(line.covered_quantity ?? "0")
            const remainingQuantity = String(
                line.remaining_quantity ?? line.confirmed_quantity ?? "0",
            )
            return {
                salesOrderLineId: line.sales_order_line_id,
                salesOrderRevisionLineId: line.sales_order_revision_line_id,
                salesPrices: line.sales_prices ?? undefined,
                itemName: line.product_name ?? "关联销售明细",
                itemSku: line.specification ?? undefined,
                salesQuantity,
                coveredQuantity,
                remainingQuantity,
                maxCreateQuantity: String(
                    line.max_create_quantity ?? remainingQuantity,
                ),
                unit: line.unit ?? "",
                quantityScale: line.quantity_scale,
                unitCostGross: String(line.latest_cost_gross ?? "0"),
                inputTaxRate: String(line.input_tax_rate ?? "0"),
                expectedDeliveryDate: line.expected_delivery_date ?? "",
                deliveryAllocations: line.delivery_allocations ?? [],
                assignedDeliveryAllocations:
                    line.assigned_delivery_allocations ?? [],
                delivery: {
                    templateName: line.delivery_template_name ?? undefined,
                    regionTerms: Object.fromEntries(
                        (line.delivery_terms ?? []).map((item) => [
                            item.region_code,
                            item.term,
                        ]),
                    ),
                    warehouseTerms: (line.warehouse_delivery_terms ?? []).map(
                        (item) => ({
                            warehouseId: item.warehouse_id,
                            regionName: item.region_name,
                            term: item.term,
                        }),
                    ),
                    bulkMinimumOrderQuantity:
                        line.bulk_minimum_order_quantity ?? undefined,
                    supplierOfferingId: line.supplier_offering_id ?? undefined,
                },
                salesDeliveryDeadline:
                    line.sales_delivery_deadline ??
                    line.expected_delivery_date ??
                    "",
                salesAllocationLabel: `销售明细 ${line.sales_line_no}`,
            }
        }),
        estimatedGross: basis.estimated_gross ?? "0",
        consumed: false,
    }
}

/** 映射来源依据提示；服务端未返回时保持缺省。 */
function mapPurchaseSourceUpdate(
    update: BackendPurchaseSourceUpdate | null | undefined,
): PurchaseSourceUpdateView | undefined {
    if (!update) return undefined
    return {
        returnHandling: update.return_handling ?? undefined,
        affected: update.affected,
        awaitingSubmission: update.awaiting_submission ?? false,
        recordVersion: update.record_version ?? undefined,
        blocksPayment: update.blocks_payment,
        reasons: mapSourceImpactReasons(update.reasons),
        purchaseSalesRevisionNo: update.purchase_sales_revision_no ?? undefined,
        currentSalesRevisionNo: update.current_sales_revision_no ?? undefined,
        salesRevisionOutdated: update.sales_revision_outdated,
        lastResolutionLabel: update.last_resolution_label ?? undefined,
        lastMaintainNote: update.last_maintain_note ?? undefined,
    }
}

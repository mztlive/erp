/**
 * W06 客户验收 — 进度推导、批次草稿、提交校验。
 * 无 React 依赖。分配合计必须等于通过数量（与后端守恒一致）。
 */

import type { ValidationIssue } from "@/components/business"
import {
    FULFILLMENT_TYPE_LABEL,
    type AcceptanceDraftLine,
    type AcceptanceEligibleFact,
    type AcceptanceSalesLineGroup,
} from "@/features/sales-orders/lib/acceptance-types"
import {
    compactFixed,
    compareDecimal,
    normalizeFixed,
    parseDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"

const QUANTITY_SCALE = 6
export const ACCEPTANCE_REASON_MAX_BYTES = 512

export type FormalResultState =
    | {
          kind: "post"
          status: "succeeded" | "unknown" | "failed"
          title: string
          description: string
          reference?: string
          facts: Array<{ label: string; value: string }>
          remainingEligibleCount?: number
      }
    | {
          kind: "reverse"
          status: "succeeded" | "failed"
          title: string
          description: string
          reference?: string
          facts: Array<{ label: string; value: string }>
      }

export type AcceptanceStuckKind = "done" | "accept" | "deliver" | "exception"

export type AcceptanceLineProgress = {
    salesOrderLineId: string
    lineNo: number
    itemSnapshot: string
    unitCode: string
    unitName?: string
    requiredQuantity: string
    deliveredQuantity: string
    acceptedQuantity: string
    pendingQuantity: string
    pendingFacts: AcceptanceEligibleFact[]
    fulfillmentFacts?: AcceptanceEligibleFact[]
    stuckKind: AcceptanceStuckKind
    stuckLabel: string
}

export type AcceptanceOrderProgress = {
    lines: AcceptanceLineProgress[]
    requiredQuantity: string
    deliveredQuantity: string
    acceptedQuantity: string
    pendingQuantity: string
    unitCode: string | null
    unitName?: string
    pendingFactCount: number
}

export type AcceptanceBatchDraft = {
    fact: AcceptanceEligibleFact
    qty: string
}

export type AcceptanceBatchSelection = Map<string, AcceptanceBatchDraft>

export function compareQty(left: string, right: string): -1 | 0 | 1 {
    try {
        return compareDecimal(left, right, QUANTITY_SCALE)
    } catch {
        return 0
    }
}

export function isPositiveQty(value: string): boolean {
    return compareQty(value, "0") > 0
}

export function formatQty(value: string): string {
    try {
        return compactFixed(
            normalizeFixed(value, {
                maxScale: QUANTITY_SCALE,
                outputScale: QUANTITY_SCALE,
                allowNegative: true,
            }),
        )
    } catch {
        return "0"
    }
}

function sumQty(values: readonly string[]): string {
    return compactFixed(
        sumFixed(values, {
            maxScale: QUANTITY_SCALE,
            outputScale: QUANTITY_SCALE,
            allowNegative: true,
        }),
    )
}

export function qtyWithUnit(quantity: string, unitName?: string): string {
    const qty = formatQty(quantity)
    return unitName ? `${qty} ${unitName}` : qty
}

export function acceptanceFactUnit(
    fact: AcceptanceEligibleFact,
    line: Pick<AcceptanceSalesLineGroup, "unitCode" | "unitName">,
    names: ReadonlyMap<string, string>,
): AcceptanceEligibleFact {
    return {
        ...fact,
        unitName:
            names.get(fact.unitCode.trim()) ??
            (fact.unitCode === line.unitCode ? line.unitName : undefined),
    }
}

export function todayLocalDateTimeInput(): string {
    const d = new Date()
    const pad = (n: number) => String(n).padStart(2, "0")
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`
}

export function formatOccurredAt(iso: string): string {
    try {
        return new Intl.DateTimeFormat("zh-CN", {
            dateStyle: "medium",
            timeStyle: "short",
            timeZone: "Asia/Shanghai",
        }).format(new Date(iso))
    } catch {
        return iso
    }
}

export function passQuantity(draft: AcceptanceBatchDraft): string {
    return formatQty(draft.qty)
}

export function isSinglePiece(quantity: string): boolean {
    return isPositiveQty(quantity) && compareQty(quantity, "1") <= 0
}

export function defaultBatchDraft(
    fact: AcceptanceEligibleFact,
): AcceptanceBatchDraft {
    return {
        fact,
        qty: fact.eligibleQuantity,
    }
}

export function pendingAsPassSelection(
    salesLines: AcceptanceSalesLineGroup[],
): AcceptanceBatchSelection {
    const next: AcceptanceBatchSelection = new Map()
    for (const fact of pendingFactsOf(salesLines)) {
        next.set(fact.fulfillmentLineId, defaultBatchDraft(fact))
    }
    return next
}

export function buildDraftLines(
    selected: AcceptanceBatchSelection,
): AcceptanceDraftLine[] {
    const bySalesLine = new Map<
        string,
        {
            accepted: string[]
            allocations: AcceptanceDraftLine["allocations"]
        }
    >()

    for (const draft of selected.values()) {
        const passed = passQuantity(draft)
        if (!isPositiveQty(passed)) continue
        const lineId = draft.fact.salesOrderLineId
        const current = bySalesLine.get(lineId) ?? {
            accepted: [],
            allocations: [],
        }
        current.accepted.push(passed)
        current.allocations.push({
            fulfillmentLineId: draft.fact.fulfillmentLineId,
            fulfillmentFactType: draft.fact.fulfillmentFactType,
            allocatedQuantity: passed,
        })
        bySalesLine.set(lineId, current)
    }

    const lines: AcceptanceDraftLine[] = []
    for (const [salesOrderLineId, line] of bySalesLine) {
        lines.push({
            salesOrderLineId,
            acceptedQuantity: sumQty(line.accepted),
            reason: "",
            allocations: line.allocations,
        })
    }
    return lines
}

export function collectValidationIssues(
    selected: AcceptanceBatchSelection,
): ValidationIssue[] {
    const issues: ValidationIssue[] = []
    if (selected.size === 0) {
        issues.push({
            id: "no-source",
            label: "交付批次",
            message: "请至少选择一条待验收的交付记录",
            targetId: "acceptance-register-list",
        })
        return issues
    }

    for (const draft of selected.values()) {
        const factId = draft.fact.fulfillmentLineId
        if (!isPositiveQty(draft.qty)) {
            issues.push({
                id: `qty-zero-${factId}`,
                label: draft.fact.fulfillmentNo,
                message: "本次验收通过数量必须大于 0",
                targetId: `batch-qty-${factId}`,
            })
        }
        if (compareQty(draft.qty, draft.fact.eligibleQuantity) > 0) {
            issues.push({
                id: `qty-cap-${factId}`,
                label: draft.fact.fulfillmentNo,
                message: `不能超过待验 ${qtyWithUnit(draft.fact.eligibleQuantity, draft.fact.unitName)}`,
                targetId: `batch-qty-${factId}`,
            })
        }
    }
    return issues
}

function sumFactQty(
    facts: AcceptanceEligibleFact[],
    pick: (fact: AcceptanceEligibleFact) => string,
): string {
    return sumQty(facts.map(pick))
}

function stuckForLine(input: {
    required: string
    delivered: string
    accepted: string
    pending: string
    pendingFacts: AcceptanceEligibleFact[]
}): { kind: AcceptanceStuckKind; label: string } {
    const { required, delivered, accepted, pending, pendingFacts } = input
    if (isPositiveQty(pending)) {
        if (pendingFacts.length === 1) {
            const fact = pendingFacts[0]
            return {
                kind: "accept",
                label: `${typeLabel(fact)} ${fact.fulfillmentNo} 待验 ${formatQty(fact.eligibleQuantity)}`,
            }
        }
        const types = uniqueTypes(pendingFacts)
        return {
            kind: "accept",
            label: `待验 ${pendingFacts.length} 批${types ? ` · ${types}` : ""}`,
        }
    }
    if (compareQty(delivered, required) < 0) {
        const remaining = subtractFixed(required, delivered, {
            maxScale: QUANTITY_SCALE,
            outputScale: QUANTITY_SCALE,
        })
        return {
            kind: "deliver",
            label: `还差 ${formatQty(remaining)} 未交付`,
        }
    }
    if (compareQty(accepted, required) < 0) {
        return { kind: "exception", label: "售后处理中" }
    }
    return { kind: "done", label: "已完成" }
}

function typeLabel(fact: AcceptanceEligibleFact): string {
    return FULFILLMENT_TYPE_LABEL[fact.fulfillmentFactType]
}

function uniqueTypes(facts: AcceptanceEligibleFact[]): string {
    return [...new Set(facts.map(typeLabel))].join("/")
}

export function buildLineProgress(
    group: AcceptanceSalesLineGroup,
): AcceptanceLineProgress {
    const pendingFacts = group.fulfillmentFacts.filter((fact) =>
        isPositiveQty(fact.eligibleQuantity),
    )
    const required = formatQty(group.requiredQuantity)
    const delivered = sumFactQty(
        group.fulfillmentFacts,
        (fact) => fact.netSuccessfulQuantity,
    )
    const accepted = sumFactQty(
        group.fulfillmentFacts,
        (fact) => fact.netAcceptedAllocatedQuantity,
    )
    const pending = sumFactQty(pendingFacts, (fact) => fact.eligibleQuantity)
    const stuck = stuckForLine({
        required,
        delivered,
        accepted,
        pending,
        pendingFacts,
    })
    return {
        salesOrderLineId: group.salesOrderLineId,
        lineNo: group.lineNo,
        itemSnapshot: group.itemSnapshot,
        unitCode: group.unitCode,
        unitName: group.unitName,
        requiredQuantity: required,
        fulfillmentFacts: group.fulfillmentFacts,
        deliveredQuantity: delivered,
        acceptedQuantity: accepted,
        pendingQuantity: pending,
        pendingFacts,
        stuckKind: stuck.kind,
        stuckLabel: stuck.label,
    }
}

export function buildOrderProgress(
    salesLines: AcceptanceSalesLineGroup[],
): AcceptanceOrderProgress {
    const lines = salesLines
        .map(buildLineProgress)
        .sort((a, b) => a.lineNo - b.lineNo)
    const units = new Set(lines.map((line) => line.unitCode).filter(Boolean))
    const unitCode = units.size === 1 ? ([...units][0] ?? null) : null
    const sum = (pick: (line: AcceptanceLineProgress) => string) =>
        sumQty(lines.map(pick))
    return {
        lines,
        requiredQuantity: sum((line) => line.requiredQuantity),
        deliveredQuantity: sum((line) => line.deliveredQuantity),
        acceptedQuantity: sum((line) => line.acceptedQuantity),
        pendingQuantity: sum((line) => line.pendingQuantity),
        unitCode,
        unitName: unitCode
            ? lines.find((line) => line.unitCode === unitCode && line.unitName)
                  ?.unitName
            : undefined,
        pendingFactCount: lines.reduce(
            (count, line) => count + line.pendingFacts.length,
            0,
        ),
    }
}

export function pendingFactsOf(
    salesLines: AcceptanceSalesLineGroup[],
): AcceptanceEligibleFact[] {
    return salesLines.flatMap((line) =>
        line.fulfillmentFacts.filter((fact) =>
            isPositiveQty(fact.eligibleQuantity),
        ),
    )
}

export function registerableSalesLines(
    salesLines: readonly AcceptanceSalesLineGroup[],
): AcceptanceSalesLineGroup[] {
    return salesLines.filter((line) => pendingFactsOf([line]).length > 0)
}

export type AcceptanceConfirmLine = {
    fulfillmentLineId: string
    itemLabel: string
    fulfillmentLabel: string
    resultText: string
    resultTone: "success"
    isReship?: boolean
}

const OPAQUE_ID =
    /^(?:[0-9a-f]{24,}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i

const PREFIXED_OPAQUE_ID =
    /^(?:DLV|FH|GRN|SF|DN|PR|ED|PO|SO|CG)-[0-9a-f]{24,}$/i

const OPAQUE_ACCEPTANCE_NO =
    /^(?:REV-)*(?:YS-|CA-)?(?:[0-9a-f]{20,}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i

/**
 * 可读验收单号才上屏。幂等键切片、对象 id、连续 REV- 前缀都不展示。
 */
export function visibleAcceptanceNo(value: string | null | undefined): string {
    const trimmed = value?.trim() ?? ""
    if (
        !trimmed ||
        OPAQUE_ID.test(trimmed) ||
        PREFIXED_OPAQUE_ID.test(trimmed) ||
        OPAQUE_ACCEPTANCE_NO.test(trimmed)
    ) {
        return ""
    }
    return trimmed
}

/**
 * 确认层回显：每个已勾选批次拆成品名、交付方式和本次通过数量。
 */
export function acceptanceConfirmLines(
    selected: AcceptanceBatchSelection,
): AcceptanceConfirmLine[] {
    return [...selected.values()]
        .sort((left, right) => {
            if (left.fact.lineNo !== right.fact.lineNo) {
                return left.fact.lineNo - right.fact.lineNo
            }
            return left.fact.itemSnapshot.localeCompare(
                right.fact.itemSnapshot,
                "zh",
            )
        })
        .map((draft) => ({
            fulfillmentLineId: draft.fact.fulfillmentLineId,
            itemLabel: draft.fact.itemSnapshot,
            fulfillmentLabel: visibleFulfillmentLabel(draft.fact),
            resultText: `通过 ${qtyWithUnit(passQuantity(draft), draft.fact.unitName)}`,
            resultTone: "success",
            isReship: draft.fact.isReship,
        }))
}

export function visibleFulfillmentLabel(fact: AcceptanceEligibleFact): string {
    const type = FULFILLMENT_TYPE_LABEL[fact.fulfillmentFactType]
    const documentNo = fact.fulfillmentNo.trim()
    if (
        !documentNo ||
        OPAQUE_ID.test(documentNo) ||
        PREFIXED_OPAQUE_ID.test(documentNo)
    ) {
        return type
    }
    return `${type} ${documentNo}`
}

export type AcceptanceBatchIssue = {
    id: string
    factId?: string
    field?: "qty" | "line"
    label: string
    message: string
}

/** 面向登记表单的完整批次校验（小数合法性、正数与剩余额度上限）。 */
export function collectBatchRegisterIssues(
    selected: AcceptanceBatchSelection,
): AcceptanceBatchIssue[] {
    const issues: AcceptanceBatchIssue[] = []
    if (selected.size === 0) {
        issues.push({
            id: "no-source",
            label: "交付批次",
            message: "请至少保留一条待验收的交付记录",
        })
        return issues
    }

    const validDrafts: AcceptanceBatchSelection = new Map(selected)
    for (const [factId, draft] of selected) {
        const label = draft.fact.itemSnapshot || draft.fact.fulfillmentNo
        try {
            parseDecimal(draft.qty, { maxScale: QUANTITY_SCALE })
        } catch {
            validDrafts.delete(factId)
            issues.push({
                id: `syntax-qty-${factId}`,
                factId,
                field: "qty",
                label,
                message: "本次验收数量请填写最多 6 位小数的正数",
            })
        }
    }

    for (const issue of collectValidationIssues(validDrafts)) {
        if (issue.id === "no-source" && selected.size > 0) continue
        const fieldMatch = issue.targetId?.match(/^batch-(qty)-(.+)$/)
        if (fieldMatch) {
            const [, field, factId] = fieldMatch
            issues.push({
                id: issue.id,
                factId,
                field: field as "qty",
                label: issue.label,
                message: issue.message,
            })
            continue
        }
        issues.push({
            id: issue.id,
            label: issue.label,
            message: issue.message,
        })
    }

    return issues
}

/** 检测用户是否对默认“全部纳入且全部通过”的预填批次做过任何修改。 */
export function isSelectionModifiedFromDefault(
    selected: AcceptanceBatchSelection,
    pendingFacts: readonly AcceptanceEligibleFact[],
): boolean {
    if (selected.size !== pendingFacts.length) return true
    for (const fact of pendingFacts) {
        const draft = selected.get(fact.fulfillmentLineId)
        if (!draft) return true
        if (compareQty(draft.qty, fact.eligibleQuantity) !== 0) return true
    }
    return false
}

export type DeliveryFilterOption = {
    value: string
    label: string
    count: number
}

/** 按交付单号聚合待验批次，用于大单按车/按单快速筛选。 */
export function buildDeliveryFilterOptions(
    facts: readonly AcceptanceEligibleFact[],
): DeliveryFilterOption[] {
    const groups = new Map<string, { labelPrefix: string; count: number }>()
    for (const fact of facts) {
        const key = fact.fulfillmentNo.trim()
        if (!key) continue
        const existing = groups.get(key)
        if (existing) {
            existing.count += 1
        } else {
            groups.set(key, {
                labelPrefix: visibleFulfillmentLabel(fact),
                count: 1,
            })
        }
    }
    return [...groups.entries()].map(([value, entry]) => ({
        value,
        label: `${entry.labelPrefix}（${entry.count} 批）`,
        count: entry.count,
    }))
}

/** 匹配商品名称、交付单号、履约方式或物流快递单号。 */
export function matchesFactSearch(
    fact: AcceptanceEligibleFact,
    query: string,
): boolean {
    const keyword = query.trim().toLocaleLowerCase()
    if (!keyword) return true
    const tracking = (fact.trackingEntries ?? [])
        .filter((entry) => entry.salesOrderLineId === fact.salesOrderLineId)
        .map((entry) => `${entry.carrier ?? ""} ${entry.trackingNo}`)
        .join(" ")
    const haystack =
        `${fact.itemSnapshot} ${fact.fulfillmentNo} ${FULFILLMENT_TYPE_LABEL[fact.fulfillmentFactType]} ${tracking}`.toLocaleLowerCase()
    return haystack.includes(keyword)
}

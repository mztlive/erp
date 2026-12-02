"use client"

import * as React from "react"
import {
    ClipboardPasteIcon,
    MapPinIcon,
    PlusIcon,
    TruckIcon,
    UploadIcon,
} from "lucide-react"
import {
    DetailFormGrid,
    DetailWorkspaceSection,
    detailWorkspaceStyles,
} from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { toast } from "@/components/ui/toast"
import { SellableSkuSelectDialog } from "@/features/sales-orders/components/sellable-sku-select-dialog"
import type { SellableSkuPick } from "@/features/sales-orders/lib/sellable-sku-pick"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compactFixed, sumFixed } from "@/lib/fixed-decimal"
import { useRouter } from "@/lib/navigation"
import { hasPermission } from "@/lib/permissions"
import { useWorkspaceDirtyState } from "@/lib/workspace-form-guard"
import { inquiryPath } from "../api"
import { useInquiryCommand } from "../hooks/use-inquiry-command"
import {
    applyUnifiedAddressToLines,
    lineHasOccupiedAllocation,
    summarizeInquiryDelivery,
    type InquiryAddressInput,
} from "../lib/demand-delivery-pool"
import type { DemandFormValues } from "../lib/demand-form"
import {
    isLineQuantityValid,
    isLineReferencePriceValid,
    summarizeDemand,
    type DemandSummary,
} from "../lib/demand-summary"
import { inquiryDateSeconds } from "../lib/format"
import {
    inquiryStorageKey,
    readInquiryLocalValue,
    writeInquiryLocalValue,
} from "../lib/local-draft"
import type { InquiryLine, SalesInquiry } from "../types"
import {
    InquiryDemandBatchTermsPopover,
    type BatchDemandTermsPatch,
} from "./inquiry-demand-batch-terms-popover"
import { InquiryDemandDetails } from "./inquiry-demand-details"
import {
    InquiryDemandLines,
    type DeliverySheetRequest,
} from "./inquiry-demand-lines"
import { InquiryDemandPasteDialog } from "./inquiry-demand-paste-dialog"
import { InquiryDueDateBatchBar } from "./inquiry-due-date-batch-bar"
import { InquiryProgress } from "./inquiry-progress"
import { InquiryUnifiedAddressDialog } from "./inquiry-unified-address-dialog"

export type InquiryDemandEditorHandle = {
    save: () => void
    reset: () => void
}

export type InquiryDemandEditorStatus = {
    dirty: boolean
    saving: boolean
    disabled: boolean
    lineCount: number
    pendingDeliveryCount: number
    canSave: boolean
    customerId: string
    deadlineAt: number
    pricedLineCount: number
    referenceTotal: string | null
}

type DemandRevision = {
    onCancel: () => void
    onSubmitted: () => void
}

type EditorMeta = DemandSummary & {
    customerId: string
    deadlineAt: number
}

function toEditorMeta(values: DemandFormValues): EditorMeta {
    const summary = summarizeDemand(values)
    return {
        ...summary,
        customerId: values.customer_id,
        deadlineAt: values.deadline_at,
    }
}

function sameEditorMeta(a: EditorMeta, b: EditorMeta): boolean {
    return (
        a.lineCount === b.lineCount &&
        a.physicalCount === b.physicalCount &&
        a.readyDeliveryCount === b.readyDeliveryCount &&
        a.pendingDeliveryCount === b.pendingDeliveryCount &&
        a.overAllocatedCount === b.overAllocatedCount &&
        a.missingDueDateCount === b.missingDueDateCount &&
        a.invalidQuantityCount === b.invalidQuantityCount &&
        a.pricedLineCount === b.pricedLineCount &&
        a.referenceTotal === b.referenceTotal &&
        a.customerId === b.customerId &&
        a.deadlineAt === b.deadlineAt
    )
}

const EMPTY_INQUIRY_LINES: readonly InquiryLine[] = []

function validateRevisionReason({ value }: { value: string | undefined }) {
    if (!value?.trim()) return "请填写修改原因"
    if (value.trim().length > 2000) return "修改原因最多 2000 字"
    return undefined
}

function buildBaseValues(
    inquiry: SalesInquiry | undefined,
    copyFrom: SalesInquiry | undefined,
    userId: string,
): DemandFormValues {
    return {
        customer_id: inquiry?.customer_id ?? copyFrom?.customer_id ?? "",
        customer_name: inquiry?.customer_name ?? copyFrom?.customer_name ?? "",
        sales_owner_user_id: inquiry?.sales_owner_user_id ?? userId,
        business_org_unit_id: inquiry?.business_org_unit_id ?? "",
        deadline_at: inquiry?.deadline_at ?? 0,
        revision_reason: "",
        copied_from_inquiry_id: copyFrom?.id ?? null,
        draft:
            inquiry?.draft ??
            (copyFrom
                ? {
                      ...copyFrom.draft,
                      lines: copyFrom.draft.lines.map((line) => ({
                          ...line,
                          line_id: crypto.randomUUID(),
                          allocations: line.allocations.map((address) => ({
                              ...address,
                              allocation_id: crypto.randomUUID(),
                          })),
                      })),
                  }
                : { lines: [], note: "" }),
    }
}

function fromPick(pick: SellableSkuPick): InquiryLine {
    return {
        line_id: crypto.randomUUID(),
        sku_id: pick.skuId,
        sku_revision_id: pick.skuRevisionId,
        sku_code: pick.skuNo,
        product_name: pick.name,
        specification: pick.specificationLabel,
        unit_code: pick.baseUnitCode ?? "",
        quantity_scale: 6,
        quantity: "1",
        fulfillment_kind:
            pick.productKind === "OFFLINE_SERVICE"
                ? "service"
                : pick.productKind === "VIRTUAL"
                  ? "virtual"
                  : "physical",
        delivery_due_at: 0,
        delivery_terms: "",
        sales_reference_price_gross: null,
        allocations: [],
    }
}

function addPicks(
    lines: readonly InquiryLine[],
    picks: readonly SellableSkuPick[],
): InquiryLine[] {
    const next = [...lines]
    for (const pick of picks) {
        const matches = next.filter((line) => line.sku_id === pick.skuId)
        // 同一 SKU 有多条需求时，不能替销售选择交期或商业条件。
        if (matches.length !== 1) {
            next.push(fromPick(pick))
            continue
        }
        const line = matches[0]!
        let quantity: string
        try {
            quantity = compactFixed(
                sumFixed([line.quantity, "1"], {
                    maxScale: line.quantity_scale,
                    outputScale: line.quantity_scale,
                }),
            )
        } catch {
            throw new Error(
                `请先修正「${line.product_name}」的需求数量，再添加商品。`,
            )
        }
        next[next.indexOf(line)] = { ...line, quantity }
    }
    return next
}

export function InquiryDemandEditor({
    ref,
    inquiry,
    copyFrom,
    userId,
    permissions,
    onSaved,
    onImport,
    productActions,
    feeOwner,
    onDirtyChange,
    onStatusChange,
    revision,
    storageScope,
    externalSaveChrome = false,
    basicInfoCollapsed = false,
    onBasicInfoCollapsedChange,
}: {
    ref?: React.Ref<InquiryDemandEditorHandle>
    inquiry?: SalesInquiry
    copyFrom?: SalesInquiry
    userId: string
    permissions: readonly string[]
    onSaved: () => void
    onImport?: () => void
    productActions?: React.ReactNode
    feeOwner?: React.ReactNode
    onDirtyChange?: (dirty: boolean) => void
    onStatusChange?: (status: InquiryDemandEditorStatus) => void
    revision?: DemandRevision
    storageScope?: string
    /** 创建页由顶部吸顶 Chrome 承接唯一主动作，不再渲染页底重复保存条。 */
    externalSaveChrome?: boolean
    /** 创建页「专注表格」模式下折叠基本信息区以释放表格垂直视口。 */
    basicInfoCollapsed?: boolean
    onBasicInfoCollapsedChange?: (collapsed: boolean) => void
}) {
    const storageKey = inquiryStorageKey(
        userId,
        storageScope ??
            `${inquiry?.id ?? (copyFrom ? `new-from-${copyFrom.id}` : "new")}:demand`,
    )
    const [initial, setInitial] = React.useState<{
        values: DemandFormValues
        base_version: number
        restoredDirty: boolean
    } | null>(null)
    React.useEffect(() => {
        const stored = readInquiryLocalValue<{
            base_version: number
            values: DemandFormValues
        }>(storageKey)
        onDirtyChange?.(Boolean(stored))
        setInitial(
            stored
                ? { ...stored, restoredDirty: true }
                : {
                      base_version: inquiry?.version ?? 0,
                      restoredDirty: false,
                      values: buildBaseValues(inquiry, copyFrom, userId),
                  },
        )
        // 同一编辑对象的后台刷新不重建正在输入的表单。
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [storageKey])
    return initial ? (
        <DemandEditorContent
            ref={ref}
            key={storageKey}
            initial={initial.values}
            baseVersion={initial.base_version}
            restoredDirty={initial.restoredDirty}
            inquiry={inquiry}
            copyFrom={copyFrom}
            userId={userId}
            permissions={permissions}
            storageKey={storageKey}
            onSaved={onSaved}
            onImport={onImport}
            productActions={productActions}
            feeOwner={feeOwner}
            onDirtyChange={onDirtyChange}
            onStatusChange={onStatusChange}
            revision={revision}
            externalSaveChrome={externalSaveChrome}
            basicInfoCollapsed={basicInfoCollapsed}
            onBasicInfoCollapsedChange={onBasicInfoCollapsedChange}
        />
    ) : (
        <div className="py-6">
            <p
                role="status"
                className="text-body-compact text-muted-foreground"
            >
                正在恢复询价输入…
            </p>
        </div>
    )
}

function DemandEditorContent({
    ref,
    initial,
    baseVersion,
    restoredDirty,
    inquiry,
    copyFrom,
    userId,
    permissions,
    storageKey,
    onSaved,
    onImport,
    productActions,
    feeOwner,
    onDirtyChange,
    onStatusChange,
    revision,
    externalSaveChrome,
    basicInfoCollapsed,
    onBasicInfoCollapsedChange,
}: {
    ref?: React.Ref<InquiryDemandEditorHandle>
    initial: DemandFormValues
    baseVersion: number
    restoredDirty: boolean
    inquiry?: SalesInquiry
    copyFrom?: SalesInquiry
    userId: string
    permissions: readonly string[]
    storageKey: string
    onSaved: () => void
    onImport?: () => void
    productActions?: React.ReactNode
    feeOwner?: React.ReactNode
    onDirtyChange?: (dirty: boolean) => void
    onStatusChange?: (status: InquiryDemandEditorStatus) => void
    revision?: DemandRevision
    externalSaveChrome: boolean
    basicInfoCollapsed: boolean
    onBasicInfoCollapsedChange?: (collapsed: boolean) => void
}) {
    const router = useRouter()
    const command = useInquiryCommand(
        userId,
        inquiry?.id ??
            (initial.copied_from_inquiry_id
                ? `new-from-${initial.copied_from_inquiry_id}`
                : "new"),
    )
    const [pickerOpen, setPickerOpen] = React.useState(false)
    const [unifiedAddressOpen, setUnifiedAddressOpen] = React.useState(false)
    const [pasteOpen, setPasteOpen] = React.useState(false)
    const [pasteScope, setPasteScope] = React.useState<{
        lines: readonly InquiryLine[]
        isFiltered: boolean
    }>({ lines: initial.draft.lines, isFiltered: false })
    const [deliverySheetRequest, setDeliverySheetRequest] =
        React.useState<DeliverySheetRequest | null>(null)
    const filteredLinesRef = React.useRef<readonly InquiryLine[]>(
        initial.draft.lines,
    )

    const [failure, setFailure] = React.useState<string | null>(null)
    const [localFailure, setLocalFailure] = React.useState(false)
    const [saved, setSaved] = React.useState(false)
    const [dirty, setDirty] = React.useState(restoredDirty)
    const [selectedIds, setSelectedIds] = React.useState<Set<string>>(new Set())
    const [editorMeta, setEditorMeta] = React.useState<EditorMeta>(() =>
        toEditorMeta(initial),
    )

    const canSave =
        hasPermission(permissions, "sellable_sku:list") &&
        hasPermission(
            permissions,
            revision
                ? "sales_inquiry:reinquire"
                : inquiry
                  ? "sales_inquiry:update"
                  : "sales_inquiry:create",
        )
    const [editVersion, setEditVersion] = React.useState(baseVersion)
    const [formDefaults, setFormDefaults] = React.useState(initial)

    const mountedRef = React.useRef(true)
    const persistTimerRef = React.useRef<ReturnType<typeof setTimeout> | null>(
        null,
    )
    const pendingPersistRef = React.useRef<{
        base_version: number
        values: DemandFormValues
    } | null>(null)
    const metaTimerRef = React.useRef<ReturnType<typeof setTimeout> | null>(
        null,
    )
    const prevMetaQuickRef = React.useRef({
        lineCount: initial.draft.lines.length,
        customerId: initial.customer_id,
        deadlineAt: initial.deadline_at,
    })

    const cancelLocalPersist = React.useCallback(() => {
        if (persistTimerRef.current !== null) {
            clearTimeout(persistTimerRef.current)
            persistTimerRef.current = null
        }
        pendingPersistRef.current = null
    }, [])

    const flushLocalPersist = React.useCallback(() => {
        if (persistTimerRef.current !== null) {
            clearTimeout(persistTimerRef.current)
            persistTimerRef.current = null
        }
        const payload = pendingPersistRef.current
        if (!payload) return
        pendingPersistRef.current = null
        try {
            writeInquiryLocalValue(storageKey, payload)
            if (mountedRef.current) setLocalFailure(false)
        } catch {
            if (mountedRef.current) setLocalFailure(true)
        }
    }, [storageKey])

    const scheduleLocalPersist = React.useCallback(
        (values: DemandFormValues, version: number) => {
            pendingPersistRef.current = { base_version: version, values }
            if (persistTimerRef.current !== null) {
                clearTimeout(persistTimerRef.current)
            }
            persistTimerRef.current = setTimeout(() => {
                flushLocalPersist()
            }, 350)
        },
        [flushLocalPersist],
    )

    const cancelMetaTimer = React.useCallback(() => {
        if (metaTimerRef.current !== null) {
            clearTimeout(metaTimerRef.current)
            metaTimerRef.current = null
        }
    }, [])

    const applyEditorMetaImmediate = React.useCallback(
        (values: DemandFormValues) => {
            cancelMetaTimer()
            prevMetaQuickRef.current = {
                lineCount: values.draft.lines.length,
                customerId: values.customer_id,
                deadlineAt: values.deadline_at,
            }
            const next = toEditorMeta(values)
            setEditorMeta((prev) => (sameEditorMeta(prev, next) ? prev : next))
        },
        [cancelMetaTimer],
    )

    const scheduleEditorMeta = React.useCallback(
        (values: DemandFormValues) => {
            const quick = prevMetaQuickRef.current
            const structuralChanged =
                values.draft.lines.length !== quick.lineCount ||
                values.customer_id !== quick.customerId ||
                values.deadline_at !== quick.deadlineAt
            if (structuralChanged) {
                applyEditorMetaImmediate(values)
                return
            }
            cancelMetaTimer()
            metaTimerRef.current = setTimeout(() => {
                metaTimerRef.current = null
                const next = toEditorMeta(values)
                if (mountedRef.current) {
                    setEditorMeta((prev) =>
                        sameEditorMeta(prev, next) ? prev : next,
                    )
                }
            }, 180)
        },
        [applyEditorMetaImmediate, cancelMetaTimer],
    )

    React.useEffect(() => {
        mountedRef.current = true
        const onBeforeUnload = () => {
            flushLocalPersist()
        }
        window.addEventListener("beforeunload", onBeforeUnload)
        return () => {
            mountedRef.current = false
            window.removeEventListener("beforeunload", onBeforeUnload)
            cancelMetaTimer()
            flushLocalPersist()
        }
    }, [cancelMetaTimer, flushLocalPersist])

    const form = useAppForm({
        defaultValues: formDefaults,
        listeners: {
            onChange: ({ formApi }) => {
                setSaved(false)
                setDirty(true)
                onDirtyChange?.(true)
                const values = formApi.state.values
                scheduleEditorMeta(values)
                scheduleLocalPersist(values, editVersion)
            },
        },
        onSubmitInvalid: () => {
            if (!inquiry && !form.state.values.customer_id) {
                if (basicInfoCollapsed) onBasicInfoCollapsedChange?.(false)
                const target = document.getElementById("sales-inquiry-customer")
                target?.scrollIntoView({ block: "center", behavior: "smooth" })
                target?.focus({ preventScroll: true })
            }
        },
        onSubmit: async ({ value, formApi }) => {
            setFailure(null)
            flushLocalPersist()
            try {
                for (const line of value.draft.lines) {
                    const segment = toAutomationIdSegment(line.line_id)
                    if (!isLineQuantityValid(line)) {
                        const target = document.getElementById(
                            `sales-inquiry-line-${segment}-quantity`,
                        )
                        target?.scrollIntoView({
                            block: "center",
                            behavior: "smooth",
                        })
                        target?.focus({ preventScroll: true })
                        throw new Error(
                            `请修正「${line.product_name}」的需求数量（须大于 0）。`,
                        )
                    }
                    if (!isLineReferencePriceValid(line)) {
                        const target = document.getElementById(
                            `sales-inquiry-line-${segment}-reference-price`,
                        )
                        target?.scrollIntoView({
                            block: "center",
                            behavior: "smooth",
                        })
                        target?.focus({ preventScroll: true })
                        throw new Error(
                            `请修正「${line.product_name}」的销售价（非负数字，最多 4 位小数）。`,
                        )
                    }
                }
                const normalizedDraft = {
                    ...value.draft,
                    lines: value.draft.lines.map((line) => ({
                        ...line,
                        sales_reference_price_gross:
                            line.sales_reference_price_gross?.trim() || null,
                    })),
                }
                const normalizedValue: DemandFormValues = {
                    ...value,
                    draft: normalizedDraft,
                }
                if (revision && inquiry) {
                    if (!canSave) throw new Error("当前账号没有修改需求权限。")
                    if (inquiry.version !== editVersion)
                        throw new Error(
                            "询价已更新，请核对后从最新需求重新编辑。当前输入已保留。",
                        )
                    if (
                        !["awaiting_sales", "confirmed"].includes(
                            inquiry.status,
                        )
                    )
                        throw new Error(
                            "当前询价状态已变化，不能提交需求修改。输入已保留，请取消修改后核对当前状态。",
                        )
                    const reason = value.revision_reason?.trim() ?? ""
                    if (!reason || reason.length > 2000)
                        throw new Error("请填写修改原因，最多 2000 字。")
                    await command.run(
                        `${inquiryPath(false, inquiry.id)}/reinquire`,
                        {
                            expected_version: editVersion,
                            data: {
                                reason,
                                line_ids: [],
                                fee_ids: [],
                                concerns: "",
                                requirement: normalizedDraft,
                            },
                        },
                    )
                    cancelLocalPersist()
                    toast.add({
                        title: "已提交需求修改并重新询价",
                        type: "success",
                    })
                    return
                }
                if (!value.customer_id) {
                    if (basicInfoCollapsed) onBasicInfoCollapsedChange?.(false)
                    const target = document.getElementById(
                        "sales-inquiry-customer",
                    )
                    target?.scrollIntoView({
                        block: "center",
                        behavior: "smooth",
                    })
                    target?.focus({ preventScroll: true })
                    throw new Error("请选择客户后再创建询价草稿。")
                }
                const result = await command.run<{
                    inquiry_id?: string
                    id?: string
                    version?: number
                }>(
                    inquiryPath(false, inquiry?.id) + (inquiry ? "/draft" : ""),
                    inquiry
                        ? {
                              expected_version: editVersion,
                              deadline_at: value.deadline_at,
                              data: normalizedDraft,
                          }
                        : {
                              data: {
                                  customer_id: value.customer_id,
                                  customer_name: value.customer_name,
                                  sales_owner_user_id:
                                      value.sales_owner_user_id,
                                  business_org_unit_id:
                                      value.business_org_unit_id,
                                  deadline_at: value.deadline_at,
                                  copied_from_inquiry_id:
                                      value.copied_from_inquiry_id,
                                  draft: normalizedDraft,
                              },
                          },
                    inquiry ? "PUT" : "POST",
                )
                cancelLocalPersist()
                localStorage.removeItem(storageKey)
                if (result.version != null) setEditVersion(result.version)
                setSaved(true)
                setDirty(false)
                if (formApi.state.values === value) {
                    setFormDefaults(normalizedValue)
                    formApi.reset(normalizedValue)
                    applyEditorMetaImmediate(normalizedValue)
                }
                onDirtyChange?.(false)
                toast.add({
                    title: inquiry ? "需求已保存" : "询价草稿已创建",
                    type: "success",
                })
                const createdId = result.inquiry_id ?? result.id
                if (!inquiry && createdId)
                    router.replace(
                        `/sales/inquiries/${encodeURIComponent(createdId)}`,
                    )
                else onSaved()
            } catch (error) {
                setFailure(
                    getErrorMessage(error, "保存失败，请保留输入并重试。"),
                )
            }
        },
    })
    const busy = command.isPending || !command.ready || command.unresolved
    const saveDisabled =
        busy ||
        !canSave ||
        Boolean(
            revision &&
            inquiry &&
            (inquiry.version !== editVersion ||
                !["awaiting_sales", "confirmed"].includes(inquiry.status)),
        )

    const handleReset = React.useCallback(() => {
        cancelLocalPersist()
        try {
            localStorage.removeItem(storageKey)
        } catch {
            // 忽略本地清理异常，仍重置内存态表单。
        }
        const fresh = buildBaseValues(inquiry, copyFrom, userId)
        setFormDefaults(fresh)
        form.reset(fresh)
        setSelectedIds(new Set())
        setFailure(null)
        setLocalFailure(false)
        setSaved(false)
        setDirty(false)
        onDirtyChange?.(false)
        applyEditorMetaImmediate(fresh)
        toast.add({
            title: copyFrom ? "已恢复原询价内容" : "已清空未创建内容",
            type: "info",
        })
    }, [
        applyEditorMetaImmediate,
        cancelLocalPersist,
        copyFrom,
        form,
        inquiry,
        onDirtyChange,
        storageKey,
        userId,
    ])

    React.useImperativeHandle(
        ref,
        () => ({
            save: () => {
                if (!saveDisabled) void form.handleSubmit()
            },
            reset: handleReset,
        }),
        [form, handleReset, saveDisabled],
    )

    React.useEffect(() => {
        onStatusChange?.({
            dirty,
            saving: command.isPending,
            disabled: saveDisabled,
            lineCount: editorMeta.lineCount,
            pendingDeliveryCount: editorMeta.pendingDeliveryCount,
            canSave,
            customerId: editorMeta.customerId,
            deadlineAt: editorMeta.deadlineAt,
            pricedLineCount: editorMeta.pricedLineCount,
            referenceTotal: editorMeta.referenceTotal,
        })
    }, [
        canSave,
        command.isPending,
        dirty,
        editorMeta.customerId,
        editorMeta.deadlineAt,
        editorMeta.lineCount,
        editorMeta.pendingDeliveryCount,
        editorMeta.pricedLineCount,
        editorMeta.referenceTotal,
        onStatusChange,
        saveDisabled,
    ])

    // 新建与重询模式下由编辑器直接接入工作台脏离开拦截；
    // 已有询价编辑模式由父视图 InquirySalesView 统一接入。
    useWorkspaceDirtyState({
        dirty: (!inquiry || Boolean(revision)) && dirty,
        busy: command.isPending,
    })

    React.useEffect(() => {
        if (command.isPending) return
        if (
            revision &&
            inquiry &&
            command.resolution?.path ===
                `${inquiryPath(false, inquiry.id)}/reinquire`
        ) {
            cancelLocalPersist()
            try {
                localStorage.removeItem(storageKey)
            } catch {
                // 已提交成功，旧输入保持原版本，后续不可重复提交。
            }
            form.reset()
            setDirty(false)
            onDirtyChange?.(false)
            revision.onSubmitted()
            return
        }
        const result = command.resolution?.result as
            | { inquiry_id?: string; version?: number }
            | undefined
        const expectedPath =
            inquiryPath(false, inquiry?.id) + (inquiry ? "/draft" : "")
        if (
            command.resolution?.path !== expectedPath ||
            result?.version == null
        )
            return
        setEditVersion(result.version)
        if (!inquiry && result.inquiry_id && command.resolution?.replayed) {
            cancelLocalPersist()
            writeInquiryLocalValue(
                inquiryStorageKey(userId, `${result.inquiry_id}:demand`),
                { base_version: result.version, values: form.state.values },
            )
            localStorage.removeItem(storageKey)
            router.replace(
                `/sales/inquiries/${encodeURIComponent(result.inquiry_id)}`,
            )
        }
        // 仅自己的成功命令可更新本地编辑基准；外部刷新仍保留原版本并交由服务端冲突校验。
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [command.resolution, command.isPending])

    const linesDisabled = command.isPending || Boolean(revision && busy)

    const applyBatchDueDate = React.useCallback(
        (date: string) => {
            if (linesDisabled) return
            const dueAt = inquiryDateSeconds(date)
            if (!Number.isFinite(dueAt)) return
            const current = form.getFieldValue("draft.lines")
            const scoped = selectedIds.size > 0
            const targetCount = scoped
                ? current.filter((line) => selectedIds.has(line.line_id)).length
                : current.length
            if (!targetCount) return
            form.setFieldValue(
                "draft.lines",
                current.map((line) =>
                    !scoped || selectedIds.has(line.line_id)
                        ? { ...line, delivery_due_at: dueAt }
                        : line,
                ),
            )
            if (scoped) setSelectedIds(new Set())
            toast.add({
                title: scoped ? "已批量设置交付日" : "已统一设置交付日",
                description: `已将 ${targetCount} 项商品设为 ${date}。`,
                type: "success",
            })
        },
        [form, linesDisabled, selectedIds],
    )

    const applyBatchTerms = React.useCallback(
        (patch: BatchDemandTermsPatch) => {
            if (linesDisabled) return
            const current = form.getFieldValue("draft.lines")
            const scoped = selectedIds.size > 0
            const targetCount = scoped
                ? current.filter((line) => selectedIds.has(line.line_id)).length
                : current.length
            if (!targetCount) return
            form.setFieldValue(
                "draft.lines",
                current.map((line) => {
                    if (scoped && !selectedIds.has(line.line_id)) return line
                    return {
                        ...line,
                        ...(patch.fulfillment_kind !== undefined
                            ? { fulfillment_kind: patch.fulfillment_kind }
                            : {}),
                        ...(patch.delivery_terms !== undefined
                            ? { delivery_terms: patch.delivery_terms }
                            : {}),
                        ...(patch.quantity !== undefined
                            ? { quantity: patch.quantity }
                            : {}),
                    }
                }),
            )
            if (scoped) setSelectedIds(new Set())
            toast.add({
                title: scoped
                    ? "已批量设置交付条件与数量"
                    : "已统一设置交付条件与数量",
                description: `已更新 ${targetCount} 项商品配置。`,
                type: "success",
            })
        },
        [form, linesDisabled, selectedIds],
    )

    const applyUnifiedAddress = React.useCallback(
        (address: InquiryAddressInput) => {
            if (linesDisabled) return
            const current = form.getFieldValue("draft.lines")
            const scoped = selectedIds.size > 0
            const result = applyUnifiedAddressToLines(current, address, {
                inquiry,
                targetLineIds: scoped ? selectedIds : undefined,
            })
            if (result.appliedCount === 0) {
                toast.add({
                    title: "未更新任何实物商品",
                    description:
                        result.skippedOccupiedCount > 0
                            ? `所选范围含 ${result.skippedOccupiedCount} 项销售占用商品，不可批量替换地址。`
                            : "所选范围没有可配置的实物商品。",
                    type: "warning",
                })
                return
            }
            form.setFieldValue("draft.lines", result.nextLines)
            if (scoped) setSelectedIds(new Set())
            const skippedParts: string[] = []
            if (result.skippedOccupiedCount > 0) {
                skippedParts.push(
                    `跳过 ${result.skippedOccupiedCount} 项已占用地址商品`,
                )
            }
            if (result.skippedNonPhysicalCount > 0) {
                skippedParts.push(
                    `跳过 ${result.skippedNonPhysicalCount} 项非实物商品`,
                )
            }
            toast.add({
                title: scoped ? "已批量设置收货地址" : "已设置统一收货地址",
                description: `已应用到 ${result.appliedCount} 项实物商品${skippedParts.length > 0 ? `（${skippedParts.join("、")}）` : ""}。`,
                type: "success",
            })
        },
        [form, inquiry, linesDisabled, selectedIds],
    )

    const openPasteDialog = React.useCallback(
        (linesToPaste?: readonly InquiryLine[], isFiltered = false) => {
            const allLines = form.getFieldValue("draft.lines")
            setPasteScope({
                lines: linesToPaste ?? filteredLinesRef.current ?? allLines,
                isFiltered,
            })
            setPasteOpen(true)
        },
        [form],
    )

    const openAddressOverview = React.useCallback(() => {
        setDeliverySheetRequest((prev) => ({
            nonce: (prev?.nonce ?? 0) + 1,
            tab: "overview",
        }))
    }, [])

    const currentLinesForDialogs =
        unifiedAddressOpen || pasteOpen
            ? form.getFieldValue("draft.lines")
            : EMPTY_INQUIRY_LINES
    const unifiedTargetStats = React.useMemo(() => {
        const scopeLines =
            selectedIds.size > 0
                ? currentLinesForDialogs.filter((line) =>
                      selectedIds.has(line.line_id),
                  )
                : currentLinesForDialogs
        let physicalCount = 0
        let occupiedSkippedCount = 0
        let nonPhysicalSkippedCount = 0
        for (const line of scopeLines) {
            if (line.fulfillment_kind !== "physical") {
                nonPhysicalSkippedCount += 1
            } else if (lineHasOccupiedAllocation(inquiry, line)) {
                occupiedSkippedCount += 1
            } else {
                physicalCount += 1
            }
        }
        return {
            physicalCount,
            occupiedSkippedCount,
            nonPhysicalSkippedCount,
        }
    }, [currentLinesForDialogs, inquiry, selectedIds])

    const deliverySummary = React.useMemo(
        () =>
            unifiedAddressOpen
                ? summarizeInquiryDelivery(currentLinesForDialogs, inquiry)
                : null,
        [currentLinesForDialogs, inquiry, unifiedAddressOpen],
    )

    const statusAlerts = (
        <>
            {revision && inquiry && inquiry.version !== editVersion && (
                <Alert variant="warning">
                    <AlertDescription>
                        询价已更新，当前输入已保留。重新载入会清除本次商品和配送修改，请先核对并保留需要的内容。
                        <Button
                            id="sales-inquiry-revision-reload"
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={() => {
                                setEditVersion(inquiry.version)
                                const values = {
                                    ...form.state.values,
                                    draft: inquiry.draft,
                                }
                                setFormDefaults(values)
                                form.reset(values)
                                applyEditorMetaImmediate(values)
                                try {
                                    cancelLocalPersist()
                                    writeInquiryLocalValue(storageKey, {
                                        base_version: inquiry.version,
                                        values,
                                    })
                                    setLocalFailure(false)
                                } catch {
                                    setLocalFailure(true)
                                }
                                setFailure(null)
                            }}
                        >
                            从最新需求重新编辑
                        </Button>
                    </AlertDescription>
                </Alert>
            )}
            {command.unresolved && (
                <Alert variant="warning">
                    <AlertDescription>
                        上次提交结果尚待核对，当前输入已保留。
                        <Button
                            id="sales-inquiry-demand-recover"
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() =>
                                void command
                                    .recover()
                                    .then(() => onSaved())
                                    .catch((error) =>
                                        setFailure(getErrorMessage(error)),
                                    )
                            }
                        >
                            核对上次提交结果
                        </Button>
                    </AlertDescription>
                </Alert>
            )}
            {failure && (
                <Alert variant="destructive">
                    <AlertDescription>{failure}</AlertDescription>
                </Alert>
            )}
            {localFailure && (
                <Alert variant="warning">
                    <AlertDescription>
                        当前浏览器无法保存本地输入，请先保存询价后再离开页面。
                    </AlertDescription>
                </Alert>
            )}
        </>
    )

    const selectedCount = selectedIds.size
    const linesToolbar = (
        <>
            {productActions}
            {editorMeta.lineCount > 0 && (
                <>
                    <Button
                        id="sales-inquiry-unified-address-trigger"
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={detailWorkspaceStyles.subtleButton}
                        disabled={linesDisabled}
                        onClick={() => setUnifiedAddressOpen(true)}
                    >
                        <MapPinIcon
                            aria-hidden="true"
                            data-icon="inline-start"
                            className="size-3.5"
                        />
                        {selectedCount > 0 ? (
                            <>
                                批量设地址（
                                <span className="num">{selectedCount}</span>）
                            </>
                        ) : (
                            "统一设地址"
                        )}
                    </Button>
                    <InquiryDueDateBatchBar
                        count={selectedCount}
                        total={editorMeta.lineCount}
                        disabled={linesDisabled}
                        onApply={applyBatchDueDate}
                    />
                    <InquiryDemandBatchTermsPopover
                        count={selectedCount}
                        total={editorMeta.lineCount}
                        disabled={linesDisabled}
                        onApply={applyBatchTerms}
                    />
                    <Button
                        id="sales-inquiry-address-overview-open"
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={detailWorkspaceStyles.subtleButton}
                        disabled={linesDisabled}
                        onClick={openAddressOverview}
                    >
                        <TruckIcon
                            aria-hidden="true"
                            data-icon="inline-start"
                            className="size-3.5"
                        />
                        地址总览
                    </Button>
                    <Button
                        id="sales-inquiry-paste-open"
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={detailWorkspaceStyles.subtleButton}
                        disabled={linesDisabled}
                        onClick={() => {
                            const filtered = filteredLinesRef.current
                            openPasteDialog(
                                filtered,
                                filtered.length < editorMeta.lineCount,
                            )
                        }}
                    >
                        <ClipboardPasteIcon
                            aria-hidden="true"
                            data-icon="inline-start"
                            className="size-3.5"
                        />
                        批量粘贴
                    </Button>
                </>
            )}
            {onImport && inquiry && (
                <Button
                    id="sales-inquiry-import-open"
                    variant="outline"
                    size="sm"
                    type="button"
                    onClick={onImport}
                >
                    <UploadIcon aria-hidden="true" data-icon="inline-start" />
                    导入选品文件
                </Button>
            )}
            <Button
                id="sales-inquiry-add-products"
                variant="outline"
                size="sm"
                type="button"
                disabled={Boolean(revision && busy)}
                onClick={() => setPickerOpen(true)}
            >
                <PlusIcon aria-hidden="true" data-icon="inline-start" />
                添加商品
            </Button>
        </>
    )

    const linesContent = (
        <InquiryDemandLines
            form={form}
            inquiry={inquiry}
            disabled={linesDisabled}
            selectedIds={selectedIds}
            onSelectedIdsChange={setSelectedIds}
            onAddProducts={() => setPickerOpen(true)}
            onImport={onImport}
            onOpenUnifiedAddress={() => setUnifiedAddressOpen(true)}
            onOpenPaste={(filtered, filteredFlag) =>
                openPasteDialog(filtered, filteredFlag)
            }
            onBatchDueDate={applyBatchDueDate}
            onBatchTerms={applyBatchTerms}
            deliverySheetRequest={deliverySheetRequest}
            filteredLinesRef={filteredLinesRef}
        />
    )

    const showInlineFooter =
        Boolean(revision) || (!inquiry && !externalSaveChrome)

    return (
        <form
            id={
                revision
                    ? "sales-inquiry-revision-form"
                    : "sales-inquiry-demand-form"
            }
            className={
                !inquiry && !revision
                    ? "flex min-w-0 flex-col"
                    : "flex min-w-0 flex-col gap-6"
            }
            onSubmit={(event) => {
                event.preventDefault()
                void form.handleSubmit()
            }}
        >
            <fieldset disabled={command.isPending} className="contents">
                {!inquiry && !revision ? (
                    <div className="space-y-2.5 pt-4 empty:hidden">
                        {statusAlerts}
                    </div>
                ) : (
                    statusAlerts
                )}

                {revision && (
                    <DetailWorkspaceSection
                        title="修改需求"
                        subtitle="直接修改商品数量，点击“配送”调整地址。提交后建立新需求版本并重新询价，历史报价及已有销售单保留原版本。"
                        width="form"
                        divider={false}
                        className="py-2 first:pt-0 last:pb-0"
                    >
                        <DetailFormGrid layout="stack" className="space-y-4">
                            <form.AppField
                                name="revision_reason"
                                validators={{
                                    onChange: validateRevisionReason,
                                    onSubmit: validateRevisionReason,
                                }}
                                children={(field) => (
                                    <field.TextareaField
                                        id="sales-inquiry-revision-reason"
                                        label="修改原因"
                                        required
                                        disabled={busy}
                                    />
                                )}
                            />
                            <form.AppField
                                name="draft.note"
                                children={(field) => (
                                    <field.TextareaField
                                        id="sales-inquiry-revision-note"
                                        label="需求说明"
                                        disabled={busy}
                                    />
                                )}
                            />
                        </DetailFormGrid>
                    </DetailWorkspaceSection>
                )}

                {!revision && (
                    <InquiryDemandDetails
                        form={form}
                        inquiry={inquiry}
                        feeOwner={feeOwner}
                        summary={editorMeta}
                        collapsed={basicInfoCollapsed}
                        onExpand={() => onBasicInfoCollapsedChange?.(false)}
                    />
                )}

                {!inquiry && !revision ? (
                    <DetailWorkspaceSection
                        id="sales-inquiry-lines-section"
                        title="商品需求"
                        width="full"
                        badge={
                            <div className="flex flex-wrap items-center gap-2">
                                <span className="num rounded-sm bg-muted/80 px-1.5 py-0.5 text-xs font-medium text-muted-foreground">
                                    {editorMeta.lineCount} 项
                                </span>
                                {editorMeta.pendingDeliveryCount > 0 ? (
                                    <span className="text-xs text-warning-soft-foreground">
                                        <span className="num">
                                            {editorMeta.pendingDeliveryCount}
                                        </span>{" "}
                                        项待完善配送
                                    </span>
                                ) : null}
                            </div>
                        }
                        actions={linesToolbar}
                    >
                        {linesContent}
                    </DetailWorkspaceSection>
                ) : (
                    <section
                        className="min-w-0 space-y-4 border-t border-border/60 pt-5"
                        aria-label="商品与配送需求"
                    >
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <div className="space-y-1.5">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h2 className="text-section-title font-semibold tracking-tight text-foreground">
                                        商品需求
                                    </h2>
                                    <span className="num rounded-sm bg-muted/80 px-1.5 py-0.5 text-xs font-medium text-muted-foreground">
                                        {editorMeta.lineCount} 项
                                    </span>
                                    {editorMeta.pendingDeliveryCount > 0 ? (
                                        <span className="text-xs text-warning-soft-foreground">
                                            <span className="num">
                                                {
                                                    editorMeta.pendingDeliveryCount
                                                }
                                            </span>{" "}
                                            项待完善配送
                                        </span>
                                    ) : null}
                                    {saved ? (
                                        <span
                                            role="status"
                                            className="text-xs text-muted-foreground"
                                        >
                                            · 需求已保存
                                        </span>
                                    ) : null}
                                </div>
                                {inquiry &&
                                    (inquiry.feedback_round > 0 ||
                                        inquiry.sales_progress.completed_lines >
                                            0) && (
                                        <InquiryProgress
                                            progress={inquiry.sales_progress}
                                            compact
                                        />
                                    )}
                            </div>
                            <div className="flex flex-wrap items-center gap-2">
                                {linesToolbar}
                            </div>
                        </div>
                        {linesContent}
                    </section>
                )}

                {showInlineFooter && (
                    <div className="flex flex-wrap items-center justify-end gap-3 border-t border-border/60 pt-4">
                        <div className="mr-auto space-y-1">
                            <p className="text-body-compact font-medium">
                                已选{" "}
                                <span className="num">
                                    {editorMeta.lineCount}
                                </span>{" "}
                                项商品
                                {editorMeta.pendingDeliveryCount > 0 ? (
                                    <>
                                        {" "}
                                        ·{" "}
                                        <span className="num">
                                            {editorMeta.pendingDeliveryCount}
                                        </span>{" "}
                                        项待完善配送
                                    </>
                                ) : null}
                            </p>
                            <p
                                className="text-xs text-muted-foreground"
                                role="status"
                            >
                                {saved
                                    ? "需求已保存。"
                                    : localFailure
                                      ? "本机保留失败，请保存需求后再离开。"
                                      : "输入已在当前浏览器保留；取消修改不提交，重新进入可继续编辑。"}
                            </p>
                        </div>
                        <div className="flex shrink-0 flex-wrap items-center gap-3">
                            {revision && (
                                <Button
                                    id="sales-inquiry-revision-cancel"
                                    type="button"
                                    variant="outline"
                                    disabled={command.isPending}
                                    onClick={revision.onCancel}
                                >
                                    取消修改
                                </Button>
                            )}
                            {canSave && (
                                <Button
                                    id={
                                        revision
                                            ? "sales-inquiry-revision-submit"
                                            : "sales-inquiry-save-demand"
                                    }
                                    type="submit"
                                    variant="default"
                                    disabled={saveDisabled}
                                >
                                    {command.isPending
                                        ? "正在提交…"
                                        : revision
                                          ? "提交修改并重新询价"
                                          : "创建询价草稿"}
                                </Button>
                            )}
                        </div>
                    </div>
                )}

                <SellableSkuSelectDialog
                    open={pickerOpen}
                    onOpenChange={setPickerOpen}
                    excludeProductKind="VOUCHER"
                    title="选择询价商品"
                    description="已有唯一需求行的商品自动累加 1 个需求单位；同一商品有多条需求行时另加一行。"
                    onConfirm={(picks) => {
                        if (revision && busy) return
                        setFailure(null)
                        try {
                            const lines = addPicks(
                                form.state.values.draft.lines,
                                picks,
                            )
                            form.setFieldValue("draft.lines", lines)
                            setPickerOpen(false)
                        } catch (error) {
                            setFailure(getErrorMessage(error))
                        }
                    }}
                />

                <InquiryUnifiedAddressDialog
                    hideTrigger
                    mode={selectedIds.size > 0 ? "selected" : "all"}
                    open={unifiedAddressOpen}
                    onOpenChange={setUnifiedAddressOpen}
                    physicalCount={unifiedTargetStats.physicalCount}
                    occupiedSkippedCount={
                        unifiedTargetStats.occupiedSkippedCount
                    }
                    nonPhysicalSkippedCount={
                        unifiedTargetStats.nonPhysicalSkippedCount
                    }
                    initialAddress={deliverySummary?.unifiedAddress}
                    existingAddresses={deliverySummary?.groups ?? []}
                    disabled={linesDisabled}
                    onApply={applyUnifiedAddress}
                />

                <InquiryDemandPasteDialog
                    open={pasteOpen}
                    onOpenChange={setPasteOpen}
                    allLines={currentLinesForDialogs}
                    filteredLines={pasteScope.lines}
                    isFiltered={pasteScope.isFiltered}
                    disabled={linesDisabled}
                    onApply={(nextLines, updatedCount) => {
                        form.setFieldValue("draft.lines", nextLines)
                        toast.add({
                            title: "批量粘贴已写入",
                            description: `已更新 ${updatedCount} 项商品需求。`,
                            type: "success",
                        })
                    }}
                />
            </fieldset>
        </form>
    )
}

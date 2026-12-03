"use client"
import * as React from "react"
import { useAppForm } from "@/components/form"
import { isApiError } from "@/lib/api/errors"
import { isCancelledTransferError } from "@/lib/data-transfer"
import { toast } from "@/components/ui/toast"
import type { SupplierOfferingView } from "../types"
import {
    batchDefaults,
    offeringBatchRow,
    BATCH_LIMIT,
    lockedRow,
    MODE_LABELS,
    rowErrors,
    rowInput,
    type BatchMode,
    type BatchRow,
    type BatchValues,
    type TextFieldKey,
} from "../lib/batch-supply"
import { errorMessage, idempotencyKey } from "../lib/offering-forms"
import { parseDelimited } from "../lib/batch-supply-transfer"
import {
    batchValidationMessage,
    SupplyBatchValidationError,
} from "../lib/batch-supply-error"
import { isMissingTransferRecoveryError } from "../api/batch"
import {
    useReloadSupplyRowsMutation,
    useSupplyBatchMutation,
} from "./use-supply-batch"

type BatchSyncPayload = {
    sourceId: symbol
    rows?: BatchRow[]
    message?: string
    pendingTransferId?: string | null
    completed?: boolean
}

const batchSyncListeners = new Map<
    string,
    Set<(payload: BatchSyncPayload) => void>
>()
const activeTransferIds = new Map<string, string>()

function emitBatchSync(storageKey: string, payload: BatchSyncPayload) {
    const listeners = batchSyncListeners.get(storageKey)
    if (!listeners) return
    for (const listener of listeners) {
        listener(payload)
    }
}

/** 只保存已经发起提交的快照，按用户和操作类型隔离恢复。 */
function restore(key: string, defaults: BatchValues): BatchValues {
    try {
        const text = sessionStorage.getItem(key)
        if (!text) return defaults
        const saved = JSON.parse(text) as BatchValues
        if (
            !Array.isArray(saved.rows) ||
            saved.rows.length > BATCH_LIMIT ||
            !saved.rows.every(
                (row) =>
                    typeof row.rowId === "string" &&
                    typeof row.skuId === "string" &&
                    typeof row.key === "string",
            )
        )
            return defaults
        return {
            ...defaults,
            ...saved,
            pendingTransferId:
                saved.pendingTransferId ?? activeTransferIds.get(key) ?? null,
            message:
                "已恢复上次提交记录。待确认的行须保持原内容重试；已完成的行不会重复提交。",
        }
    } catch {
        return defaults
    }
}
export function useBatchSupplyEditor({
    mode,
    offerings,
    userId,
    onCompleted,
}: {
    mode: BatchMode
    offerings: readonly SupplierOfferingView[]
    userId: string
    onCompleted: (rows: readonly BatchRow[]) => void
}) {
    const mutation = useSupplyBatchMutation(mode)
    const reloadMutation = useReloadSupplyRowsMutation()
    const storageKey = `supply-batch-v1:${userId}:${mode}`
    const [defaults] = React.useState(() =>
        restore(storageKey, batchDefaults(mode, offerings)),
    )
    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async () => {
            await run(false)
        },
    })
    const instanceIdRef = React.useRef<symbol | null>(null)
    if (!instanceIdRef.current) instanceIdRef.current = Symbol("batch-editor")
    const onCompletedRef = React.useRef(onCompleted)
    onCompletedRef.current = onCompleted
    React.useEffect(() => {
        let listeners = batchSyncListeners.get(storageKey)
        if (!listeners) {
            listeners = new Set()
            batchSyncListeners.set(storageKey, listeners)
        }
        const listener = (payload: BatchSyncPayload) => {
            if (payload.sourceId === instanceIdRef.current) return
            if (payload.rows !== undefined) {
                form.setFieldValue("rows", payload.rows)
            }
            if (payload.message !== undefined) {
                form.setFieldValue("message", payload.message)
            }
            if (payload.pendingTransferId !== undefined) {
                form.setFieldValue(
                    "pendingTransferId",
                    payload.pendingTransferId,
                )
            }
            if (payload.completed && payload.rows) {
                onCompletedRef.current(payload.rows)
            }
        }
        listeners.add(listener)
        return () => {
            listeners?.delete(listener)
            if (listeners && listeners.size === 0) {
                batchSyncListeners.delete(storageKey)
            }
        }
    }, [form, storageKey])
    const busy = mutation.isPending || reloadMutation.isPending
    const message = (text: string) => form.setFieldValue("message", text)
    const changeRows = (rows: BatchRow[]) => form.setFieldValue("rows", rows)
    const changed = (row: BatchRow): BatchRow => ({
        ...row,
        status: "DRAFT",
        preSubmitStatus: undefined,
        message: "",
        frozen: null,
        key: idempotencyKey("batch-supply"),
    })
    function editRow(rowId: string, patch: Partial<BatchRow>) {
        changeRows(
            form.state.values.rows.map((row) =>
                row.rowId === rowId && !lockedRow(row)
                    ? changed({ ...row, ...patch })
                    : row,
            ),
        )
    }
    function editCell(rowId: string, key: TextFieldKey, value: string) {
        const row = form.state.values.rows.find((item) => item.rowId === rowId)
        const patch: Partial<BatchRow> = { [key]: value }
        if (key === "dropshipPrice" && row?.samePrice) patch.bulkPrice = value
        if (key === "validTo") patch.validityMode = value ? "dated" : "ongoing"
        if (key === "availableQuantity")
            patch.quantityMode = value ? "provided" : "unknown"
        editRow(rowId, patch)
    }
    function selectRow(rowId: string, selected: boolean) {
        changeRows(
            form.state.values.rows.map((row) =>
                row.rowId === rowId && row.status !== "SUCCEEDED"
                    ? { ...row, selected }
                    : row,
            ),
        )
    }
    function applyCommon(overwrite: boolean) {
        const { common, rows, applyQuantity, applyAvailabilityStatus } =
            form.state.values
        const fields: TextFieldKey[] =
            mode === "availability"
                ? ["availableQuantity"]
                : [
                      "dropshipPrice",
                      "bulkPrice",
                      "inputTaxPercentage",
                      "minimumQuantity",
                      "validFrom",
                      "validTo",
                  ]
        changeRows(
            rows.map((row) => {
                if (!row.selected || lockedRow(row)) return row
                const next = { ...row }
                for (const key of fields)
                    if (
                        (key !== "availableQuantity" || applyQuantity) &&
                        common[key].trim() &&
                        (overwrite || !row[key].trim())
                    )
                        next[key] = common[key]
                if (mode === "availability" && overwrite) {
                    if (applyAvailabilityStatus)
                        next.availabilityStatus = common.availabilityStatus
                    if (applyQuantity) {
                        next.quantityMode = common.quantityMode
                        if (common.quantityMode === "unknown")
                            next.availableQuantity = ""
                    }
                }
                if (next.availableQuantity) next.quantityMode = "provided"
                if (next.validTo) next.validityMode = "dated"
                if (next.samePrice) next.bulkPrice = next.dropshipPrice
                return changed(next)
            }),
        )
        message(
            overwrite
                ? "已将公共设置覆盖到勾选的可编辑行，请校验后提交。"
                : "已补齐勾选行的空白字段，已有值保留。",
        )
    }
    function paste(
        rowId: string,
        start: TextFieldKey,
        text: string,
        columns: TextFieldKey[],
    ) {
        try {
            const matrix = parseDelimited(text)
            const rows = [...form.state.values.rows]
            const rowIndex = rows.findIndex((row) => row.rowId === rowId),
                columnIndex = columns.indexOf(start)
            if (
                matrix.length + rowIndex > rows.length ||
                matrix.some((row) => row.length + columnIndex > columns.length)
            )
                throw new SupplyBatchValidationError(
                    "粘贴范围超出表格，请先添加足够的 SKU，并核对列顺序",
                )
            if (matrix.some((_, i) => lockedRow(rows[rowIndex + i])))
                throw new SupplyBatchValidationError(
                    "粘贴范围包含已完成或待确认的行，请调整范围",
                )
            matrix.forEach((cells, i) => {
                const row = { ...rows[rowIndex + i] }
                cells.forEach((value, j) => {
                    row[columns[columnIndex + j]] = value.trim()
                })
                if (row.samePrice) row.bulkPrice = row.dropshipPrice
                if (columns.includes("availableQuantity"))
                    row.quantityMode = row.availableQuantity
                        ? "provided"
                        : "unknown"
                rows[rowIndex + i] = changed(row)
            })
            changeRows(rows)
            message(`已粘贴 ${matrix.length} 行，请核对后校验。`)
        } catch (error) {
            message(batchValidationMessage(error, "粘贴失败"))
        }
    }
    async function reloadFailed() {
        const rows = form.state.values.rows
        const targets = rows.filter(
            (row) => row.status === "FAILED" || row.status === "INVALID",
        )
        try {
            const items = await reloadMutation.mutateAsync(
                targets.map((row) => row.skuId),
            )
            changeRows(
                rows.map((row) => {
                    if (!targets.includes(row)) return row
                    const current = items.find(
                        (item) => item.id === row.offeringId,
                    )
                    return current
                        ? {
                              ...offeringBatchRow(current),
                              selected: row.selected,
                          }
                        : {
                              ...row,
                              message:
                                  "当前供给不可读取，请检查数据范围或联系维护人",
                          }
                }),
            )
            message("异常行已重新读取。请核对最新内容，再填写本次修改并校验。")
        } catch (error) {
            message(errorMessage(error, "读取最新供给失败，原输入已保留"))
        }
    }
    async function run(validateOnly: boolean, recoveryOnly = false) {
        const values = form.state.values
        const selected = values.rows.filter(
            (row) =>
                row.selected &&
                row.status !== "SUCCEEDED" &&
                (!recoveryOnly || row.status === "UNKNOWN"),
        )
        if (!selected.length) {
            message("请勾选需要处理的行")
            return
        }
        const errors = new Map(
            selected.map((row) => [row.rowId, rowErrors(row, values, mode)]),
        )
        if ([...errors.values()].some(Boolean)) {
            changeRows(
                values.rows.map((row) =>
                    errors.get(row.rowId)
                        ? {
                              ...row,
                              status: "INVALID",
                              message: errors.get(row.rowId)!,
                          }
                        : row,
                ),
            )
            message("请修正标红行，或明确取消勾选后再提交。")
            return
        }
        const inputs = selected.map((row) => ({
            row_id: row.rowId,
            input: rowInput(row, values, mode),
        }))
        const sending = new Map(inputs.map((row) => [row.row_id, row.input]))
        const currentTransferId =
            values.pendingTransferId ??
            activeTransferIds.get(storageKey) ??
            null
        let snapshot: BatchValues = {
            ...values,
            pendingTransferId: recoveryOnly ? currentTransferId : null,
            rows: values.rows.map((row) =>
                sending.has(row.rowId) && !validateOnly
                    ? {
                          ...row,
                          preSubmitStatus:
                              row.status === "UNKNOWN"
                                  ? row.preSubmitStatus
                                  : row.status,
                          status: "UNKNOWN" as const,
                          frozen: sending.get(row.rowId)!,
                      }
                    : row,
            ),
        }
        if (!validateOnly) {
            try {
                sessionStorage.setItem(storageKey, JSON.stringify(snapshot))
            } catch {
                message("浏览器本地暂存空间受限，请清理缓存后重试。")
                return
            }
            changeRows(snapshot.rows)
        }
        try {
            const result = await mutation.mutateAsync({
                rows: inputs,
                validateOnly,
                recoveryOnly,
                transferId: currentTransferId,
                onTransferCreated: (job) => {
                    if (validateOnly) return
                    activeTransferIds.set(storageKey, job.id)
                    snapshot = { ...snapshot, pendingTransferId: job.id }
                    form.setFieldValue("pendingTransferId", job.id)
                    try {
                        sessionStorage.setItem(
                            storageKey,
                            JSON.stringify(snapshot),
                        )
                    } catch {
                        /* ignore storage errors */
                    }
                    emitBatchSync(storageKey, {
                        sourceId: instanceIdRef.current!,
                        pendingTransferId: job.id,
                    })
                },
            })
            const nextRows = snapshot.rows.map((row) => {
                const response = result.rows.find(
                    (item) => item.row_id === row.rowId,
                )
                if (!response) return row
                const originallyUnknown =
                    values.rows.find((item) => item.rowId === row.rowId)
                        ?.status === "UNKNOWN"
                const status =
                    originallyUnknown && response.status !== "SUCCEEDED"
                        ? "UNKNOWN"
                        : response.status
                return {
                    ...row,
                    status,
                    preSubmitStatus:
                        status === "UNKNOWN" ? row.preSubmitStatus : undefined,
                    message: response.message ?? "",
                    frozen:
                        status === "UNKNOWN" || status === "SUCCEEDED"
                            ? sending.get(row.rowId)!
                            : null,
                }
            })
            const stillHasUnknown = nextRows.some(
                (row) => row.status === "UNKNOWN",
            )
            if (!stillHasUnknown && !validateOnly) {
                activeTransferIds.delete(storageKey)
            }
            const nextPendingId =
                !stillHasUnknown && !validateOnly
                    ? null
                    : (snapshot.pendingTransferId ?? null)
            snapshot = {
                ...snapshot,
                pendingTransferId: nextPendingId,
                rows: nextRows,
            }
            form.setFieldValue("pendingTransferId", nextPendingId)
            changeRows(snapshot.rows)
            if (!validateOnly || sessionStorage.getItem(storageKey))
                sessionStorage.setItem(storageKey, JSON.stringify(snapshot))
            const completed = snapshot.rows.filter(
                (row) => row.status === "SUCCEEDED",
            ).length
            if (
                !validateOnly &&
                snapshot.rows.every(
                    (row) =>
                        row.status !== "UNKNOWN" &&
                        (!row.selected || row.status === "SUCCEEDED"),
                )
            ) {
                activeTransferIds.delete(storageKey)
                sessionStorage.removeItem(storageKey)
                const doneMessage = `已完成 ${completed} 行。`
                emitBatchSync(storageKey, {
                    sourceId: instanceIdRef.current!,
                    rows: snapshot.rows,
                    message: doneMessage,
                    pendingTransferId: null,
                    completed: true,
                })
                toast.add({
                    title: `${MODE_LABELS[mode]}完成`,
                    description: `成功 ${completed} 行；未勾选的行未提交。`,
                    type: "success",
                })
                onCompleted(snapshot.rows)
            } else {
                const nextMessage = validateOnly
                    ? "校验结果已更新。修改字段后需要重新校验；提交时仍会检查最新版本。"
                    : `已完成 ${completed} 行。请处理剩余行，成功记录已锁定。`
                snapshot = { ...snapshot, message: nextMessage }
                if (!validateOnly || sessionStorage.getItem(storageKey))
                    sessionStorage.setItem(storageKey, JSON.stringify(snapshot))
                message(nextMessage)
                if (!validateOnly) {
                    emitBatchSync(storageKey, {
                        sourceId: instanceIdRef.current!,
                        rows: snapshot.rows,
                        message: nextMessage,
                        pendingTransferId: nextPendingId,
                    })
                }
            }
        } catch (error) {
            if (!validateOnly && isCancelledTransferError(error)) {
                const originalById = new Map(
                    values.rows.map((row) => [row.rowId, row]),
                )
                const transferWasCancelled = Boolean(error.job.id)
                const revertedRows = snapshot.rows.map((row) => {
                    if (!sending.has(row.rowId)) return row
                    const original = originalById.get(row.rowId)
                    if (!original) return row
                    if (original.status === "UNKNOWN") {
                        if (!transferWasCancelled) return row
                        return {
                            ...original,
                            status: original.preSubmitStatus ?? "DRAFT",
                            preSubmitStatus: undefined,
                            frozen: null,
                            message: "",
                        }
                    }
                    return {
                        ...original,
                        preSubmitStatus: undefined,
                        frozen: null,
                    }
                })
                const hasPendingOrSucceeded = revertedRows.some(
                    (row) =>
                        row.status === "UNKNOWN" || row.status === "SUCCEEDED",
                )
                const stillUnknown = revertedRows.some(
                    (row) => row.status === "UNKNOWN",
                )
                const cancelMessage =
                    recoveryOnly && stillUnknown
                        ? "已取消本次待定结果核对，原待定记录继续保留，可稍后重新点击「确认待定结果」。"
                        : "已取消本次后台批量提交，原填写内容已保留，可继续修改或重新提交。"
                if (!stillUnknown) {
                    activeTransferIds.delete(storageKey)
                }
                const nextPendingId = stillUnknown
                    ? (snapshot.pendingTransferId ?? null)
                    : null
                snapshot = {
                    ...snapshot,
                    pendingTransferId: nextPendingId,
                    rows: revertedRows,
                    message: cancelMessage,
                }
                form.setFieldValue("pendingTransferId", nextPendingId)
                changeRows(revertedRows)
                message(cancelMessage)
                try {
                    if (hasPendingOrSucceeded) {
                        sessionStorage.setItem(
                            storageKey,
                            JSON.stringify(snapshot),
                        )
                    } else {
                        sessionStorage.removeItem(storageKey)
                    }
                } catch {
                    /* ignore storage errors */
                }
                emitBatchSync(storageKey, {
                    sourceId: instanceIdRef.current!,
                    rows: revertedRows,
                    message: cancelMessage,
                    pendingTransferId: nextPendingId,
                })
                return
            }
            if (!validateOnly && isMissingTransferRecoveryError(error)) {
                const revertedRows = snapshot.rows.map((row) =>
                    sending.has(row.rowId) && row.status === "UNKNOWN"
                        ? {
                              ...row,
                              status: row.preSubmitStatus ?? "DRAFT",
                              preSubmitStatus: undefined,
                              frozen: null,
                              message: "",
                          }
                        : row,
                )
                activeTransferIds.delete(storageKey)
                const hasPendingOrSucceeded = revertedRows.some(
                    (row) =>
                        row.status === "UNKNOWN" || row.status === "SUCCEEDED",
                )
                const notice = error.message
                snapshot = {
                    ...snapshot,
                    pendingTransferId: null,
                    rows: revertedRows,
                    message: notice,
                }
                form.setFieldValue("pendingTransferId", null)
                changeRows(revertedRows)
                message(notice)
                try {
                    if (hasPendingOrSucceeded) {
                        sessionStorage.setItem(
                            storageKey,
                            JSON.stringify(snapshot),
                        )
                    } else {
                        sessionStorage.removeItem(storageKey)
                    }
                } catch {
                    /* ignore storage errors */
                }
                emitBatchSync(storageKey, {
                    sourceId: instanceIdRef.current!,
                    rows: revertedRows,
                    message: notice,
                    pendingTransferId: null,
                })
                return
            }
            if (
                !validateOnly &&
                isApiError(error) &&
                error.status != null &&
                error.status >= 400 &&
                error.status < 500 &&
                error.status !== 408
            ) {
                const notice = errorMessage(error, "本批未提交，请检查输入")
                const nextRows = snapshot.rows.map((row) =>
                    sending.has(row.rowId) &&
                    values.rows.find((item) => item.rowId === row.rowId)
                        ?.status !== "UNKNOWN"
                        ? {
                              ...row,
                              status: "INVALID" as const,
                              preSubmitStatus: undefined,
                              frozen: null,
                              message: notice,
                          }
                        : row,
                )
                const stillUnknown = nextRows.some(
                    (row) => row.status === "UNKNOWN",
                )
                if (!stillUnknown) {
                    activeTransferIds.delete(storageKey)
                }
                const nextPendingId = stillUnknown
                    ? (snapshot.pendingTransferId ?? null)
                    : null
                snapshot = {
                    ...snapshot,
                    pendingTransferId: nextPendingId,
                    rows: nextRows,
                    message: notice,
                }
                form.setFieldValue("pendingTransferId", nextPendingId)
                changeRows(snapshot.rows)
                sessionStorage.setItem(storageKey, JSON.stringify(snapshot))
                message(notice)
                emitBatchSync(storageKey, {
                    sourceId: instanceIdRef.current!,
                    rows: snapshot.rows,
                    message: notice,
                    pendingTransferId: nextPendingId,
                })
                return
            }
            const fallbackMessage = validateOnly
                ? errorMessage(error, "内容核对未通过，请检查填写后重试")
                : "连接中断，部分行可能已经保存。请点击「确认待定结果」，系统会恢复已有结果并完成剩余行。"
            message(fallbackMessage)
            if (!validateOnly) {
                emitBatchSync(storageKey, {
                    sourceId: instanceIdRef.current!,
                    rows: snapshot.rows,
                    message: fallbackMessage,
                    pendingTransferId: snapshot.pendingTransferId ?? null,
                })
            }
        }
    }
    return {
        form,
        mode,
        busy,
        storageKey,
        mutation,
        reloadPending: reloadMutation.isPending,
        message,
        editRow,
        editCell,
        selectRow,
        applyCommon,
        paste,
        reloadFailed,
        run,
        samePrice: () =>
            changeRows(
                form.state.values.rows.map((row) =>
                    row.selected && !lockedRow(row)
                        ? changed({
                              ...row,
                              samePrice: true,
                              bulkPrice: row.dropshipPrice,
                          })
                        : row,
                ),
            ),
        deselectInvalid: () =>
            changeRows(
                form.state.values.rows.map((row) =>
                    row.status === "INVALID" || row.status === "FAILED"
                        ? { ...row, selected: false }
                        : row,
                ),
            ),
    }
}
export type BatchEditor = ReturnType<typeof useBatchSupplyEditor>

"use client"
import * as React from "react"
import { z } from "zod"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useAppForm } from "@/components/form"
import { useUploadContractPdfMutation } from "@/features/contracts/hooks/queries"
import { contractPdfError } from "@/features/contracts/lib/pdf"
import {
    fetchContractImport,
    confirmContractImport,
    fetchContractImports,
    runContractImport,
    previewContractImport,
    type ContractImportTask,
} from "@/features/contracts/api/upload"
import { contractImportContextError } from "@/features/contracts/lib/import-context"
import type { UploadContractPdfResult } from "@/features/contracts/types"
import { taskCenterKeys } from "@/lib/background-jobs"
import {
    captureNavDeliveryOrigin,
    dispatchNavDelivery,
    type NavDeliveryPoint,
} from "@/lib/nav-delivery"

export type UseContractUploadFormOptions = {
    open: boolean
    onOpenChange: (open: boolean) => void
    initialCustomerId?: string
    /** 页面入口选中的文件，打开窗口后沿用同一上传、识别与核对流程。 */
    initialFile?: File | null
    initialOrigin?: NavDeliveryPoint
    revisionTarget?: { contractId: string; version: number }
    onSuccess?: (result: UploadContractPdfResult) => void
    autoAccept?: boolean
}

export function useContractUploadForm(options: UseContractUploadFormOptions) {
    const client = useQueryClient()
    const [selectedId, setSelectedId] = React.useState("")
    const [page, setPage] = React.useState(1)
    const [preview, setPreview] = React.useState({ id: "", url: "" })
    const previewUrl = preview.id === selectedId ? preview.url : ""
    const request = React.useRef<{
        file: File
        customer?: string
        target?: string
        key: string
    } | null>(null)
    const uploadMutation = useUploadContractPdfMutation()
    const invalidateArchived = () =>
        Promise.all([
            client.invalidateQueries({ queryKey: ["contracts"] }),
            client.invalidateQueries({ queryKey: ["entity-selectors"] }),
            client.invalidateQueries({ queryKey: ["customers"] }),
            client.invalidateQueries({ queryKey: ["party-selector"] }),
            client.invalidateQueries({ queryKey: ["master-data"] }),
            client.invalidateQueries({
                queryKey: ["contract-import-identities"],
            }),
        ])
    const refresh = async (task: ContractImportTask) => {
        client.setQueryData(["contract-imports", "detail", task.id], task)
        await client.invalidateQueries({
            queryKey: ["contract-imports", "list"],
        })
        await client.invalidateQueries({
            queryKey: taskCenterKeys.all,
        })
        if (task.status === "succeeded") {
            await invalidateArchived()
        }
    }
    const runMutation = useMutation({
        mutationFn: runContractImport,
        onSuccess: refresh,
        onSettled: () =>
            client.invalidateQueries({ queryKey: ["contract-imports"] }),
    })
    const confirmMutation = useMutation({
        mutationFn: confirmContractImport,
        onSuccess: async (task) => {
            await refresh(task)
            if (options.autoAccept) acceptTask(task)
        },
    })
    const list = useQuery({
        queryKey: [
            "contract-imports",
            "list",
            options.revisionTarget?.contractId,
            page,
        ],
        queryFn: () =>
            fetchContractImports(page, options.revisionTarget?.contractId),
        enabled: options.open,
        refetchInterval: (query) =>
            query.state.data?.items.some(
                (item) =>
                    item.status === "processing" || item.status === "ready",
            )
                ? 3000
                : false,
    })
    const detail = useQuery({
        queryKey: ["contract-imports", "detail", selectedId],
        queryFn: () => fetchContractImport(selectedId),
        enabled: options.open && Boolean(selectedId),
        refetchInterval: (query) =>
            query.state.data?.status === "processing" ||
            query.state.data?.status === "ready"
                ? 3000
                : false,
    })
    const observedSuccess = React.useRef("")
    React.useEffect(() => {
        const task = detail.data
        if (task?.status !== "succeeded" || observedSuccess.current === task.id)
            return
        observedSuccess.current = task.id
        void client.invalidateQueries({ queryKey: ["contracts"] })
        void client.invalidateQueries({ queryKey: ["entity-selectors"] })
        void client.invalidateQueries({ queryKey: ["customers"] })
        void client.invalidateQueries({ queryKey: ["party-selector"] })
        void client.invalidateQueries({ queryKey: ["master-data"] })
        void client.invalidateQueries({
            queryKey: ["contract-import-identities"],
        })
        void client.invalidateQueries({
            queryKey: ["contract-imports", "list"],
        })
    }, [client, detail.data])
    const contextError = detail.data
        ? contractImportContextError(
              detail.data,
              options.initialCustomerId,
              options.revisionTarget,
          )
        : undefined
    const canAccept =
        detail.data?.status === "succeeded" &&
        Boolean(detail.data.result) &&
        !contextError
    const retry = () => {
        if (!detail.data || contextError) return
        const origin = captureNavDeliveryOrigin()
        runMutation.mutate(detail.data.id, {
            onSuccess: () => {
                dispatchNavDelivery({ kind: "background-task", origin })
            },
        })
    }
    const previewMutation = useMutation({
        mutationFn: previewContractImport,
        onSuccess: (blob, id) =>
            setPreview({ id, url: URL.createObjectURL(blob) }),
    })
    React.useEffect(
        () => () => {
            if (preview.url) URL.revokeObjectURL(preview.url)
        },
        [preview.url],
    )
    const form = useAppForm({
        defaultValues: { pdfFile: null as File | null },
        validators: {
            onChange: z.object({
                pdfFile: z
                    .custom<File | null>()
                    .refine(
                        (file) => !contractPdfError(file),
                        "请上传有效的合同 PDF",
                    ),
            }),
        },
        onSubmit: async ({ value }) => {
            if (!value.pdfFile) return
            const origin = autoOriginRef.current ?? captureNavDeliveryOrigin()
            autoOriginRef.current = undefined
            const target = JSON.stringify(options.revisionTarget)
            if (
                request.current?.file !== value.pdfFile ||
                request.current.customer !== options.initialCustomerId ||
                request.current.target !== target
            ) {
                request.current = {
                    file: value.pdfFile,
                    customer: options.initialCustomerId,
                    target,
                    key: crypto.randomUUID(),
                }
            }
            const task = await uploadMutation.mutateAsync({
                pdfFile: value.pdfFile,
                customerId: options.initialCustomerId,
                idempotencyKey: request.current.key,
                revisionTarget: options.revisionTarget,
            })
            setSelectedId(task.id)
            setPreview({ id: "", url: "" })
            await refresh(task)
            if (task.status === "ready") {
                await runMutation.mutateAsync(task.id)
            }
            dispatchNavDelivery({ kind: "background-task", origin })
        },
    })
    const select = (id: string) => {
        setSelectedId(id)
        setPreview({ id: "", url: "" })
        runMutation.reset()
        confirmMutation.reset()
        previewMutation.reset()
        uploadMutation.reset()
    }
    const startNew = () => {
        if (uploadMutation.isPending || runMutation.isPending) return
        select("")
        form.reset()
        request.current = null
    }
    const consumedFile = React.useRef<File | null>(null)
    const autoOriginRef = React.useRef<NavDeliveryPoint | undefined>(undefined)
    React.useEffect(() => {
        const file = options.initialFile
        if (
            !options.open ||
            !file ||
            consumedFile.current === file ||
            uploadMutation.isPending ||
            runMutation.isPending ||
            confirmMutation.isPending ||
            form.state.isSubmitting
        )
            return
        consumedFile.current = file
        autoOriginRef.current = options.initialOrigin
        setSelectedId("")
        setPreview({ id: "", url: "" })
        uploadMutation.reset()
        runMutation.reset()
        confirmMutation.reset()
        previewMutation.reset()
        request.current = null
        // 保留默认值，避免窗口挂载时 useForm.update 将未触碰的文件重置为空。
        // reset 不触发字段 onChange 自动提交；入口文件只提交一次。
        form.reset({ pdfFile: file }, { keepDefaultValues: true })
        void form.handleSubmit().catch(() => undefined)
    }, [
        options.open,
        options.initialFile,
        options.initialOrigin,
        form,
        uploadMutation,
        runMutation,
        confirmMutation,
        previewMutation,
    ])
    function acceptTask(task: ContractImportTask) {
        const result = task.result
        if (
            task.status !== "succeeded" ||
            !result ||
            contractImportContextError(
                task,
                options.initialCustomerId,
                options.revisionTarget,
            )
        )
            return
        options.onSuccess?.({
            customerId: task.customer_id,
            contractId: result.id,
            contractNo: result.contract_no,
            revisionId: result.revision_id,
            revisionNo: result.revision_no,
            uploadedAt: new Date(result.created_at * 1000).toISOString(),
            fileName: result.file_name,
            reference: `CT-UP-${result.contract_no}`,
        })
        options.onOpenChange(false)
    }
    const accept = () => {
        if (detail.data) acceptTask(detail.data)
    }
    return {
        form,
        uploadMutation,
        runMutation,
        confirmMutation,
        list,
        detail,
        select,
        selectedId,
        page,
        setPage,
        previewMutation,
        previewUrl,
        accept,
        canAccept,
        contextError,
        retry,
        startNew,
    }
}

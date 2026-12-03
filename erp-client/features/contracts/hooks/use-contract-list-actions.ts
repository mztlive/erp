"use client"

import * as React from "react"
import type { ContractsUrlState } from "../lib/contracts-url-state"
import {
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import { downloadListCsv } from "@/lib/list-export"
import { reportOperationProblem } from "@/lib/system-feedback"

import { toast } from "@/components/ui/toast"
import { useCreateContractExportJobMutation } from "@/features/contracts/hooks/queries"
import type { UploadContractPdfResult } from "@/features/contracts/types"

export function useContractListActions({
    query,
    filteredCount,
}: {
    query: ContractsUrlState
    filteredCount: number
}) {
    const [highlightedContractId, setHighlightedContractId] = React.useState<
        string | null
    >(null)

    const exportMutation = useCreateContractExportJobMutation()

    const handleUploadSuccess = React.useCallback(
        (result: UploadContractPdfResult) => {
            toast.add({
                title: "合同 PDF 已归档",
                description: `${result.contractNo} · v${result.revisionNo} 已可引用建单`,
                type: "success",
                timeout: 4000,
            })
            setHighlightedContractId(result.contractId)
        },
        [],
    )

    const handleExport = React.useCallback(async () => {
        if (filteredCount === 0) return
        try {
            const file = await exportMutation.mutateAsync(query)
            downloadListCsv(file.content, file.fileName)
        } catch (error) {
            if (
                isDuplicateActiveTransferError(error) ||
                isCancelledTransferError(error)
            )
                return
            reportOperationProblem(error, { title: "导出失败" })
        }
    }, [exportMutation, filteredCount, query])

    return {
        highlightedContractId,
        exportPending: exportMutation.isPending,
        handleUploadSuccess,
        handleExport,
    }
}

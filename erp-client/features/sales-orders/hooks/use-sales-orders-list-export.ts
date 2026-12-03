import { useMutation } from "@tanstack/react-query"
import type { SalesOrdersListQuery } from "../api/contracts"
import { salesOrderExportQuery } from "../api/sales-orders-list"
import {
    runDataTransfer,
    downloadTransfer,
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
export const useSalesOrdersListExport = (
    query: SalesOrdersListQuery,
    total: number,
) => {
    const mutation = useMutation({
        mutationFn: async () => {
            const result = await runDataTransfer(
                "sales_orders",
                salesOrderExportQuery(query),
            )
            downloadTransfer(result)
        },
        onError: (error) => {
            if (
                isDuplicateActiveTransferError(error) ||
                isCancelledTransferError(error)
            )
                return
            toast.add({
                title: "导出失败",
                description: getErrorMessage(error, "请重新查询后重试"),
                type: "error",
            })
        },
    })
    return {
        exportCsv: () => {
            if (total > 0) mutation.mutate()
        },
        isExporting: mutation.isPending,
    }
}

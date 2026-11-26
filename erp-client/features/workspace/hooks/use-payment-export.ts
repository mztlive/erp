"use client"

import { useScopeExcelExport } from "@/lib/use-scope-list-export"
import { exportWorkspacePaymentTasksExcel } from "../api/payment-export"

export function usePaymentExport() {
    return useScopeExcelExport(exportWorkspacePaymentTasksExcel)
}

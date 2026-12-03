"use client"

import { fetchCustomerImportResultRows } from "@/features/customers/api/import"
import { downloadCustomerImportResults } from "@/features/customers/lib/customer-import-workbook"
import { fetchBrandImportFailures } from "@/features/master-data/api/brand-import"
import { downloadBrandFailures } from "@/features/master-data/lib/brand-import"
import { isApiError } from "@/lib/api/errors"
import type { TaskCenterItemView } from "@/lib/background-jobs"
import { downloadSupplierFailures } from "@/lib/supplier-import"
import { createWorkbook, downloadWorkbook } from "@/lib/xlsx"
import { fetchOwnBackgroundJobItems, fetchProductImportResults } from "../api"
import { fetchSupplierImportFailures } from "../api/supplier-import"
import { IMPORT_RESULT_LABELS } from "../labels"
import { downloadProductImportResults } from "./product-import-results"

async function downloadOwnItemsFallback(item: TaskCenterItemView) {
    const pageSize = 100
    const firstPage = await fetchOwnBackgroundJobItems(
        item.id,
        1,
        "failed",
        pageSize,
    )
    const allItems = [...firstPage.items]
    const totalPages = Math.max(1, Math.ceil(firstPage.total / pageSize))
    for (let page = 2; page <= totalPages; page += 1) {
        const nextPage = await fetchOwnBackgroundJobItems(
            item.id,
            page,
            "failed",
            pageSize,
        )
        allItems.push(...nextPage.items)
        if (nextPage.items.length === 0) break
    }
    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet("失败明细")
    sheet.addRow(["行号", "对象标识", "结果状态", "原因说明"])
    for (const row of allItems) {
        sheet.addRow([
            row.source_row_no ?? row.item_no,
            row.object_id ?? "",
            row.result_code === "outcome_unknown" ? "结果待核对" : "执行失败",
            row.result_summary ?? "",
        ])
    }
    await downloadWorkbook(
        workbook,
        `${item.task_no || "import"}-failures.xlsx`,
    )
}

async function runWithMissingSourceFallback(
    item: TaskCenterItemView,
    downloadDomainFailures: () => Promise<void>,
) {
    try {
        await downloadDomainFailures()
    } catch (error) {
        if (
            isApiError(error) &&
            (error.status === 404 || error.status === 410)
        ) {
            await downloadOwnItemsFallback(item)
            return
        }
        throw error
    }
}

export async function downloadRowImportFailures(item: TaskCenterItemView) {
    switch (item.domain_job_type) {
        case "PRODUCT_IMPORT": {
            await runWithMissingSourceFallback(item, async () => {
                const results = await fetchProductImportResults(
                    item.id,
                    "failed",
                )
                await downloadProductImportResults(
                    results,
                    "failed",
                    item.task_no,
                )
            })
            return
        }
        case "CUSTOMER_IMPORT": {
            await runWithMissingSourceFallback(item, async () => {
                const rows = await fetchCustomerImportResultRows(
                    item.id,
                    "failed",
                )
                await downloadCustomerImportResults(
                    rows,
                    IMPORT_RESULT_LABELS.failed,
                    item.task_no,
                )
            })
            return
        }
        case "BRAND_IMPORT": {
            await runWithMissingSourceFallback(item, async () => {
                const data = await fetchBrandImportFailures(item.id)
                await downloadBrandFailures(data.rows, data.results)
            })
            return
        }
        case "SUPPLIER_IMPORT": {
            await runWithMissingSourceFallback(item, async () => {
                const data = await fetchSupplierImportFailures(item.id)
                await downloadSupplierFailures(data.rows, data.results)
            })
            return
        }
        default:
            await downloadOwnItemsFallback(item)
    }
}

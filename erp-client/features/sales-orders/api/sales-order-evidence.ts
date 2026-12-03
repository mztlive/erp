import { apiGetBlob } from "@/lib/api"
import { downloadBlob } from "@/lib/download-blob"

/** 按销售单来源重新核验凭证关系后读取文件。 */
export function fetchSalesOrderEvidenceBlob(
    salesOrderId: string,
    assetId: string,
    signal?: AbortSignal,
): Promise<Blob> {
    return apiGetBlob(
        `/admin/sales-orders/${encodeURIComponent(salesOrderId)}/evidence-files/${encodeURIComponent(assetId)}/download`,
        { signal, timeoutMs: 30_000, cache: "no-store" },
    )
}

export async function downloadSalesOrderEvidence(
    salesOrderId: string,
    assetId: string,
    fileName: string,
): Promise<void> {
    const blob = await fetchSalesOrderEvidenceBlob(salesOrderId, assetId)
    downloadBlob(blob, fileName)
}

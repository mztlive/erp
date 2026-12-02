"use client"

import { DeliveryImportPreview } from "@/features/delivery-arrangements/components/delivery-import-preview"
import type { RegionIndex } from "@/features/regions"
import type { DeliveryImportPreview as DeliveryImportPreviewResult } from "../lib/sales-delivery-import"

export function SalesDeliveryImportPreview({
    result,
    regions,
    filename,
    prefix,
    onDownloadIssues,
}: {
    result: DeliveryImportPreviewResult
    regions: RegionIndex
    filename: string
    prefix: string
    onDownloadIssues: () => void
}) {
    return (
        <DeliveryImportPreview
            groups={result.groups.map((group) => ({
                key: group.line.rowKey,
                label: group.label,
                unitName: group.unitName,
                changes: group.changes,
                summary: group.summary,
                blocking: !group.summary.complete,
            }))}
            issues={result.issues}
            skipped={result.skipped}
            regions={regions}
            filename={filename}
            prefix={prefix}
            allowPartial={false}
            onDownloadIssues={onDownloadIssues}
        />
    )
}

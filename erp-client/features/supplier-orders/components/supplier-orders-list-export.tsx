"use client"

import { BatchImpactPreview } from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { getErrorMessage } from "@/lib/api/errors"

export type SupplierOrdersListExportPreviewProps = {
    total: number
    filterSummary: string
    isPending: boolean
    isError: boolean
    error: unknown
    isRetry: boolean
    onConfirm: () => void
    onCancel: () => void
}

export function SupplierOrdersListExportPreview({
    total,
    filterSummary,
    isPending,
    isError,
    error,
    isRetry,
    onConfirm,
    onCancel,
}: SupplierOrdersListExportPreviewProps) {
    return (
        <div className="min-w-0 space-y-3 rounded-lg border border-border/60 bg-background p-4">
            <BatchImpactPreview
                title="导出当前筛选全部"
                description="按当前筛选条件导出，不限于当前页；结果 7 天内可下载，下载时将重新校验权限。"
                filterSummary={filterSummary}
                selectionScope="当前筛选全部"
                estimated={total}
                processable={total}
                skipped={0}
                background
                sensitiveFields={["收货地址", "手机号", "未授权成本金额"]}
                skippedReason="无权限字段以打码形式导出，默认列不含收货地址"
            />
            <div className="flex flex-wrap gap-2">
                {isError ? (
                    <p
                        className="w-full text-body-compact text-destructive"
                        aria-live="polite"
                    >
                        {getErrorMessage(
                            error,
                            "导出任务创建失败，可按原筛选条件重试。",
                        )}
                    </p>
                ) : null}
                <LoadingButton
                    id="supplier-orders-list-export-confirm"
                    loading={isPending}
                    type="button"
                    size="sm"
                    disabled={isPending}
                    onClick={onConfirm}
                >
                    {isPending
                        ? isRetry
                            ? "重试中…"
                            : "导出中…"
                        : isRetry
                          ? "按原条件重试"
                          : "确认导出"}
                </LoadingButton>
                <Button
                    id="supplier-orders-list-export-cancel"
                    type="button"
                    size="sm"
                    variant="ghost"
                    disabled={isPending}
                    onClick={onCancel}
                >
                    取消
                </Button>
            </div>
        </div>
    )
}

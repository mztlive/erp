"use client"

import Link from "next/link"
import { useQueryClient } from "@tanstack/react-query"
import { AlertTriangleIcon, ArrowUpRightIcon } from "lucide-react"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Progress, ProgressLabel } from "@/components/ui/progress"
import { StatusBadge } from "@/components/ui/status-badge"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"
import type { BackgroundJobItemView, BackgroundJobView } from "../api"
import { BrandImportFailures } from "./brand-import-failures"
import { SupplierImportFailures } from "./supplier-import-failures"

type DirectImportResultProps = {
    job: BackgroundJobView
    currentUserId?: string
}

/** 直接写入任务按真实行计数展示，待确认结果不被解释为确定失败。 */
export function DirectImportResult({
    job,
    currentUserId,
}: DirectImportResultProps) {
    const account = useAccountProfileQuery()
    const brand = job.domain_job_type === "BRAND_IMPORT"
    const client = useQueryClient()
    const resource = brand ? "product_brand" : "supplier"
    const permissions = account.data?.permissions
    const canList = hasPermission(permissions, `${resource}:list`)
    const canImport = hasPermission(permissions, `${resource}:create`)
    const finished = job.finished_at !== null
    const unprocessed = Math.max(0, job.total_count - job.processed_count)
    const needsAttention = job.failed_count > 0 || unprocessed > 0
    const id = `background-job-direct-import-${toAutomationIdSegment(job.id)}`
    const counts = [
        { label: "已写入", count: job.success_count },
        { label: "跳过", count: job.skipped_count },
        { label: "未成功", count: job.failed_count },
        { label: "未处理", count: unprocessed },
    ]

    return (
        <section className="space-y-4" aria-label="导入结果与后续处理">
            <div className="space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <h3 className="font-medium">
                        {finished ? "导入结果" : "导入进度"}
                    </h3>
                    <StatusBadge
                        tone={
                            !finished ||
                            job.status === "cancelled" ||
                            needsAttention
                                ? "warning"
                                : "success"
                        }
                        label={
                            !finished
                                ? "逐行即时生效"
                                : job.status === "cancelled"
                                  ? "已写入行保持生效"
                                  : needsAttention
                                    ? "部分已生效"
                                    : "已写入生效"
                        }
                        appearance="text"
                    />
                </div>
                <Progress
                    value={job.processed_count}
                    max={job.total_count || 1}
                    aria-label="已处理导入行数"
                >
                    <ProgressLabel>
                        已处理 {job.processed_count} / {job.total_count} 行
                    </ProgressLabel>
                </Progress>
                {!finished && (
                    <p className="text-xs text-muted-foreground">
                        每处理成功一行即立即写入生效；中途取消仅停止未处理行，不会回滚已写入行。
                    </p>
                )}
                {job.status === "cancelled" && (
                    <Alert variant="warning">
                        <AlertTriangleIcon
                            className="size-4"
                            aria-hidden="true"
                        />
                        <AlertDescription>
                            任务已取消，已成功写入的{" "}
                            <span className="num">{job.success_count}</span>{" "}
                            行仍保持生效，不会回滚；未处理行不再执行。
                        </AlertDescription>
                    </Alert>
                )}
            </div>
            <dl className="grid grid-cols-2 gap-3">
                {counts.map(({ label, count }) => (
                    <div key={label} className="rounded-lg border px-3 py-2">
                        <dt className="text-xs text-muted-foreground">
                            {label}
                        </dt>
                        <dd className="num mt-1 font-medium">{count}</dd>
                    </div>
                ))}
            </dl>
            <div className="space-y-2 text-muted-foreground">
                <p>
                    {brand
                        ? "成功行已建立品牌。已有品牌核对后跳过，原状态和 Logo 保持不变。"
                        : "成功行已登记供应商资料。重复供应商按逐行说明跳过，已有资料不会重复创建。"}
                </p>
                {job.failed_count > 0 && (
                    <p>
                        未成功行包括执行失败和结果待核对。请先核对各行原因；结果待核对时先查看已有资料，避免重复办理。
                    </p>
                )}
                {unprocessed > 0 && (
                    <p>
                        {finished
                            ? `还有 ${unprocessed} 行未处理，任务已结束，这些行不会继续执行。`
                            : `还有 ${unprocessed} 行未处理，任务将继续执行，可稍后回来查看。`}
                    </p>
                )}
                {finished && needsAttention && (
                    <p>
                        {brand
                            ? "下载待处理行，修正后到品牌列表重新导入。仅原提交人且仍有品牌创建权限时可下载。"
                            : "下载待处理行，核对结果后修正文件，再到供应商列表导入。下载文件仅限原提交人，并重新检查当前权限。"}
                    </p>
                )}
            </div>
            {!brand &&
                finished &&
                needsAttention &&
                job.requested_by === currentUserId &&
                canImport && <SupplierImportFailures jobId={job.id} />}
            {brand &&
                finished &&
                needsAttention &&
                job.requested_by === currentUserId &&
                canImport && <BrandImportFailures jobId={job.id} />}
            {canList && (
                <Button
                    id={`${id}-open-list`}
                    onClick={() => {
                        if (brand)
                            void client.invalidateQueries({
                                queryKey: ["master-data"],
                            })
                    }}
                    variant="outline"
                    render={
                        <Link
                            href={
                                brand
                                    ? "/master-data/brands"
                                    : "/master-data/suppliers"
                            }
                        />
                    }
                >
                    {brand ? "前往品牌列表" : "前往供应商列表"}
                    <ArrowUpRightIcon data-icon="inline-end" aria-hidden />
                </Button>
            )}
        </section>
    )
}

/** 只把后端明确保存为人类名称的导入对象字段显示为名称。 */
export function DirectImportItemIdentity({
    item,
}: {
    item: BackgroundJobItemView
}) {
    const account = useAccountProfileQuery()
    const name =
        item.object_type === "product_import_row" ||
        item.object_type === "supplier_import_row" ||
        item.object_type === "brand_import_row" ||
        item.object_type === "customer_import_row"
            ? item.object_id
            : null
    const type = item.result_object_type
    const resource =
        type === "product" ||
        type === "supplier" ||
        type === "product_brand" ||
        type === "customer"
            ? type
            : null
    const canRead =
        resource &&
        hasPermission(
            account.data?.permissions,
            `${resource}:${resource === "product_brand" ? "list" : "detail"}`,
        )
    const directory = {
        product: "/master-data/products",
        supplier: "/master-data/suppliers",
        product_brand: "/master-data/brands",
        customer: "/sales/customers",
    }
    const label = {
        product: "查看商品资料",
        supplier: "查看供应商资料",
        product_brand: "查看品牌资料",
        customer: "查看客户资料",
    }
    const href =
        resource && item.result_object_id
            ? `${directory[resource]}/${encodeURIComponent(item.result_object_id)}${resource === "customer" ? "" : "?section=overview"}`
            : null

    return (
        <>
            {name && <p className="mt-1 font-medium">{name}</p>}
            {resource && canRead && href && (
                <Button
                    id={`background-job-import-item-${toAutomationIdSegment(item.id)}-open-object`}
                    size="sm"
                    variant="link"
                    className="mt-1 h-auto px-0"
                    render={<Link href={href} />}
                >
                    {label[resource]}
                    <ArrowUpRightIcon data-icon="inline-end" aria-hidden />
                </Button>
            )}
        </>
    )
}

/** 记录缺少结果时显示未处理，不能按任务终态推断本行已执行。 */
export function directImportItemResultLabel(item: BackgroundJobItemView) {
    if (item.result_code === "outcome_unknown") return "结果待核对"
    switch (item.status) {
        case "success":
            return "已写入"
        case "skipped":
            return "已跳过"
        case "failed":
            return "执行失败"
        default:
            return "未处理"
    }
}

"use client"

import { ArrowUpRightIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { StatusBadge, type StatusTone } from "@/components/ui/status-badge"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { PermissionGuard } from "@/features/auth/components/permission-guard"
import { useRouter } from "@/lib/navigation"
import type { BackgroundJobView } from "../api"

type DomainJobPresentation = {
    title: string
    effectTone?: StatusTone
    effectLabel?: string
    description: string
    href?: string
    actionLabel?: string
    permission?: string
    showRowCounts?: boolean
    syncCounts?: boolean
}

const historicExportRoutes: Record<
    string,
    { href: string; actionLabel: string; permission: string }
> = {
    SALES_ORDER_EXPORT: {
        href: "/sales/orders",
        actionLabel: "打开销售单列表",
        permission: "sales_order:list",
    },
    INVENTORY_LEDGER_EXPORT: {
        href: "/inventory",
        actionLabel: "打开库存台账",
        permission: "stock_balance:list",
    },
    CONTRACT_EXPORT: {
        href: "/sales/contracts",
        actionLabel: "打开合同列表",
        permission: "contract:list",
    },
    supplier_fulfillment_order_export: {
        href: "/supplier-api/orders",
        actionLabel: "打开供应商订单",
        permission: "supplier_fulfillment_order:list",
    },
}

function connectionPresentation(
    job: BackgroundJobView,
    catalog: boolean,
): DomainJobPresentation {
    const operation = catalog ? "目录同步" : "连接检测"
    const completed = job.status === "succeeded"
    const cancelled = job.status === "cancelled"
    const failed = job.status === "failed"
    const href = job.domain_job_id
        ? `/supplier-api/catalog?connectionId=${encodeURIComponent(job.domain_job_id)}`
        : "/supplier-api/connections"
    return {
        title: completed
            ? `${operation}已完成`
            : cancelled
              ? `${operation}已取消`
              : failed
                ? `${operation}未完成`
                : `${operation}进度`,
        effectTone: catalog
            ? completed
                ? "success"
                : job.success_count > 0
                  ? "warning"
                  : "neutral"
            : "neutral",
        effectLabel: catalog
            ? completed
                ? "目录已更新"
                : job.success_count > 0
                  ? "部分已同步"
                  : "正在同步目录"
            : "只读检测 · 不改业务数据",
        description: catalog
            ? "请在连接资料中核对同步记录、目录更新时间和当前商品可用情况。同步进行中请勿重复触发。"
            : "只读检测外部连接器状态，不会修改业务数据；请在连接资料中查看本次检测记录和失败原因。",
        href,
        permission: job.domain_job_id
            ? "supplier_api_connection:detail"
            : "supplier_api_connection:list",
        actionLabel: catalog ? "查看目录同步记录" : "查看连接检测记录",
        syncCounts: catalog,
    }
}

function domainJobPresentation(job: BackgroundJobView): DomainJobPresentation {
    switch (job.domain_job_type) {
        case "SUPPLIER_HEALTH_CHECK":
            return connectionPresentation(job, false)
        case "SUPPLIER_CATALOG_SYNC":
            return connectionPresentation(job, true)
        case "LEGACY_IMPORT": {
            const notYetApplied =
                job.processed_count === 0 &&
                job.success_count === 0 &&
                job.failed_count === 0 &&
                job.status !== "succeeded"
            return {
                title: "历史期初导入结果",
                effectTone: notYetApplied ? "warning" : "info",
                effectLabel: notYetApplied ? "尚未写入台账" : "期初批次处理",
                description: notYetApplied
                    ? "当前尚未写入台账，请前往期初导入批次详情页完成预检、部门核对后再行处理。"
                    : "请前往期初导入批次详情页，查看预检结果、部门核对进度及导入明细。",
                href: job.domain_job_id
                    ? `/governance/imports/${encodeURIComponent(job.domain_job_id)}?section=result`
                    : "/governance/imports",
                actionLabel: job.domain_job_id
                    ? "查看导入批次结果"
                    : "打开历史期初导入",
                permission: "legacy_import_batch:list",
                showRowCounts: !notYetApplied,
            }
        }
        default: {
            const historic = job.domain_job_type
                ? historicExportRoutes[job.domain_job_type]
                : undefined
            if (historic) {
                return {
                    title: "历史导出记录",
                    description:
                        "此记录使用旧导出流程，当前任务页无法恢复其下载。请返回对应业务列表核对范围并重新导出。",
                    ...historic,
                }
            }
            return {
                title: "执行记录",
                description:
                    "暂无法直接跳转至对应业务页面，请凭任务号联系管理员核对处理结果。",
            }
        }
    }
}

/** 仅处理实际登记到后台任务集合的业务类型；未知类型保留可核对的执行记录。 */
export function DomainJobResult({ job }: { job: BackgroundJobView }) {
    const router = useRouter()
    const presentation = domainJobPresentation(job)
    const href = presentation.href
    return (
        <section className="space-y-3" aria-label="业务执行结果">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="font-medium">{presentation.title}</h3>
                {presentation.effectLabel && (
                    <StatusBadge
                        tone={presentation.effectTone ?? "neutral"}
                        label={presentation.effectLabel}
                        appearance="text"
                    />
                )}
            </div>
            <p className="text-muted-foreground">{presentation.description}</p>
            {presentation.syncCounts && (
                <dl className="grid grid-cols-3 gap-3">
                    {[
                        ["已同步", job.success_count],
                        ["跳过", job.skipped_count],
                        ["失败", job.failed_count],
                    ].map(([label, count]) => (
                        <div
                            key={label}
                            className="rounded-lg border px-3 py-2"
                        >
                            <dt className="text-xs text-muted-foreground">
                                {label}
                            </dt>
                            <dd className="num mt-1 font-medium">{count}</dd>
                        </div>
                    ))}
                </dl>
            )}
            {presentation.showRowCounts && (
                <dl className="grid grid-cols-2 gap-3">
                    {[
                        ["成功行数", job.success_count],
                        ["跳过行数", job.skipped_count],
                        ["失败行数", job.failed_count],
                        [
                            "未处理行数",
                            Math.max(0, job.total_count - job.processed_count),
                        ],
                    ].map(([label, count]) => (
                        <div key={label}>
                            <dt className="text-xs text-muted-foreground">
                                {label}
                            </dt>
                            <dd className="num mt-1 font-medium">{count}</dd>
                        </div>
                    ))}
                </dl>
            )}
            {href && presentation.permission && (
                <PermissionGuard permission={presentation.permission}>
                    <Button
                        id={`background-jobs-domain-${toAutomationIdSegment(job.id)}-open`}
                        type="button"
                        variant="outline"
                        onClick={() => router.push(href)}
                    >
                        {presentation.actionLabel}
                        <ArrowUpRightIcon data-icon="inline-end" />
                    </Button>
                </PermissionGuard>
            )}
        </section>
    )
}

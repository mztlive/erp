import type { StatusTone } from "@/components/ui/status-badge"
import type {
    BusinessEffectStatus,
    TaskCenterFamily,
    TaskCenterItemView,
} from "@/lib/background-jobs"
import { BUSINESS_EFFECT_LABELS, formatJobDateTime } from "../labels"

export type TaskActionKind =
    | "download_export"
    | "download_row_failures"
    | "recover_batch"
    | "open_detail"
    | "open_target_route"
    | "cancel_task"

export type TaskActionDescriptor = {
    kind: TaskActionKind
    label: string
    href?: string
    variant?: "default" | "outline" | "destructive" | "ghost"
    disabled?: boolean
}

export type TaskMetric = {
    key: string
    label: string
    value: number
    tone: StatusTone
}

export type TaskPresentation = {
    family: TaskCenterFamily
    statusTone: StatusTone
    statusLabel: string
    effectTone: StatusTone
    effectLabel: string
    effectDescription: string
    stageText: string
    showRowFraction: boolean
    progressMode: "indeterminate" | "determinate" | "none"
    progressValue: number
    progressMax: number
    progressText: string | null
    metrics: TaskMetric[]
    subtitle: string | null
    expiryText: string | null
    isExpired: boolean
    warningText: string | null
    guidanceText: string | null
    resolvedTargetRoute: string | null
    primaryAction: TaskActionDescriptor | null
    secondaryActions: TaskActionDescriptor[]
    ownerDownloadRestricted: boolean
}

function metaString(
    meta: Record<string, unknown> | null,
    key: string,
): string | null {
    const val = meta?.[key]
    return typeof val === "string" && val.trim() ? val.trim() : null
}

function metaNumber(
    meta: Record<string, unknown> | null,
    key: string,
): number | null {
    const val = meta?.[key]
    return typeof val === "number" && Number.isFinite(val) ? val : null
}

function metaBoolean(
    meta: Record<string, unknown> | null,
    key: string,
): boolean | null {
    const val = meta?.[key]
    return typeof val === "boolean" ? val : null
}

const CONTRACT_STAGE_LABELS: Record<string, string> = {
    ready: "待开始识别",
    reading_file: "读取合同文件",
    ocr: "OCR 识别中",
    ai_extract: "AI 字段提取中",
    preparing_review: "生成核对草稿",
    review_pending: "待人工核对确认",
    confirmed: "已确认归档",
    failed: "识别失败",
}

const SELECTION_STAGE_LABELS: Record<string, string> = {
    queued: "排队等待生成选品册",
    snapshot: "正在锁定商品快照",
    search: "正在建立搜索索引",
    images: "正在处理商品图片",
    write: "正在写入陈列结果",
}

export function effectToneOf(status: BusinessEffectStatus): StatusTone {
    switch (status) {
        case "none_readonly":
            return "neutral"
        case "not_yet_applied":
            return "warning"
        case "partially_applied":
            return "warning"
        case "fully_applied":
            return "success"
        case "unknown_needs_reconcile":
            return "warning"
    }
}

export function resolveTaskTargetRoute(
    item: TaskCenterItemView,
): string | null {
    if (
        (item.source === "contract_import" ||
            item.domain_job_type === "CONTRACT_IMPORT") &&
        item.status !== "succeeded" &&
        item.target_route === "/sales/contracts"
    ) {
        return "/sales/contracts?upload=1"
    }
    return item.target_route ?? null
}

function isExportExpired(item: TaskCenterItemView, nowSecs: number): boolean {
    if (item.is_active) return false
    if (item.result_expires_at !== null && item.result_expires_at <= nowSecs) {
        return true
    }
    if (
        item.status === "succeeded" &&
        (!item.can_download || item.stage === "expired")
    ) {
        return true
    }
    return false
}

function resolveExportPresentation(
    item: TaskCenterItemView,
    nowSecs: number,
    targetRoute: string | null,
): TaskPresentation {
    const mode = metaString(item.detail_meta, "mode")
    const modeText =
        item.transfer_kind === "product_pool_excel"
            ? mode === "external"
                ? "对外版（已隐藏内部信息）"
                : mode === "internal"
                  ? "对内版（含内部参考信息）"
                  : null
            : null
    const subtitleParts = [item.file_name, modeText].filter(Boolean)
    const subtitle = subtitleParts.length > 0 ? subtitleParts.join(" · ") : null
    const expired = isExportExpired(item, nowSecs)

    const base = {
        family: "export" as const,
        effectTone: "neutral" as const,
        effectLabel: BUSINESS_EFFECT_LABELS.none_readonly,
        effectDescription: "只读查询导出，不会修改任何业务数据。",
        showRowFraction: false,
        progressValue: 0,
        progressMax: 1,
        progressText: null,
        metrics: [] as TaskMetric[],
        subtitle,
        isExpired: expired,
        resolvedTargetRoute: targetRoute,
        ownerDownloadRestricted: false,
    }

    if (item.is_active) {
        const secondaryActions: TaskActionDescriptor[] = []
        if (targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: "查看来源页面",
                href: targetRoute,
                variant: "outline",
            })
        }
        if (item.source === "background_job" && item.can_cancel) {
            secondaryActions.push({
                kind: "cancel_task",
                label: "取消导出",
                variant: "outline",
            })
        }
        return {
            ...base,
            statusTone: "info",
            statusLabel: item.status === "pending" ? "等待生成" : "生成文件中",
            stageText:
                item.stage_label ||
                (item.status === "pending"
                    ? "等待生成导出文件"
                    : "正在生成导出文件"),
            progressMode: "indeterminate",
            expiryText: null,
            warningText: null,
            guidanceText: "可继续其他操作，生成完成后可在任务盒子直接下载。",
            primaryAction: null,
            secondaryActions,
        }
    }

    if (item.status === "succeeded" && !expired && item.can_download) {
        return {
            ...base,
            statusTone: "success",
            statusLabel: "文件已就绪",
            stageText: item.stage_label || "导出文件已就绪",
            progressMode: "none",
            expiryText: item.result_expires_at
                ? `有效期至 ${formatJobDateTime(item.result_expires_at)}`
                : "文件在保留期内可下载",
            warningText: null,
            guidanceText: "点击下载即可保存文件；下载时将按当前账号权限核验。",
            primaryAction: {
                kind: "download_export",
                label: "下载导出文件",
                variant: "default",
            },
            secondaryActions: targetRoute
                ? [
                      {
                          kind: "open_target_route",
                          label: "打开来源页面",
                          href: targetRoute,
                          variant: "outline",
                      },
                  ]
                : [],
        }
    }

    if (item.status === "succeeded" && expired) {
        return {
            ...base,
            statusTone: "warning",
            statusLabel: "文件已过期",
            stageText: item.stage_label || "导出文件已过期",
            progressMode: "none",
            expiryText: item.result_expires_at
                ? `已于 ${formatJobDateTime(item.result_expires_at)} 过期`
                : "文件已过期不可用",
            warningText: "导出文件已过期不可用，请返回原业务列表重新导出。",
            guidanceText:
                "只读导出文件不修改业务数据，回到业务页重新发起即可。",
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "返回重新导出",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
        }
    }

    if (item.status === "cancelled") {
        return {
            ...base,
            statusTone: "neutral",
            statusLabel: "已取消",
            stageText: item.stage_label || "已取消导出",
            progressMode: "none",
            expiryText: null,
            warningText: null,
            guidanceText:
                "未修改任何业务数据；如需文件，请返回业务页重新导出。",
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "返回重新导出",
                      href: targetRoute,
                      variant: "outline",
                  }
                : null,
            secondaryActions: [],
        }
    }

    return {
        ...base,
        statusTone: "destructive",
        statusLabel: "导出失败",
        stageText: item.stage_label || "导出生成失败",
        progressMode: "none",
        expiryText: null,
        warningText:
            item.error_summary ||
            "导出未能生成可下载文件，请缩小筛选范围后重试。",
        guidanceText: "未生成可下载文件，请返回原业务列表缩小范围并重新导出。",
        primaryAction: targetRoute
            ? {
                  kind: "open_target_route",
                  label: "返回缩小范围并重试",
                  href: targetRoute,
                  variant: "default",
              }
            : null,
        secondaryActions: [],
    }
}

function resolvePreviewImportPresentation(
    item: TaskCenterItemView,
    nowSecs: number,
    targetRoute: string | null,
): TaskPresentation {
    const isContract =
        item.source === "contract_import" ||
        item.domain_job_type === "CONTRACT_IMPORT"
    const issueCount = metaNumber(item.detail_meta, "issue_count") ?? 0
    const mergeCount = metaNumber(item.detail_meta, "merge_count") ?? 0
    const pageCount = metaNumber(item.detail_meta, "page_count")
    const contractNo = metaString(item.detail_meta, "contract_no")
    const inquiryNo = metaString(item.detail_meta, "inquiry_no")
    const resumeReason = metaString(item.detail_meta, "resume_reason")
    const previewExpiresAt =
        metaNumber(item.detail_meta, "preview_expires_at") ??
        item.result_expires_at

    const subtitleParts = [
        item.file_name,
        contractNo ? `合同号 ${contractNo}` : null,
        inquiryNo ? `询价单 ${inquiryNo}` : null,
        pageCount !== null ? `共 ${pageCount} 页` : null,
    ].filter(Boolean)
    const subtitle = subtitleParts.length > 0 ? subtitleParts.join(" · ") : null

    const metrics: TaskMetric[] = []
    if (issueCount > 0) {
        metrics.push({
            key: "issues",
            label: "校验异常",
            value: issueCount,
            tone: "destructive",
        })
    }
    if (mergeCount > 0) {
        metrics.push({
            key: "merges",
            label: "待合并项",
            value: mergeCount,
            tone: "warning",
        })
    }

    const stageFallback =
        (item.stage && CONTRACT_STAGE_LABELS[item.stage.toLowerCase()]) || null

    const expiryExpired =
        previewExpiresAt !== null && previewExpiresAt <= nowSecs
    const isExpiredOrStale =
        item.resume_state === "expired" ||
        item.resume_state === "stale" ||
        (!item.is_active &&
            item.status !== "succeeded" &&
            item.business_effect_status !== "fully_applied" &&
            expiryExpired)

    const expiryText = previewExpiresAt
        ? previewExpiresAt <= nowSecs
            ? `预览已于 ${formatJobDateTime(previewExpiresAt)} 过期`
            : `预览有效期至 ${formatJobDateTime(previewExpiresAt)}`
        : null

    if (item.is_active) {
        const secondaryActions: TaskActionDescriptor[] = []
        if (targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: isContract ? "查看合同页面" : "查看关联业务",
                href: targetRoute,
                variant: "outline",
            })
        }
        if (item.source === "background_job" && item.can_cancel) {
            secondaryActions.push({
                kind: "cancel_task",
                label: "取消任务",
                variant: "outline",
            })
        }
        return {
            family: "preview_import",
            statusTone: "info",
            statusLabel: item.status === "pending" ? "等待解析" : "解析校验中",
            effectTone: "warning",
            effectLabel: "业务尚未生效 · 需核对确认",
            effectDescription:
                "当前正在解析上传文件，未完成人工确认前不会写入业务数据。",
            stageText:
                item.stage_label ||
                stageFallback ||
                (isContract ? "正在识别合同内容" : "正在解析校验文件"),
            showRowFraction: false,
            progressMode: "indeterminate",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText,
            isExpired: false,
            warningText: null,
            guidanceText: "可先处理其他工作，解析完成后将提示核对并确认。",
            resolvedTargetRoute: targetRoute,
            primaryAction: null,
            secondaryActions,
            ownerDownloadRestricted: false,
        }
    }

    if (
        item.status === "succeeded" &&
        item.business_effect_status === "fully_applied"
    ) {
        return {
            family: "preview_import",
            statusTone: "success",
            statusLabel: "已确认生效",
            effectTone: "success",
            effectLabel: "已写入生效",
            effectDescription: isContract
                ? "合同已核对归档并生效。"
                : "导入内容已核对确认并写入业务数据。",
            stageText: item.stage_label || "已确认生效",
            showRowFraction: false,
            progressMode: "none",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText: null,
            guidanceText: "可在目标业务页面查看已确认的记录。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: isContract ? "查看已归档合同" : "查看关联业务",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    if (isExpiredOrStale) {
        const isStale = item.resume_state === "stale"
        return {
            family: "preview_import",
            statusTone: "destructive",
            statusLabel: isStale ? "业务已变更 · 预览已失效" : "预览已过期",
            effectTone: "warning",
            effectLabel: "业务尚未生效",
            effectDescription: "未执行写入操作，当前业务数据未发生变更。",
            stageText:
                item.stage_label ||
                (isStale ? "业务已变更，预览已失效" : "预览已过期"),
            showRowFraction: false,
            progressMode: "none",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText,
            isExpired: true,
            warningText:
                item.error_summary ||
                resumeReason ||
                (isStale
                    ? "原单据版本已变更，预览不可直接确认，请返回业务页面重新上传。"
                    : "预览已过期不可继续确认，请返回业务页面重新上传。"),
            guidanceText: "请返回业务页面重新上传文件并核对确认。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "返回重新上传",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    if (
        item.status === "review_pending" ||
        ((item.resume_state === "ready" || item.resume_state === "invalid") &&
            item.status !== "failed" &&
            item.status !== "cancelled")
    ) {
        const hasProblems =
            item.resume_state === "invalid" || issueCount > 0 || mergeCount > 0
        const problemBits = [
            issueCount > 0 ? `发现 ${issueCount} 项校验异常` : null,
            mergeCount > 0 ? `${mergeCount} 组配送/合并项待确认` : null,
        ].filter(Boolean)
        const warningMsg =
            [
                item.error_summary,
                resumeReason,
                problemBits.length > 0 ? problemBits.join("，") : null,
            ]
                .filter(Boolean)
                .join("；") || null

        const secondaryActions: TaskActionDescriptor[] = []
        if (!isContract && targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: "打开关联业务",
                href: targetRoute,
                variant: "outline",
            })
        }

        return {
            family: "preview_import",
            statusTone: "warning",
            statusLabel:
                item.resume_state === "invalid"
                    ? "校验存在问题 · 待处理"
                    : "待核对确认",
            effectTone: "warning",
            effectLabel: "仅完成解析预览，业务数据尚未生效",
            effectDescription:
                "业务尚未生效，必须经过人工核对并确认后才会写入业务。",
            stageText:
                item.stage_label || stageFallback || "解析完成，待人工核对确认",
            showRowFraction: false,
            progressMode: "none",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText,
            isExpired: false,
            warningText:
                warningMsg ||
                (hasProblems ? "存在待处理异常，请核对处理后再确认。" : null),
            guidanceText:
                "请先核对已有待确认预览并完成确认或作废，勿重复上传提交。",
            resolvedTargetRoute: targetRoute,
            primaryAction: isContract
                ? targetRoute
                    ? {
                          kind: "open_target_route",
                          label: "去核对并确认",
                          href: targetRoute,
                          variant: "default",
                      }
                    : null
                : {
                      kind: "open_detail",
                      label:
                          item.resume_state === "invalid"
                              ? "查看校验问题并核对"
                              : "核对并确认",
                      variant: "default",
                  },
            secondaryActions,
            ownerDownloadRestricted: false,
        }
    }

    return {
        family: "preview_import",
        statusTone: item.status === "cancelled" ? "neutral" : "destructive",
        statusLabel:
            item.status === "cancelled"
                ? "已取消"
                : isContract
                  ? "识别失败"
                  : "解析未完成",
        effectTone: "warning",
        effectLabel: "业务尚未生效",
        effectDescription: "解析未能完成，未写入任何业务数据。",
        stageText:
            item.stage_label ||
            stageFallback ||
            (item.status === "cancelled" ? "已取消解析" : "解析失败"),
        showRowFraction: false,
        progressMode: "none",
        progressValue: 0,
        progressMax: 1,
        progressText: null,
        metrics,
        subtitle,
        expiryText,
        isExpired: false,
        warningText:
            item.error_summary ||
            "解析未能完成，请返回业务页面检查文件后重新上传。",
        guidanceText: "业务尚未生效，请返回原业务页面重新上传。",
        resolvedTargetRoute: targetRoute,
        primaryAction: targetRoute
            ? {
                  kind: "open_target_route",
                  label: "返回重新上传",
                  href: targetRoute,
                  variant: "default",
              }
            : null,
        secondaryActions: [],
        ownerDownloadRestricted: false,
    }
}

function resolveBatchWritePresentation(
    item: TaskCenterItemView,
    targetRoute: string | null,
): TaskPresentation {
    const isAdoption = item.source === "catalog_adoption_batch"
    const connectionCode = metaString(item.detail_meta, "connection_code")
    const draftCount = metaNumber(item.detail_meta, "draft_count") ?? 0
    const readyCount = metaNumber(item.detail_meta, "ready_count") ?? 0
    const remainingCount = draftCount + readyCount
    const subtitleParts = [
        item.file_name,
        connectionCode ? `连接 ${connectionCode}` : null,
    ].filter(Boolean)
    const subtitle = subtitleParts.length > 0 ? subtitleParts.join(" · ") : null

    const metrics: TaskMetric[] = [
        {
            key: "succeeded",
            label: "已写入",
            value: item.success_count,
            tone: "success",
        },
        {
            key: "failed",
            label: "失败",
            value: item.failed_count,
            tone: item.failed_count > 0 ? "destructive" : "neutral",
        },
    ]
    if (item.unknown_count > 0) {
        metrics.push({
            key: "unknown",
            label: "待确认",
            value: item.unknown_count,
            tone: "warning",
        })
    }
    if (item.skipped_count > 0) {
        metrics.push({
            key: "skipped",
            label: "跳过",
            value: item.skipped_count,
            tone: "neutral",
        })
    }

    if (item.is_active) {
        const progressText =
            item.total_count > 0
                ? `已处理 ${item.processed_count} / ${item.total_count} 项`
                : null
        const secondaryActions: TaskActionDescriptor[] = []
        if (targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: isAdoption ? "查看采纳批次" : "查看关联业务",
                href: targetRoute,
                variant: "outline",
            })
        }
        if (item.source === "background_job" && item.can_cancel) {
            secondaryActions.push({
                kind: "cancel_task",
                label: "取消任务",
                variant: "outline",
            })
        }
        return {
            family: "batch_write",
            statusTone: "info",
            statusLabel: item.stage_label || "批量写入中",
            effectTone: item.success_count > 0 ? "warning" : "neutral",
            effectLabel: item.success_count > 0 ? "部分已写入" : "批量处理中",
            effectDescription:
                "正在逐批写入业务数据，请等待完成，切勿重复提交。",
            stageText: item.stage_label || "正在批量处理",
            showRowFraction: item.total_count > 0,
            progressMode:
                item.total_count > 0 ? "determinate" : "indeterminate",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText: "后台正在执行批量写入，请勿重复提交本批操作。",
            guidanceText: "可在任务盒子实时查看处理进度。",
            resolvedTargetRoute: targetRoute,
            primaryAction: null,
            secondaryActions,
            ownerDownloadRestricted: false,
        }
    }

    if (
        item.unknown_count > 0 ||
        item.business_effect_status === "unknown_needs_reconcile"
    ) {
        const recoverAction: TaskActionDescriptor | null =
            item.source === "background_job" && item.can_recover
                ? {
                      kind: "recover_batch",
                      label: "核对提交结果",
                      variant: "default",
                  }
                : targetRoute
                  ? {
                        kind: "open_target_route",
                        label: isAdoption
                            ? "前往核实入库结果"
                            : "前往业务页核实",
                        href: targetRoute,
                        variant: "default",
                    }
                  : null
        const secondaryActions: TaskActionDescriptor[] = []
        if (
            item.source === "background_job" &&
            item.can_recover &&
            targetRoute
        ) {
            secondaryActions.push({
                kind: "open_target_route",
                label: "打开关联业务",
                href: targetRoute,
                variant: "outline",
            })
        }
        return {
            family: "batch_write",
            statusTone: "warning",
            statusLabel: "结果待核对",
            effectTone: "warning",
            effectLabel: "部分结果待确认 · 请勿重复提交",
            effectDescription:
                "存在结果待确认行，请只读核对原操作记录，切勿重复提交。",
            stageText: item.stage_label || "结果待核对",
            showRowFraction: item.total_count > 0,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText:
                item.total_count > 0
                    ? `已处理 ${item.processed_count} / ${item.total_count} 项`
                    : null,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText: `存在 ${item.unknown_count} 行未收到确定回执，切勿重复提交整批任务！核对操作仅查询原记录，不会重复写入。`,
            guidanceText:
                item.source === "background_job" && item.can_recover
                    ? "请点击「核对提交结果」确认实际生效情况。"
                    : "请前往目标批次页核实入库结果。",
            resolvedTargetRoute: targetRoute,
            primaryAction: recoverAction,
            secondaryActions,
            ownerDownloadRestricted: false,
        }
    }

    if (
        isAdoption &&
        item.business_effect_status === "partially_applied" &&
        (item.status === "succeeded" || remainingCount > 0)
    ) {
        return {
            family: "batch_write",
            statusTone: "warning",
            statusLabel: "部分入库生效",
            effectTone: "warning",
            effectLabel: "部分已生效",
            effectDescription:
                remainingCount > 0
                    ? `已入库 ${item.success_count} 项，仍有 ${remainingCount} 项待处理草稿或待提交商品。`
                    : `已入库 ${item.success_count} 项，失败 ${item.failed_count} 项。`,
            stageText: item.stage_label || "部分入库生效",
            showRowFraction: item.total_count > 0,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText:
                item.total_count > 0
                    ? `已处理 ${item.processed_count} / ${item.total_count} 项`
                    : null,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText:
                remainingCount > 0
                    ? `仍有 ${remainingCount} 个待处理商品（草稿 ${draftCount} / 待提交 ${readyCount}），尚未全部入库。`
                    : item.error_summary,
            guidanceText: "已入库商品已生效；请前往采纳批次继续处理剩余商品。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "继续处理剩余商品",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    if (item.status === "review_pending") {
        return {
            family: "batch_write",
            statusTone: "warning",
            statusLabel: "待确认入库",
            effectTone: "warning",
            effectLabel: "业务尚未生效",
            effectDescription: "批量草稿已准备完成，等待最终确认入库。",
            stageText: item.stage_label || "待确认入库",
            showRowFraction: item.total_count > 0,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText: null,
            guidanceText: "请前往批次页面核对并提交入库。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "去确认入库",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    if (
        item.status === "succeeded" &&
        item.business_effect_status === "fully_applied" &&
        item.failed_count === 0
    ) {
        return {
            family: "batch_write",
            statusTone: "success",
            statusLabel: "全部写入生效",
            effectTone: "success",
            effectLabel: "已写入生效",
            effectDescription: "本批操作已全部写入生效，无需额外核对。",
            stageText: item.stage_label || "全部处理完成",
            showRowFraction: item.total_count > 0,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText: null,
            metrics,
            subtitle,
            expiryText: null,
            isExpired: false,
            warningText: null,
            guidanceText: "可在目标业务页面查看更新后的记录。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "查看业务结果",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    const partial = item.success_count > 0
    return {
        family: "batch_write",
        statusTone:
            item.status === "cancelled"
                ? "neutral"
                : partial
                  ? "warning"
                  : "destructive",
        statusLabel:
            item.status === "cancelled"
                ? "已取消"
                : partial
                  ? "部分写入生效"
                  : "批量执行失败",
        effectTone: partial ? "warning" : "neutral",
        effectLabel: partial ? "部分已生效" : "业务尚未生效",
        effectDescription: partial
            ? "成功行已写入生效且不会回滚；失败行请修正后单独补办，切勿整批重提。"
            : "本批未能写入生效，请核对原因后重新处理。",
        stageText:
            item.stage_label ||
            (partial
                ? "部分完成"
                : item.status === "cancelled"
                  ? "已取消"
                  : "执行失败"),
        showRowFraction: item.total_count > 0,
        progressMode: "none",
        progressValue: item.processed_count,
        progressMax: item.total_count || 1,
        progressText: null,
        metrics,
        subtitle,
        expiryText: null,
        isExpired: false,
        warningText:
            item.error_summary ||
            (partial ? "切勿整批重复提交，请仅处理失败行。" : null),
        guidanceText: "请前往业务页面核对逐行结果。",
        resolvedTargetRoute: targetRoute,
        primaryAction: targetRoute
            ? {
                  kind: "open_target_route",
                  label: isAdoption ? "处理失败商品" : "查看关联业务",
                  href: targetRoute,
                  variant: "default",
              }
            : null,
        secondaryActions: [],
        ownerDownloadRestricted: false,
    }
}

function resolveRowImportPresentation(
    item: TaskCenterItemView,
    targetRoute: string | null,
): TaskPresentation {
    const unprocessed = Math.max(0, item.total_count - item.processed_count)
    const ownerRestricted =
        metaBoolean(item.detail_meta, "owner_restricted_download") === true
    const hasFailureRows = item.failed_count > 0 || item.unknown_count > 0
    const canDownloadFailures =
        !ownerRestricted &&
        !item.is_active &&
        (item.can_download || hasFailureRows)

    const metrics: TaskMetric[] = [
        {
            key: "succeeded",
            label: "已写入",
            value: item.success_count,
            tone: "success",
        },
        {
            key: "skipped",
            label: "跳过",
            value: item.skipped_count,
            tone: "neutral",
        },
        {
            key: "failed",
            label: "失败",
            value: item.failed_count,
            tone: item.failed_count > 0 ? "destructive" : "neutral",
        },
    ]
    if (item.unknown_count > 0) {
        metrics.push({
            key: "unknown",
            label: "待核对",
            value: item.unknown_count,
            tone: "warning",
        })
    }
    if (!item.is_active && unprocessed > 0) {
        metrics.push({
            key: "unprocessed",
            label: "未处理",
            value: unprocessed,
            tone: "neutral",
        })
    }

    const progressText = `已处理 ${item.processed_count} / ${item.total_count} 行`

    if (item.is_active) {
        const secondaryActions: TaskActionDescriptor[] = []
        if (targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: "打开目标列表",
                href: targetRoute,
                variant: "outline",
            })
        }
        if (item.source === "background_job" && item.can_cancel) {
            secondaryActions.push({
                kind: "cancel_task",
                label: "取消任务",
                variant: "outline",
            })
        }
        return {
            family: "row_import",
            statusTone: "info",
            statusLabel: item.stage_label || "逐行导入中",
            effectTone: "warning",
            effectLabel: "逐行即时生效",
            effectDescription:
                "已处理成功的行已立即生效；取消仅停止未处理行，不会回滚已写入行。",
            stageText: item.stage_label || "逐行写入中",
            showRowFraction: true,
            progressMode:
                item.total_count > 0 ? "determinate" : "indeterminate",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText,
            metrics,
            subtitle: item.file_name,
            expiryText: null,
            isExpired: false,
            warningText: null,
            guidanceText:
                "已处理行即时生效；如需中止，取消不会回滚已经写入的行。",
            resolvedTargetRoute: targetRoute,
            primaryAction: null,
            secondaryActions,
            ownerDownloadRestricted: false,
        }
    }

    if (item.status === "cancelled") {
        return {
            family: "row_import",
            statusTone: "neutral",
            statusLabel: "已取消",
            effectTone: item.success_count > 0 ? "warning" : "neutral",
            effectLabel:
                item.success_count > 0
                    ? "已提交行保持生效（不会回滚）"
                    : "未写入业务数据",
            effectDescription:
                item.success_count > 0
                    ? `任务已停止，已成功写入的 ${item.success_count} 行仍保持生效、不会回滚；剩余 ${unprocessed} 行未执行。`
                    : "任务在写入前已取消，业务数据未变更。",
            stageText: item.stage_label || "已取消",
            showRowFraction: true,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText,
            metrics,
            subtitle: item.file_name,
            expiryText: null,
            isExpired: false,
            warningText:
                item.success_count > 0
                    ? `已提交的 ${item.success_count} 行不会回滚，仍保持生效。`
                    : null,
            guidanceText: ownerRestricted
                ? "仅原提交人可下载失败明细；请到目标列表核对已有资料。"
                : "请前往目标列表查看已生效记录。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "前往列表核对",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: canDownloadFailures
                ? [
                      {
                          kind: "download_row_failures",
                          label: "下载失败明细",
                          variant: "outline",
                      },
                  ]
                : [],
            ownerDownloadRestricted: ownerRestricted,
        }
    }

    if (item.unknown_count > 0) {
        const downloadAction: TaskActionDescriptor | null = canDownloadFailures
            ? {
                  kind: "download_row_failures",
                  label: "下载失败明细",
                  variant: "outline",
              }
            : null
        return {
            family: "row_import",
            statusTone: "warning",
            statusLabel: "部分结果待核对",
            effectTone: "warning",
            effectLabel: "存在结果待核对行",
            effectDescription:
                "已写入成功的行已立即生效；待核对行请先查看已有资料后再处理，避免重复创建。",
            stageText: item.stage_label || "导入结束（含待核对行）",
            showRowFraction: true,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText,
            metrics,
            subtitle: item.file_name,
            expiryText: null,
            isExpired: false,
            warningText: [
                `存在 ${item.unknown_count} 行结果待核对（系统不会自动重放），请先查看已有资料后再处理，避免重复创建。`,
                ownerRestricted ? "仅原提交人可下载失败明细。" : null,
            ]
                .filter(Boolean)
                .join(" "),
            guidanceText: "请先前往目标列表查询是否已创建，避免重复导入。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "前往列表核对",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: downloadAction ? [downloadAction] : [],
            ownerDownloadRestricted: ownerRestricted,
        }
    }

    if (item.failed_count > 0 || item.status === "failed") {
        const canDownload = canDownloadFailures
        const primaryAction: TaskActionDescriptor | null = canDownload
            ? {
                  kind: "download_row_failures",
                  label: "下载失败明细",
                  variant: "default",
              }
            : targetRoute
              ? {
                    kind: "open_target_route",
                    label: "前往列表核对",
                    href: targetRoute,
                    variant: "default",
                }
              : null
        const secondaryActions: TaskActionDescriptor[] = []
        if (canDownload && targetRoute) {
            secondaryActions.push({
                kind: "open_target_route",
                label: "前往列表",
                href: targetRoute,
                variant: "outline",
            })
        }
        return {
            family: "row_import",
            statusTone: item.success_count > 0 ? "warning" : "destructive",
            statusLabel: item.success_count > 0 ? "部分写入生效" : "导入失败",
            effectTone: item.success_count > 0 ? "warning" : "destructive",
            effectLabel: item.success_count > 0 ? "部分已生效" : "未写入生效",
            effectDescription:
                "已写入成功的行已立即生效；未成功行不会自动重跑。",
            stageText: item.stage_label || "导入已结束",
            showRowFraction: true,
            progressMode: "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText,
            metrics,
            subtitle: item.file_name,
            expiryText: null,
            isExpired: false,
            warningText:
                [
                    item.error_summary,
                    ownerRestricted ? "仅原提交人可下载失败明细。" : null,
                ]
                    .filter(Boolean)
                    .join(" ") || null,
            guidanceText: canDownload
                ? "请下载失败明细修正后，回到业务列表重新导入。"
                : "请在详情中核对失败原因，并前往业务列表修正后重新导入。",
            resolvedTargetRoute: targetRoute,
            primaryAction,
            secondaryActions,
            ownerDownloadRestricted: ownerRestricted,
        }
    }

    return {
        family: "row_import",
        statusTone: "success",
        statusLabel: "全部写入生效",
        effectTone: "success",
        effectLabel: "已写入生效",
        effectDescription: `已写入 ${item.success_count} 行，跳过 ${item.skipped_count} 行。`,
        stageText: item.stage_label || "全部写入完成",
        showRowFraction: true,
        progressMode: "none",
        progressValue: item.processed_count,
        progressMax: item.total_count || 1,
        progressText,
        metrics,
        subtitle: item.file_name,
        expiryText: null,
        isExpired: false,
        warningText: null,
        guidanceText: "可在目标业务列表查看新导入的资料。",
        resolvedTargetRoute: targetRoute,
        primaryAction: targetRoute
            ? {
                  kind: "open_target_route",
                  label: "前往目标列表",
                  href: targetRoute,
                  variant: "default",
              }
            : null,
        secondaryActions: [],
        ownerDownloadRestricted: false,
    }
}

function resolveBusinessTaskPresentation(
    item: TaskCenterItemView,
    targetRoute: string | null,
): TaskPresentation {
    const domain = item.domain_job_type

    if (domain === "SUPPLIER_HEALTH_CHECK") {
        const reachable = metaBoolean(item.detail_meta, "reachable")
        const latencyMs = metaNumber(item.detail_meta, "latency_ms")
        const connectionCode = metaString(item.detail_meta, "connection_code")
        const summaryBits = [
            reachable === true
                ? "连接可用"
                : reachable === false
                  ? "连接不可用"
                  : null,
            latencyMs !== null ? `响应耗时 ${latencyMs} ms` : null,
        ].filter(Boolean)

        return {
            family: "business_task",
            statusTone: item.is_active
                ? "info"
                : item.status === "succeeded"
                  ? "success"
                  : item.status === "cancelled"
                    ? "neutral"
                    : "destructive",
            statusLabel: item.is_active
                ? "探测连接中"
                : item.status === "succeeded"
                  ? "检测完成"
                  : item.status === "cancelled"
                    ? "已取消"
                    : "检测失败",
            effectTone: "neutral",
            effectLabel: "只读检测 · 不改业务数据",
            effectDescription: "仅检测外部供应商连接器连通性，不修改业务数据。",
            stageText:
                item.stage_label ||
                (item.is_active ? "正在探测外部连接器" : "连接检测已结束"),
            showRowFraction: false,
            progressMode: item.is_active ? "indeterminate" : "none",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics: [],
            subtitle:
                [
                    connectionCode ? `连接 ${connectionCode}` : null,
                    summaryBits.length > 0 ? summaryBits.join(" · ") : null,
                ]
                    .filter(Boolean)
                    .join(" · ") || null,
            expiryText: null,
            isExpired: false,
            warningText: item.error_summary,
            guidanceText: item.is_active
                ? "检测正在进行中，请勿重复触发。"
                : "请前往连接详情查看具体探测结果与历史记录。",
            resolvedTargetRoute: targetRoute,
            primaryAction:
                !item.is_active && targetRoute
                    ? {
                          kind: "open_target_route",
                          label: "查看连接详情",
                          href: targetRoute,
                          variant: "default",
                      }
                    : null,
            secondaryActions:
                item.is_active && targetRoute
                    ? [
                          {
                              kind: "open_target_route",
                              label: "查看连接详情",
                              href: targetRoute,
                              variant: "outline",
                          },
                      ]
                    : [],
            ownerDownloadRestricted: false,
        }
    }

    if (domain === "SUPPLIER_CATALOG_SYNC") {
        const connectionCode = metaString(item.detail_meta, "connection_code")
        const metrics: TaskMetric[] = [
            {
                key: "synced",
                label: "已同步",
                value: item.success_count,
                tone: "success",
            },
            {
                key: "skipped",
                label: "跳过",
                value: item.skipped_count,
                tone: "neutral",
            },
            {
                key: "failed",
                label: "失败",
                value: item.failed_count,
                tone: item.failed_count > 0 ? "destructive" : "neutral",
            },
        ]
        return {
            family: "business_task",
            statusTone: item.is_active
                ? "info"
                : item.status === "succeeded" && item.failed_count === 0
                  ? "success"
                  : item.status === "cancelled"
                    ? "neutral"
                    : item.success_count > 0
                      ? "warning"
                      : "destructive",
            statusLabel: item.is_active
                ? "目录同步中"
                : item.status === "succeeded" && item.failed_count === 0
                  ? "目录同步完成"
                  : item.status === "cancelled"
                    ? "已取消"
                    : item.success_count > 0
                      ? "部分同步成功"
                      : "目录同步失败",
            effectTone: item.is_active
                ? "neutral"
                : effectToneOf(item.business_effect_status),
            effectLabel: item.is_active
                ? "正在同步商品目录"
                : BUSINESS_EFFECT_LABELS[item.business_effect_status],
            effectDescription: item.is_active
                ? "正在从外部连接器拉取最新商品目录，请勿重复触发。"
                : "请在同步目录中核对已更新商品与失败记录。",
            stageText:
                item.stage_label ||
                (item.is_active ? "正在拉取供应商目录" : "同步任务已结束"),
            showRowFraction: item.total_count > 1,
            progressMode: item.is_active ? "indeterminate" : "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText:
                item.total_count > 1
                    ? `已处理 ${item.processed_count} / ${item.total_count} 项`
                    : null,
            metrics: item.is_active ? [] : metrics,
            subtitle: connectionCode ? `连接 ${connectionCode}` : null,
            expiryText: null,
            isExpired: false,
            warningText: item.error_summary,
            guidanceText: item.is_active
                ? "目录同步进行中，请勿重复触发同步。"
                : "请前往供应商同步目录查看更新详情。",
            resolvedTargetRoute: targetRoute,
            primaryAction:
                !item.is_active && targetRoute
                    ? {
                          kind: "open_target_route",
                          label: "查看同步目录",
                          href: targetRoute,
                          variant: "default",
                      }
                    : null,
            secondaryActions:
                item.is_active && targetRoute
                    ? [
                          {
                              kind: "open_target_route",
                              label: "查看同步目录",
                              href: targetRoute,
                              variant: "outline",
                          },
                      ]
                    : [],
            ownerDownloadRestricted: false,
        }
    }

    if (domain === "LEGACY_IMPORT") {
        const unprocessed = Math.max(0, item.total_count - item.processed_count)
        const notApplied = item.business_effect_status === "not_yet_applied"
        const metrics: TaskMetric[] = notApplied
            ? []
            : [
                  {
                      key: "succeeded",
                      label: "已写入",
                      value: item.success_count,
                      tone: "success",
                  },
                  {
                      key: "skipped",
                      label: "跳过",
                      value: item.skipped_count,
                      tone: "neutral",
                  },
                  {
                      key: "failed",
                      label: "失败",
                      value: item.failed_count,
                      tone: item.failed_count > 0 ? "destructive" : "neutral",
                  },
                  {
                      key: "unprocessed",
                      label: "未处理",
                      value: unprocessed,
                      tone: "neutral",
                  },
              ]
        return {
            family: "business_task",
            statusTone: item.is_active
                ? "info"
                : item.status === "cancelled"
                  ? "neutral"
                  : item.status === "failed"
                    ? "destructive"
                    : notApplied
                      ? "warning"
                      : item.status === "succeeded" && item.failed_count === 0
                        ? "success"
                        : "warning",
            statusLabel:
                item.status === "cancelled"
                    ? "已取消"
                    : item.status === "failed"
                      ? "期初导入失败"
                      : item.is_active
                        ? item.status === "running"
                            ? "期初应用中"
                            : "等待执行"
                        : notApplied
                          ? "待写入台账"
                          : item.status === "succeeded"
                            ? "已写入台账"
                            : "部分写入台账",
            effectTone: notApplied
                ? "warning"
                : effectToneOf(item.business_effect_status),
            effectLabel: notApplied
                ? "尚未写入台账"
                : BUSINESS_EFFECT_LABELS[item.business_effect_status],
            effectDescription:
                item.status === "cancelled" && notApplied
                    ? "任务已取消，本次未写入正式台账。"
                    : item.status === "failed" && notApplied
                      ? "本次期初导入未写入正式台账，请进入批次详情排查原因。"
                      : item.status === "running" && notApplied
                        ? "期初数据正在处理中，暂未完成正式台账写入。"
                        : notApplied
                          ? "当前尚未写入台账，请打开期初导入批次完成预检与核对。"
                          : "请前往期初导入批次详情查看部门核对与入账明细。",
            stageText:
                item.stage_label ||
                (notApplied
                    ? "尚未写入台账（请打开批次核对准备条件）"
                    : "期初导入处理"),
            showRowFraction: !notApplied && item.total_count > 0,
            progressMode: item.is_active
                ? item.total_count > 0
                    ? "determinate"
                    : "indeterminate"
                : "none",
            progressValue: item.processed_count,
            progressMax: item.total_count || 1,
            progressText:
                !notApplied && item.total_count > 0
                    ? `已处理 ${item.processed_count} / ${item.total_count} 行`
                    : null,
            metrics,
            subtitle: item.file_name,
            expiryText: null,
            isExpired: false,
            warningText:
                item.error_summary ||
                (item.status === "cancelled"
                    ? notApplied
                        ? "任务已取消，本次未写入正式台账。"
                        : "任务已取消，请进入批次详情核对实际入账结果。"
                    : item.status === "failed"
                      ? notApplied
                          ? "期初导入处理失败，本次未写入正式台账，请进入批次详情排查后重新准备。"
                          : "期初导入处理失败，请进入批次详情核对已处理明细。"
                      : notApplied && item.status === "pending"
                        ? "当前仍处于准备/预检阶段，暂未写入台账。"
                        : null),
            guidanceText: "请前往导入批次详情查看预检状态与明细。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "查看导入批次",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    if (
        item.source === "sales_selection_prepare" ||
        domain === "SALES_SELECTION_PREPARE"
    ) {
        const customerName = metaString(item.detail_meta, "customer_name")
        const stageKey = item.stage?.toLowerCase() ?? ""
        const stageText =
            item.stage_label ||
            SELECTION_STAGE_LABELS[stageKey] ||
            (item.is_active ? "正在准备选品册" : "选品册准备")

        if (item.is_active) {
            return {
                family: "business_task",
                statusTone: "info",
                statusLabel: stageText,
                effectTone: "warning",
                effectLabel: "选品册准备中 · 尚未生成",
                effectDescription:
                    "正在按客户与档位生成选品方案，原有配置已保存。",
                stageText,
                showRowFraction: item.total_count > 0,
                progressMode:
                    item.total_count > 0 ? "determinate" : "indeterminate",
                progressValue: item.processed_count,
                progressMax: item.total_count || 1,
                progressText:
                    item.total_count > 0
                        ? `已完成 ${item.processed_count} / ${item.total_count}`
                        : null,
                metrics: [],
                subtitle: customerName ? `客户：${customerName}` : null,
                expiryText: null,
                isExpired: false,
                warningText: null,
                guidanceText: "可在选品册页面或任务盒子跟踪各阶段进度。",
                resolvedTargetRoute: targetRoute,
                primaryAction: targetRoute
                    ? {
                          kind: "open_target_route",
                          label: "打开选品册",
                          href: targetRoute,
                          variant: "outline",
                      }
                    : null,
                secondaryActions: [],
                ownerDownloadRestricted: false,
            }
        }

        if (item.status === "succeeded") {
            return {
                family: "business_task",
                statusTone: "success",
                statusLabel: item.stage_label || "选品册已生成",
                effectTone: "success",
                effectLabel: "草稿已就绪（待核对发布）",
                effectDescription:
                    "选品方案已生成就绪，请打开选品册核对价格与图片后发布。",
                stageText: item.stage_label || "选品册已生成",
                showRowFraction: item.total_count > 0,
                progressMode: "none",
                progressValue: item.processed_count,
                progressMax: item.total_count || 1,
                progressText: null,
                metrics: [],
                subtitle: customerName ? `客户：${customerName}` : null,
                expiryText: null,
                isExpired: false,
                warningText: null,
                guidanceText: "请打开选品册核对商品与报价，确认无误后发布。",
                resolvedTargetRoute: targetRoute,
                primaryAction: targetRoute
                    ? {
                          kind: "open_target_route",
                          label: "打开选品册",
                          href: targetRoute,
                          variant: "default",
                      }
                    : null,
                secondaryActions: [],
                ownerDownloadRestricted: false,
            }
        }

        return {
            family: "business_task",
            statusTone: "destructive",
            statusLabel: "选品生成失败",
            effectTone: "warning",
            effectLabel: "尚未生成 · 原配置已保留",
            effectDescription: "本次生成失败，原有选品册配置已保留，无需新建。",
            stageText: item.stage_label || "生成失败",
            showRowFraction: false,
            progressMode: "none",
            progressValue: 0,
            progressMax: 1,
            progressText: null,
            metrics: [],
            subtitle: customerName ? `客户：${customerName}` : null,
            expiryText: null,
            isExpired: false,
            warningText:
                item.error_summary ||
                "本次选品准备未能完成，原有配置已保留，无需新建选品册。",
            guidanceText:
                "原有选品册配置已保留，请打开选品册调整来源或重新准备。",
            resolvedTargetRoute: targetRoute,
            primaryAction: targetRoute
                ? {
                      kind: "open_target_route",
                      label: "打开选品册重新准备",
                      href: targetRoute,
                      variant: "default",
                  }
                : null,
            secondaryActions: [],
            ownerDownloadRestricted: false,
        }
    }

    // Generic BulkJob / Historic Export fallback
    return {
        family: "business_task",
        statusTone: item.is_active
            ? "info"
            : item.status === "succeeded"
              ? "success"
              : item.status === "cancelled"
                ? "neutral"
                : "destructive",
        statusLabel: item.is_active
            ? "执行中"
            : item.status === "succeeded"
              ? "执行完成"
              : item.status === "cancelled"
                ? "已取消"
                : "执行失败",
        effectTone: effectToneOf(item.business_effect_status),
        effectLabel: BUSINESS_EFFECT_LABELS[item.business_effect_status],
        effectDescription: "请查看任务详情或前往对应业务页面核对处理结果。",
        stageText:
            item.stage_label ||
            (item.is_active ? "后台正在执行" : "任务已结束"),
        showRowFraction: item.total_count > 1,
        progressMode: item.is_active ? "indeterminate" : "none",
        progressValue: item.processed_count,
        progressMax: item.total_count || 1,
        progressText:
            item.total_count > 1
                ? `已处理 ${item.processed_count} / ${item.total_count} 项`
                : null,
        metrics: [],
        subtitle: item.file_name,
        expiryText: null,
        isExpired: false,
        warningText: item.error_summary,
        guidanceText: targetRoute
            ? "请前往对应业务页面核对。"
            : "如需查看完整历史记录，可打开后台任务列表。",
        resolvedTargetRoute: targetRoute,
        primaryAction: targetRoute
            ? {
                  kind: "open_target_route",
                  label: "前往关联页面",
                  href: targetRoute,
                  variant: "default",
              }
            : null,
        secondaryActions: [],
        ownerDownloadRestricted: false,
    }
}

export function resolveTaskPresentation(
    item: TaskCenterItemView,
    nowSecs: number = Math.floor(Date.now() / 1000),
): TaskPresentation {
    const targetRoute = resolveTaskTargetRoute(item)
    if (item.domain_job_type === "LEGACY_IMPORT") {
        return resolveBusinessTaskPresentation(item, targetRoute)
    }
    switch (item.task_family) {
        case "export":
            return resolveExportPresentation(item, nowSecs, targetRoute)
        case "preview_import":
            return resolvePreviewImportPresentation(item, nowSecs, targetRoute)
        case "batch_write":
            return resolveBatchWritePresentation(item, targetRoute)
        case "row_import":
            return resolveRowImportPresentation(item, targetRoute)
        case "business_task":
        default:
            return resolveBusinessTaskPresentation(item, targetRoute)
    }
}

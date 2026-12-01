/**
 * W01 工作台 — 任务列表与指标。
 * 指标与列表使用同一授权口径；不得对已加载条目求和。
 */

import type { AccountProfile } from "@/features/auth/api"
import {
    listApprovalInstances,
    type ApprovalInstanceListPage,
    type ApprovalInstanceListView,
} from "@/features/approval-workflow/api"
import type { ApprovalInstanceListItem } from "@/features/approval-workflow/types"
import {
    getWorkItemStats,
    listWorkItems,
    type WorkItemStats,
} from "@/features/work-items/api"
import { mapWorkItemDto, type WorkItemDto } from "@/features/work-items/types"
import { formatCurrencyFixed } from "@/lib/fixed-decimal"
import { displayBusinessText, displayName } from "@/lib/display-name"
import { isApiError } from "@/lib/api/errors"
import { hasPermission } from "@/lib/permissions"
import {
    getApprovalInstanceStatusMeta,
    getWorkItemStatusMeta,
} from "@/lib/task-status-dictionary"
import { WORKSPACE_ROUTES, type WorkspaceId } from "@/lib/workspace-registry"

import type {
    TodayWorkspaceQuery,
    TodayWorkspaceView,
    WorkspaceActionCode,
    WorkspaceFamilyFilter,
    WorkspaceMetric,
    WorkspaceWorkItem,
} from "../types"
import {
    fulfillmentListNumber,
    fulfillmentObjectTitle,
} from "../lib/fulfillment-title"
import { PRIORITY_RANK, TYPE_META, workspaceTypeLabel } from "./work-item-meta"

const WORKSPACE_IDS = new Set<string>(
    WORKSPACE_ROUTES.map((workspace) => workspace.id),
)

const WORKSPACE_ACTIONS = new Set<WorkspaceActionCode>([
    "ABANDON_REWORK",
    "VIEW",
    "PROCESS",
    "REASSIGN",
    "CLOSE",
    "OPEN_DOCUMENT",
    "APPROVE",
    "REJECT",
    "RESUME_CURRENT_APPROVER",
    "CANCEL_BLOCKED_APPROVAL",
])

function workspaceId(value?: string): WorkspaceId | undefined {
    return value && WORKSPACE_IDS.has(value)
        ? (value as WorkspaceId)
        : undefined
}

function actionBlockers(dto: WorkItemDto): WorkspaceWorkItem["actionBlockers"] {
    const messages = (dto.action_blockers ?? []).map((blocker) =>
        typeof blocker === "string"
            ? { code: "ACTION_BLOCKED", message: blocker }
            : blocker,
    )
    if (dto.processing_blocker) messages.push(dto.processing_blocker)
    return messages.map((blocker) => ({
        action:
            dto.processing_state === "APPROVAL_BLOCKED" ? "APPROVE" : "PROCESS",
        code: blocker.code,
        message: blocker.message,
    }))
}

function allowedActions(dto: WorkItemDto): WorkspaceWorkItem["allowedActions"] {
    return (dto.allowed_actions ?? []).filter(
        (action): action is WorkspaceActionCode =>
            WORKSPACE_ACTIONS.has(action as WorkspaceActionCode),
    )
}

function unixToIso(secs?: number | null): string {
    if (secs == null || secs <= 0) return ""
    return new Date(secs * 1000).toISOString()
}

function formatRelativeLabel(iso: string, timezone: string): string {
    if (!iso) return "—"
    try {
        return new Intl.DateTimeFormat("zh-CN", {
            timeZone: timezone,
            month: "numeric",
            day: "numeric",
            hour: "2-digit",
            minute: "2-digit",
            hour12: false,
        }).format(new Date(iso))
    } catch {
        return iso
    }
}

function fulfillmentStableNumber(
    workItemType: string,
    label: string | null | undefined,
    typeLabel: string,
): string {
    if (workItemType === "FULFILLMENT_OPERATION") {
        return fulfillmentListNumber(label ?? undefined, typeLabel)
    }
    return label?.trim() || typeLabel || "业务单号待补全"
}

function fulfillmentTitle(
    workItemType: string,
    label: string | null | undefined,
    typeLabel: string,
): string {
    if (workItemType === "FULFILLMENT_OPERATION") {
        return fulfillmentObjectTitle(label ?? undefined, typeLabel)
    }
    return label?.trim() || typeLabel || "业务对象名称待补全"
}

function dueBucket(
    dueAtIso: string,
    timezone: string,
): WorkspaceWorkItem["dueBucket"] {
    if (!dueAtIso) return "later"
    const due = new Date(dueAtIso).getTime()
    const now = Date.now()
    if (due < now) return "overdue"
    try {
        const fmt = new Intl.DateTimeFormat("en-CA", {
            timeZone: timezone,
            year: "numeric",
            month: "2-digit",
            day: "2-digit",
        })
        if (fmt.format(new Date(dueAtIso)) === fmt.format(new Date(now))) {
            return "today"
        }
    } catch {
        /* ignore */
    }
    return "later"
}

/**
 * 把任务 DTO 转成工作台行。责任与动作只读服务端字段。
 */
export function mapWorkspaceWorkItem(
    dto: WorkItemDto,
    timezone: string,
): WorkspaceWorkItem {
    const task = mapWorkItemDto(dto)
    const typeLabel = workspaceTypeLabel(
        task.workItemType,
        task.businessObjectType,
        task.status,
    )
    const meta = TYPE_META[dto.work_item_type] ?? {
        label: typeLabel,
        family: "exception" as WorkspaceFamilyFilter,
    }
    const statusMeta = getWorkItemStatusMeta(task.status)
    const createdAt = unixToIso(task.createdAt)
    const dueAt = unixToIso(task.dueAt)
    const bucket = dueBucket(dueAt, timezone)
    const configuredDestination = workspaceId(task.destinationWorkspaceId)
    const destinationWorkspaceId = configuredDestination ?? "W01"
    const ownerUserLabel = task.ownerUser?.displayName || "处理人待确认"
    const businessObjectLabel = displayBusinessText(
        dto.business_object_label,
        dto.business_object_id,
        dto.root_business_object_id,
        dto.id,
    )

    return {
        searchMatches: dto.search_matches,
        workItemId: task.workItemId,
        taskVersion: task.taskVersion,
        workItemType: task.workItemType,
        workItemTypeLabel: typeLabel,
        businessObjectType: task.businessObjectType,
        businessObjectId: task.businessObjectId,
        subjectVersion: task.subjectVersion,
        stableNumber: fulfillmentStableNumber(
            dto.work_item_type,
            businessObjectLabel,
            typeLabel,
        ),
        objectTitle: fulfillmentTitle(
            dto.work_item_type,
            businessObjectLabel,
            typeLabel,
        ),
        counterpartyName: task.counterpartyLabel,
        listSummary: task.listSummary,
        status: task.status,
        statusLabel: statusMeta.label,
        statusTone: statusMeta.tone,
        processingState: task.processingState,
        priority:
            typeof task.priority === "number"
                ? task.priority
                : (PRIORITY_RANK[String(task.priority).toLowerCase()] ?? 3),
        createdAt,
        dueAt: dueAt || undefined,
        ownerRole: task.ownerRole,
        ownerRoleLabel: task.ownerRoleLabel,
        ownerOrganizationLabel: task.ownerOrganization.displayName,
        ownerUserLabel,
        reasonLabel: task.reasonLabel,
        reasonCode: task.reasonCode,
        impactSummary: task.impactSummary,
        nextActionHint: task.nextActionHint,
        allowedActions: allowedActions(dto),
        actionBlockers: actionBlockers(dto),
        destinationWorkspaceId,
        queueContextId: task.queueContextId,
        handlerKey: task.handlerKey,
        routeContext: task.routeContext,
        enteredAtLabel: formatRelativeLabel(createdAt, timezone),
        dueAtLabel:
            bucket === "overdue"
                ? "已超期"
                : formatRelativeLabel(dueAt, timezone),
        dueBucket: bucket,
        family: meta.family,
        approvalProcessInstanceId: task.approvalProcessInstanceId,
        approvalNodeExecutionId: task.approvalNodeExecutionId,
        approval: task.approvalContext
            ? {
                  instanceId: task.approvalContext.instanceId,
                  currentRoundNo: task.approvalContext.currentRoundNo,
                  currentNodeLabel: task.approvalContext.currentNodeLabel,
                  currentAssigneeLabel:
                      task.approvalContext.currentAssigneeLabel ??
                      "审批人待补全",
                  lastRejectReason: task.approvalContext.latestRejectionReason,
                  processVersion: task.approvalContext.processVersion,
                  status: task.approvalContext.status,
              }
            : undefined,
        rootBusinessObjectId: task.rootBusinessObjectId,
        summarySections: task.summarySections,
        briefLines: task.briefLines,
        deliveryLines: task.deliveryLines,
        fulfillmentStatus: task.fulfillmentStatus,
        briefMoreCount: task.briefMoreCount,
    }
}

function buildMetrics(
    stats: WorkItemStats,
    startedCount: number,
    canReadStarted: boolean,
    managedCount: number,
    canReadManaged: boolean,
): WorkspaceMetric[] {
    return [
        {
            key: "inbox",
            label: "待我处理",
            count: stats.inbox ?? stats.assigned,
            visible: true,
            tone: "info",
        },
        {
            key: "managed",
            label: "范围内待办",
            count: managedCount,
            visible: canReadManaged,
            tone: "info",
        },
        {
            key: "overdue",
            label: "已超期",
            count: stats.overdue,
            visible: true,
            tone: "destructive",
        },
        {
            key: "blocked",
            label: "受阻",
            count: stats.blocked ?? 0,
            visible: stats.blocked != null,
            tone: "destructive",
        },
        {
            key: "started",
            label: "我发起的审批",
            count: startedCount,
            visible: canReadStarted,
            tone: "info",
        },
    ]
}

function isForbiddenError(error: unknown): boolean {
    return isApiError(error) && error.status === 403
}

/** 探测指定审批视图的总数与可用性；无范围权限返回 403 时优雅降级为不可用。 */
async function probeApprovalView(
    view: ApprovalInstanceListView,
): Promise<{ total: number; available: boolean }> {
    try {
        const page = await listApprovalInstances({ view, limit: 1 })
        return { total: page.total ?? 0, available: true }
    } catch (error) {
        if (isForbiddenError(error)) {
            return { total: 0, available: false }
        }
        throw error
    }
}

const APPROVAL_VIEW_REASON_LABEL: Record<ApprovalInstanceListView, string> = {
    started: "我发起的审批",
    mine: "待我审批",
    blocked: "审批受阻治理",
    managed: "管理范围审批",
}

/**
 * 查询管理范围开放任务。无组织覆盖时服务端 403，按不可用处理，不让整页失败。
 */
async function listManagedWorkItems(
    query: Pick<
        TodayWorkspaceQuery,
        | "family"
        | "workItemType"
        | "due"
        | "blocked"
        | "query"
        | "handlerUserIds"
        | "salesOrderIds"
        | "purchaseOrderIds"
        | "sort"
        | "cursor"
        | "page"
        | "timezone"
    >,
    pageSize: number,
): Promise<{ items: WorkItemDto[]; total: number; available: boolean }> {
    try {
        const page = await listWorkItems({
            scope: "managed",
            family: query.family,
            workItemType: query.workItemType,
            due: query.due,
            blocked: query.blocked,
            query: query.query,
            handlerUserIds: query.handlerUserIds,
            salesOrderIds: query.salesOrderIds,
            purchaseOrderIds: query.purchaseOrderIds,
            sort: query.sort,
            cursor: query.cursor,
            timezone: query.timezone,
            page: query.page ?? 1,
            pageSize,
        })
        return { items: page.items, total: page.total, available: true }
    } catch (error) {
        if (isForbiddenError(error)) {
            return { items: [], total: 0, available: false }
        }
        throw error
    }
}

/**
 * 拉取工作台视图：任务列表与指标分别请求，口径一致。
 */
export async function fetchWorkspaceDashboard(
    query: TodayWorkspaceQuery,
    profile: AccountProfile,
): Promise<TodayWorkspaceView> {
    const canListWorkItems = hasPermission(
        profile.permissions,
        "work_item:list",
    )
    const canManage = canListWorkItems
    const canReadStarted = hasPermission(
        profile.permissions,
        "approval_instance:read",
    )
    const filters = { ...query.filters, include_options: true }
    const [stats, startedMetric, managedMetric] = await Promise.all([
        canListWorkItems
            ? getWorkItemStats({ scope: "mine", timezone: query.timezone })
            : Promise.resolve({
                  assigned: 0,
                  due_today: 0,
                  overdue: 0,
                  exception: 0,
                  as_of: 0,
              } as WorkItemStats),
        canReadStarted
            ? listApprovalInstances({ view: "started", limit: 1 })
            : Promise.resolve({ items: [], total: 0 }),
        canManage
            ? listManagedWorkItems(
                  { timezone: query.timezone, sort: query.sort },
                  1,
              )
            : Promise.resolve({ items: [], total: 0, available: false }),
    ])
    const metrics = buildMetrics(
        stats,
        startedMetric.total ?? 0,
        canReadStarted,
        managedMetric.total,
        managedMetric.available,
    )
    metrics.push({
        key: "history",
        label: "处理记录",
        count: 0,
        visible: true,
        tone: "neutral",
    })
    const started = query.view === "started"
    const activeApprovalView: ApprovalInstanceListView =
        query.approvalView ?? "started"
    const [mineProbe, blockedProbe, managedProbe] =
        started && canReadStarted
            ? await Promise.all([
                  probeApprovalView("mine"),
                  probeApprovalView("blocked"),
                  probeApprovalView("managed"),
              ])
            : [undefined, undefined, undefined]

    let approvalPage: ApprovalInstanceListPage | undefined
    let approvalAccess: TodayWorkspaceView["access"] = "allowed"
    if (started) {
        const hasApprovalDate = Boolean(
            filters.date_from || filters.date_to || filters.undated,
        )
        const approvalFilters = {
            ...filters,
            due: undefined,
            date_field: hasApprovalDate ? ("created" as const) : undefined,
        }
        try {
            approvalPage = await listApprovalInstances({
                view: activeApprovalView,
                query: query.query,
                page: query.page ?? 1,
                pageSize: 50,
                documentType: query.workItemType,
                filters: approvalFilters,
            })
        } catch (error) {
            if (isForbiddenError(error)) {
                approvalAccess = "no_data_scope"
                approvalPage = { items: [], total: 0 }
            } else {
                throw error
            }
        }
    }
    const taskPage = !started
        ? await listWorkItems({
              scope:
                  query.view === "managed"
                      ? "managed"
                      : query.view === "history"
                        ? "history"
                        : "mine",
              family: query.family,
              workItemType: query.workItemType,
              due: query.due,
              filters: {
                  ...filters,
                  blocked: query.blocked || filters.blocked,
              },
              query: query.query,
              handlerUserIds: query.handlerUserIds,
              salesOrderIds: query.salesOrderIds,
              purchaseOrderIds: query.purchaseOrderIds,
              counterpartyIds: query.counterpartyIds,
              sort: query.sort,
              timezone: query.timezone,
              page: query.page ?? 1,
              scopeVersion: query.scopeVersion,
              pageSize: 50,
          })
        : undefined
    const items = approvalPage
        ? approvalPage.items.map((item) => ({
              ...approvalInstanceToWorkItem(
                  item,
                  query.timezone,
                  activeApprovalView,
              ),
              searchMatches: item.searchMatches,
          }))
        : (taskPage?.items ?? []).map((item) =>
              mapWorkspaceWorkItem(item, query.timezone),
          )
    const updatedAt = canListWorkItems
        ? unixToIso(stats.as_of)
        : new Date().toISOString()
    return {
        access: started ? approvalAccess : "allowed",
        metrics,
        items,
        viewer: {
            userId: profile.userid,
            displayName: profile.name || profile.account,
            activeRoleLabel: profile.role_ids.join("、"),
            timezone: query.timezone,
        },
        freshness: {
            workItemsUpdatedAt: updatedAt,
            statsUpdatedAt: updatedAt,
            statsState: updatedAt ? "fresh" : "stale",
            projectionUpdatedAt: updatedAt,
            projectionState: updatedAt ? "fresh" : "stale",
        },
        filterOptions: approvalPage?.filterOptions ?? taskPage?.filter_options,
        documentTypeCounts: approvalPage?.documentTypeCounts,
        scopeVersion: taskPage?.scope_version,
        approvalViewCounts: started
            ? {
                  started: startedMetric.total ?? 0,
                  mine: mineProbe?.total ?? 0,
                  blocked: blockedProbe?.total ?? 0,
                  managed: managedProbe?.total ?? 0,
              }
            : undefined,
        approvalViewAvailability: started
            ? {
                  started: canReadStarted,
                  mine: mineProbe?.available ?? canReadStarted,
                  blocked: blockedProbe?.available ?? false,
                  managed: managedProbe?.available ?? false,
              }
            : undefined,
        nextCursor: approvalPage?.nextCursor,
        total: approvalPage?.total ?? taskPage?.total ?? 0,
        dueTodayCount: stats.due_today,
        warnings: [],
        recent: [],
    }
}

export function approvalInstanceToWorkItem(
    item: ApprovalInstanceListItem,
    timezone: string,
    approvalView: ApprovalInstanceListView = "started",
): WorkspaceWorkItem {
    const businessObjectType = item.documentType ?? ""
    const typeLabel = workspaceTypeLabel(
        "APPROVAL_INSTANCE",
        businessObjectType,
    )
    const destinationWorkspaceId = approvalDestination(businessObjectType)
    const status = startedStatus(item.status)
    const createdAt = unixToIso(item.startedAt)
    const currentNodeLabel = displayName(
        item.currentNodeName,
        item.currentNodeKey,
    )
    const currentAssigneeLabel = displayName(item.currentAssigneeName)
    const documentLabel = displayBusinessText(
        item.documentLabel,
        item.documentId,
        item.instanceId,
    )
    const listSummary = [currentNodeLabel, currentAssigneeLabel]
        .map((part) => part?.trim())
        .filter(Boolean)
        .join(" · ")
    const summary = item.documentSummary
    const paymentReversal = businessObjectType === "payment_reversal"
    return {
        workItemId: item.instanceId,
        taskVersion: "",
        workItemType: "APPROVAL_INSTANCE",
        amountSummary:
            !summary && item.totalAmount != null
                ? {
                      label: "提交金额",
                      value: formatCurrencyFixed(item.totalAmount, {
                          maxScale: 4,
                          minimumFractionDigits: 2,
                          maximumFractionDigits: 2,
                      }),
                      numeric: true,
                  }
                : undefined,
        workItemTypeLabel:
            businessObjectType === "purchase_payment_request"
                ? typeLabel
                : (item.processName ?? typeLabel),
        businessObjectType,
        businessObjectId: item.documentId ?? item.instanceId,
        subjectVersion: item.subjectVersion ?? "",
        stableNumber: documentLabel ?? "单号待补全",
        rootBusinessObjectId: summary?.rootBusinessObjectId,
        documentSummaryResolved: item.documentSummaryResolved,
        counterpartyName: summary?.counterpartyName,
        summarySections: summary?.summarySections,
        briefLines: summary?.briefLines,
        briefMoreCount: summary?.briefMoreCount,
        objectTitle: documentLabel
            ? `${typeLabel} ${documentLabel}`
            : typeLabel,
        status: status.workItemStatus,
        statusLabel: status.statusLabel,
        statusTone: status.statusTone,
        processingState:
            item.status === "BLOCKED" ? "APPROVAL_BLOCKED" : "READY",
        priority: 3,
        createdAt,
        ownerRole: "approval_initiator",
        ownerRoleLabel: "审批",
        ownerOrganizationLabel: "",
        ownerUserLabel: currentAssigneeLabel ?? "处理人待确认",
        reasonLabel: APPROVAL_VIEW_REASON_LABEL[approvalView],
        listSummary: summary?.listSummary || listSummary || undefined,
        impactSummary:
            summary?.impactSummary ??
            (paymentReversal
                ? "审批通过前原付款保持不变；通过后系统追加冲正记录并回冲原付款。"
                : "审批完成前，业务单据保持当前状态。"),
        nextActionHint: paymentReversal
            ? "可打开冲正详情查看完整审批进度与原付款。"
            : "打开单据查看完整审批进度。",
        allowedActions: ["VIEW"],
        actionBlockers: [],
        destinationWorkspaceId,
        handlerKey: destinationWorkspaceId === "W01" ? "" : "document_approval",
        enteredAtLabel: formatRelativeLabel(createdAt, timezone),
        dueAtLabel: "—",
        dueBucket: "later",
        family: "approval",
        approvalProcessInstanceId: item.instanceId,
        approval: {
            instanceId: item.instanceId,
            currentRoundNo: item.currentRoundNo,
            currentNodeLabel: currentNodeLabel ?? "审批节点未标注",
            currentAssigneeLabel: currentAssigneeLabel ?? "审批人待确认",
            processName: item.processName ?? "审批流程",
            processVersion: item.processVersion ?? "",
            lastRejectReason: item.latestRejectionSummary,
            status: item.status,
        },
    }
}

export function startedInstanceToWorkItem(
    item: ApprovalInstanceListItem,
    timezone: string,
): WorkspaceWorkItem {
    return approvalInstanceToWorkItem(item, timezone, "started")
}

/** 按单据类型解析“我发起的”记录应回到的正式工作面。 */
function approvalDestination(documentType: string): WorkspaceId {
    if (
        [
            "sales_order",
            "voucher_sales_order",
            "sales_change_order",
            "sales_return_case",
        ].includes(documentType)
    ) {
        return "W05"
    }
    if (
        [
            "purchase_order",
            "purchase_change_order",
            "purchase_return_order",
        ].includes(documentType)
    ) {
        return "W08"
    }
    if (documentType === "stock_adjustment") return "W10"
    if (
        ["customer_receipt", "customer_refund", "receipt_reversal"].includes(
            documentType,
        )
    ) {
        return "W11"
    }
    if (
        [
            "supplier_payment",
            "supplier_refund",
            "payment_reversal",
            "purchase_payment_request",
        ].includes(documentType)
    ) {
        return "W12"
    }
    return "W01"
}

/** 把审批实例状态映射为只读跟踪行的展示状态（严格对齐唯一状态字典）。 */
function startedStatus(status: string): Pick<
    WorkspaceWorkItem,
    "statusLabel" | "statusTone"
> & {
    workItemStatus: WorkspaceWorkItem["status"]
} {
    const meta = getApprovalInstanceStatusMeta(status)
    switch (status) {
        case "APPROVED":
            return {
                workItemStatus: "COMPLETED",
                statusLabel: meta.label,
                statusTone: meta.tone,
            }
        case "CANCELLED":
        case "REJECTED":
            return {
                workItemStatus: "CLOSED",
                statusLabel: meta.label,
                statusTone: meta.tone,
            }
        default:
            return {
                workItemStatus: "OPEN",
                statusLabel: meta.label,
                statusTone: meta.tone,
            }
    }
}

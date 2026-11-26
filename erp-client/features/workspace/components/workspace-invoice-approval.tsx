"use client"

import {
    useEffect,
    useImperativeHandle,
    useState,
    type ReactNode,
    type RefObject,
} from "react"
import {
    Columns2Icon,
    CopyIcon,
    FileCheck2Icon,
    FileTextIcon,
    MessageSquareTextIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    DetailWorkspaceSection,
    MoneyValue,
    RateValue,
    TaskRiskSummaryBar,
    WorkspaceApprovalResubmissionBanner,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    detailWorkspaceStyles,
} from "@/components/business"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { StatusBadge, type StatusTone } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { ApprovalMaterialFiles } from "@/features/approval-workflow/components/approval-material-files"
import { useApprovalMaterials } from "@/features/approval-workflow/hooks/use-approval-materials"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { displayName } from "@/lib/display-name"
import { cn } from "@/lib/utils"
import { useInvoiceApprovalReview } from "../hooks/use-invoice-review"
import type { WorkspaceWorkItem } from "../types"
import type { WorkspacePaperTarget } from "./workspace-document-paper-dialog"
import { InvoiceRequestEvidence } from "./workspace-invoice-approval-evidence"
import { InvoiceApprovalKpis } from "./workspace-invoice-approval-kpis"
import {
    invoiceApprovalResubmission,
    invoiceApprovalRisks,
    invoiceApprovalSubmission,
    invoiceSourceNumber,
    normalizeInvoiceMoneyLabel,
    resolveInvoiceSalesRevision,
    summarizeInvoiceApprovalFinance,
} from "./workspace-invoice-approval-model"
import {
    InvoiceFinanceRail,
    InvoiceSalesBasisRail,
    type InvoiceRailFocusRequest,
} from "./workspace-invoice-approval-rails"

export { buildInvoiceDynamicRejectPhrases } from "./workspace-invoice-approval-model"

export type InvoiceApprovalRiskTarget =
    | "source-warnings"
    | "quota-evidence"
    | "materials"

export interface WorkspaceInvoiceApprovalHandle {
    locateRisk: (target: InvoiceApprovalRiskTarget) => void
    refresh: () => void
}

const pulseDuration = 2200

function salesStatusTone(status?: string): StatusTone {
    const normalized = status?.trim()
    if (normalized === "已生效") return "success"
    if (normalized === "已作废" || normalized === "已取消") return "void"
    return "neutral"
}

export function WorkspaceInvoiceApproval({
    instanceId,
    item,
    onPreview,
    onSelectFile,
    activeFileId,
    hideEmbeddedMaterials = false,
    hideTopBanners = false,
    onOpenMaterials,
    onOpenSalesBasis,
    onOpenFinanceRail,
    onLocateRisk,
    approvalHandleRef,
}: {
    instanceId: string
    item: WorkspaceWorkItem
    onPreview: (target: WorkspacePaperTarget) => void
    onSelectFile?: (fileId: string) => void
    activeFileId?: string
    hideEmbeddedMaterials?: boolean
    hideTopBanners?: boolean
    onOpenMaterials?: () => void
    onOpenSalesBasis?: () => void
    onOpenFinanceRail?: () => void
    onLocateRisk?: (target: InvoiceApprovalRiskTarget) => void
    approvalHandleRef?: RefObject<WorkspaceInvoiceApprovalHandle | null>
}) {
    const review = useInvoiceApprovalReview(instanceId)
    const materials = useApprovalMaterials(instanceId, true, item)
    const prefix = `workspace-invoice-approval-${toAutomationIdSegment(instanceId)}`
    const [inlineFocus, setInlineFocus] =
        useState<InvoiceRailFocusRequest | null>(null)
    const [materialsPulse, setMaterialsPulse] = useState<number>()

    useEffect(() => {
        if (materialsPulse == null) return
        const reducedMotion = window.matchMedia?.(
            "(prefers-reduced-motion: reduce)",
        ).matches
        const frame = window.requestAnimationFrame(() => {
            const target = document.getElementById(`${prefix}-materials`)
            target?.focus({ preventScroll: true })
            target?.scrollIntoView({
                behavior: reducedMotion ? "instant" : "smooth",
                block: "center",
            })
        })
        const timer = window.setTimeout(
            () => setMaterialsPulse(undefined),
            pulseDuration,
        )
        return () => {
            window.cancelAnimationFrame(frame)
            window.clearTimeout(timer)
        }
    }, [materialsPulse, prefix])

    const locateRisk = (target: InvoiceApprovalRiskTarget) => {
        if (onLocateRisk) {
            onLocateRisk(target)
            return
        }
        if (target === "materials") {
            if (onOpenMaterials) {
                onOpenMaterials()
                return
            }
            setMaterialsPulse((prev) => (prev ?? 0) + 1)
            return
        }
        setInlineFocus((prev) => ({
            target,
            seq: (prev?.seq ?? 0) + 1,
        }))
    }

    const submission = invoiceApprovalSubmission(
        materials.data,
        item,
        review.data,
    )
    const resubmission = invoiceApprovalResubmission(materials.data, item)
    const { shortage, sourceWarnings } = invoiceApprovalRisks(review.data)
    const finance = summarizeInvoiceApprovalFinance(review.data)

    const submittedSales = materials.data?.display.source_sales ?? []
    const currentBasis = materials.data?.current_sales_basis
    const versionChanged = Boolean(
        currentBasis &&
        submittedSales.some(
            (source) => source.revision_id !== currentBasis.source.revision_id,
        ),
    )
    const isSubmittedSource = submittedSales.length > 0
    const linkedSources = isSubmittedSource
        ? submittedSales
        : currentBasis
          ? [currentBasis.source]
          : []
    const submittedFiles = materials.data?.attachments
    const currentFiles =
        currentBasis && (versionChanged || !submittedFiles?.length)
            ? currentBasis
            : undefined
    const attachmentCount = new Set([
        ...(submittedFiles ?? []).map((file) => file.file_asset_id),
        ...(
            (hideEmbeddedMaterials ? currentBasis : currentFiles)
                ?.attachments ?? []
        ).map((file) => file.file_asset_id),
    ]).size

    const decimalTaxPoint =
        submission.taxPoint && /^\d+(?:\.\d+)?%$/.test(submission.taxPoint)
            ? submission.taxPoint.slice(0, -1)
            : null

    const preview = (
        view: "source-sales" | "current-source-sales",
        revisionId: string,
    ) =>
        onPreview({
            kind: "approval_snapshot",
            objectId: instanceId,
            materialsView: view,
            sourceRevisionId: revisionId,
        })

    const refresh = () => {
        void review.refetch()
        void materials.refetch()
    }

    useImperativeHandle(approvalHandleRef, () => ({
        locateRisk,
        refresh,
    }))

    const handleOpenFinance = () => {
        if (onOpenFinanceRail) {
            onOpenFinanceRail()
            return
        }
        locateRisk("quota-evidence")
    }

    const salesOwnerName = displayName(review.data?.sales_owner)

    return (
        <div
            data-slot="workspace-invoice-approval"
            className="@container/invoice-approval flex min-w-0 flex-col gap-4 pt-3 pb-4"
        >
            {!hideTopBanners && resubmission ? (
                <WorkspaceApprovalResubmissionBanner {...resubmission} />
            ) : null}

            {!hideTopBanners && (shortage || sourceWarnings.length > 0) ? (
                <TaskRiskSummaryBar
                    dataSlot="invoice-approval-risk-strip"
                    severity={shortage ? "destructive" : "warning"}
                    leadLabel={null}
                    summary={
                        <>
                            {shortage ? (
                                <span className="font-medium">
                                    开票占用超额{" "}
                                    <MoneyValue
                                        value={shortage}
                                        display="exact"
                                        inheritColor
                                    />
                                </span>
                            ) : null}
                            {shortage && sourceWarnings.length > 0 ? (
                                <span
                                    aria-hidden="true"
                                    className="mx-1.5 opacity-60"
                                >
                                    ·
                                </span>
                            ) : null}
                            {sourceWarnings.length > 0 ? (
                                <span>需核对 {sourceWarnings.length} 项</span>
                            ) : null}
                        </>
                    }
                    actions={[
                        shortage
                            ? {
                                  id: "locate-quota",
                                  buttonId: `${prefix}-locate-quota`,
                                  label: "定位超额说明",
                                  onClick: () => locateRisk("quota-evidence"),
                              }
                            : null,
                        sourceWarnings.length > 0
                            ? {
                                  id: "locate-warnings",
                                  buttonId: `${prefix}-locate-warnings`,
                                  label: "查看异常依据",
                                  onClick: () => locateRisk("source-warnings"),
                              }
                            : null,
                    ]}
                />
            ) : null}

            <InvoiceApprovalKpis
                prefix={prefix}
                submission={submission}
                review={review.data}
                shortage={shortage}
                onOpenFinanceRail={review.data ? handleOpenFinance : undefined}
            />

            {review.isPending ? (
                <Loading>正在读取开票额度与回款…</Loading>
            ) : review.isError ? (
                <BusinessFailureState
                    id={`${prefix}-retry`}
                    title="票款核对依据读取失败"
                    error={review.error}
                    onRetry={() => void review.refetch()}
                />
            ) : null}

            <WorkspaceFactGroup
                title="开票抬头与税务要素"
                ariaLabel="开票抬头与税务要素"
            >
                <WorkspaceFactGrid columns={3} ariaLabel="开票抬头与税务要素">
                    <WorkspaceFactItem
                        label="购方抬头"
                        value={submission.buyerTitle}
                        selectable={Boolean(submission.buyerTitle)}
                    />
                    <WorkspaceFactItem label="购方税号" numeric>
                        <CopyableTaxNumber
                            id={`${prefix}-copy-buyer-tax-number`}
                            label="购方税号"
                            value={submission.buyerTaxNumber}
                        />
                    </WorkspaceFactItem>
                    <WorkspaceFactItem
                        label="开票类型"
                        value={submission.invoiceType}
                    />
                    <WorkspaceFactItem
                        label="销方主体"
                        value={submission.sellerName}
                        selectable={Boolean(submission.sellerName)}
                    />
                    <WorkspaceFactItem label="销方税号" numeric>
                        <CopyableTaxNumber
                            id={`${prefix}-copy-seller-tax-number`}
                            label="销方税号"
                            value={submission.sellerTaxNumber}
                        />
                    </WorkspaceFactItem>
                    <WorkspaceFactItem label="约定税点" numeric>
                        {submission.taxPoint ? (
                            decimalTaxPoint === null ? (
                                submission.taxPoint
                            ) : (
                                <RateValue
                                    value={decimalTaxPoint}
                                    precision={2}
                                    className="font-medium text-foreground"
                                />
                            )
                        ) : null}
                    </WorkspaceFactItem>
                </WorkspaceFactGrid>
            </WorkspaceFactGroup>

            <WorkspaceFactGroup
                divider
                title="申请与合同口径"
                ariaLabel="申请与合同口径"
            >
                <WorkspaceFactGrid columns={3} ariaLabel="申请与合同口径">
                    <WorkspaceFactItem
                        label="付款条件"
                        value={submission.paymentTerm}
                    />
                    <WorkspaceFactItem
                        label="开票时点"
                        value={
                            submission.invoiceTimingMissing
                                ? "未单独记录（请核对合同约定）"
                                : submission.invoiceTiming
                        }
                        tone={
                            submission.invoiceTimingMissing
                                ? "muted"
                                : "default"
                        }
                    />
                    <WorkspaceFactItem
                        label="申请人"
                        value={submission.submitter}
                    />
                    {submission.reason ? (
                        <WorkspaceFactItem
                            label="申请事由"
                            value={submission.reason}
                            span="full"
                        />
                    ) : null}
                </WorkspaceFactGrid>
            </WorkspaceFactGroup>

            {linkedSources.length > 0 ? (
                <WorkspaceFactGroup
                    divider
                    ariaLabel="来源销售单"
                    title={
                        <span className="inline-flex flex-wrap items-baseline gap-2">
                            <span>来源销售单</span>
                            {linkedSources.length > 1 ? (
                                <span className="num text-xs font-normal text-muted-foreground">
                                    共 {linkedSources.length} 笔
                                </span>
                            ) : null}
                        </span>
                    }
                >
                    <ul className="divide-y divide-border/50 text-body-compact font-normal">
                        {linkedSources.map((source, index) => {
                            const revision = resolveInvoiceSalesRevision(
                                materials.data,
                                source.revision_id,
                            )
                            const customerName =
                                displayName(revision?.customer_name) ??
                                displayName(source.source.customer)
                            const sourceGross =
                                revision?.gross_amount ??
                                normalizeInvoiceMoneyLabel(
                                    source.source.amount_label,
                                )
                            const sourceFields = new Map(
                                source.source.extra_sections.map(
                                    ({ label, value }) => [label, value.trim()],
                                ),
                            )
                            const rawContract =
                                revision?.contract_no?.trim() ||
                                sourceFields.get("合同编号")
                            const contractNo =
                                rawContract &&
                                !["无", "未关联合同", "无合同", "—"].includes(
                                    rawContract,
                                )
                                    ? rawContract
                                    : undefined
                            const projectName = displayName(
                                revision?.project_name,
                            )
                            const businessRemark =
                                revision?.business_remark?.trim() ||
                                sourceFields.get("业务说明") ||
                                undefined
                            const revSeg = toAutomationIdSegment(
                                source.revision_id,
                            )

                            return (
                                <li
                                    key={source.revision_id}
                                    className="space-y-2 py-2.5 first:pt-0 last:pb-0"
                                >
                                    <div className="flex flex-col gap-2 @[640px]/invoice-approval:flex-row @[640px]/invoice-approval:items-start @[640px]/invoice-approval:justify-between @[640px]/invoice-approval:gap-4">
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                                                <span className="num select-all text-body-compact font-semibold text-foreground">
                                                    {invoiceSourceNumber(
                                                        source,
                                                    )}
                                                </span>
                                                <span className="num text-xs text-muted-foreground">
                                                    V{source.revision_no}
                                                </span>
                                                {customerName ? (
                                                    <>
                                                        <span
                                                            aria-hidden="true"
                                                            className="text-xs text-muted-foreground/60"
                                                        >
                                                            ·
                                                        </span>
                                                        <span className="text-body-compact font-medium text-foreground">
                                                            {customerName}
                                                        </span>
                                                    </>
                                                ) : null}
                                                {contractNo ? (
                                                    <span className="num inline-flex items-center gap-1 text-xs text-muted-foreground">
                                                        <FileCheck2Icon
                                                            aria-hidden="true"
                                                            className="size-3 shrink-0"
                                                        />
                                                        {contractNo}
                                                    </span>
                                                ) : (
                                                    <Badge variant="neutral">
                                                        无合同
                                                    </Badge>
                                                )}
                                                {index === 0 &&
                                                review.data?.sales_status ? (
                                                    <StatusBadge
                                                        tone={salesStatusTone(
                                                            review.data
                                                                .sales_status,
                                                        )}
                                                        label={
                                                            review.data
                                                                .sales_status
                                                        }
                                                    />
                                                ) : null}
                                                {index === 0 &&
                                                review.data
                                                    ?.fulfillment_status ? (
                                                    <StatusBadge
                                                        tone="neutral"
                                                        label={
                                                            review.data
                                                                .fulfillment_status
                                                        }
                                                    />
                                                ) : null}
                                                {!isSubmittedSource ? (
                                                    <Badge variant="neutral">
                                                        当前生效版本
                                                    </Badge>
                                                ) : versionChanged ? (
                                                    <StatusBadge
                                                        tone="warning"
                                                        label="版本已变更"
                                                    />
                                                ) : null}
                                            </div>

                                            <div className="num flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
                                                {sourceGross ? (
                                                    <span>
                                                        销售含税{" "}
                                                        <MoneyValue
                                                            value={sourceGross}
                                                            display="exact"
                                                        />
                                                    </span>
                                                ) : null}
                                                {index === 0 && review.data ? (
                                                    <>
                                                        {sourceGross ? (
                                                            <span aria-hidden="true">
                                                                ·
                                                            </span>
                                                        ) : null}
                                                        <span
                                                            className={cn(
                                                                finance.isUncollected &&
                                                                    "font-medium text-warning-soft-foreground",
                                                            )}
                                                        >
                                                            本笔未回款{" "}
                                                            <MoneyValue
                                                                value={
                                                                    review.data
                                                                        .open_total
                                                                }
                                                                display="exact"
                                                                inheritColor
                                                            />
                                                        </span>
                                                    </>
                                                ) : null}
                                                {index === 0 &&
                                                salesOwnerName ? (
                                                    <>
                                                        <span aria-hidden="true">
                                                            ·
                                                        </span>
                                                        <span>
                                                            负责销售{" "}
                                                            {salesOwnerName}
                                                        </span>
                                                    </>
                                                ) : null}
                                                {projectName ? (
                                                    <>
                                                        <span aria-hidden="true">
                                                            ·
                                                        </span>
                                                        <span>
                                                            项目 {projectName}
                                                        </span>
                                                    </>
                                                ) : null}
                                            </div>
                                        </div>

                                        <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                            {onOpenSalesBasis ? (
                                                <Button
                                                    id={`${prefix}-source-compare-${revSeg}`}
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    className={
                                                        detailWorkspaceStyles.inlineLinkButton
                                                    }
                                                    onClick={onOpenSalesBasis}
                                                >
                                                    <Columns2Icon aria-hidden="true" />
                                                    对照销售单
                                                </Button>
                                            ) : null}
                                            <Button
                                                id={
                                                    index === 0
                                                        ? `${prefix}-primary-source-preview-${revSeg}`
                                                        : `${prefix}-source-preview-${revSeg}`
                                                }
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                className={
                                                    detailWorkspaceStyles.subtleButton
                                                }
                                                onClick={() =>
                                                    preview(
                                                        isSubmittedSource
                                                            ? "source-sales"
                                                            : "current-source-sales",
                                                        source.revision_id,
                                                    )
                                                }
                                            >
                                                <FileTextIcon aria-hidden="true" />
                                                预览销售单
                                            </Button>
                                        </div>
                                    </div>

                                    {businessRemark ? (
                                        <div className="flex items-start gap-2 rounded-r-md border-l-2 border-info bg-info-soft/30 px-2.5 py-1.5 text-xs">
                                            <MessageSquareTextIcon
                                                aria-hidden="true"
                                                className="mt-0.5 size-3.5 shrink-0 text-info-soft-foreground"
                                            />
                                            <p className="min-w-0 whitespace-pre-wrap wrap-anywhere text-foreground/90">
                                                <span className="font-medium text-info-soft-foreground">
                                                    销售备注：
                                                </span>
                                                {businessRemark}
                                            </p>
                                        </div>
                                    ) : null}
                                </li>
                            )
                        })}
                    </ul>
                </WorkspaceFactGroup>
            ) : null}

            {materials.isPending && !materials.data ? (
                <Loading>正在读取本次申请明细…</Loading>
            ) : materials.isError && !materials.data ? (
                <BusinessFailureState
                    id={`${prefix}-materials-retry`}
                    title="开票资料与销售依据读取失败"
                    error={materials.error}
                    onRetry={() => void materials.refetch()}
                />
            ) : (
                <InvoiceRequestEvidence
                    prefix={prefix}
                    submission={submission}
                />
            )}

            {!hideEmbeddedMaterials ? (
                <>
                    <DetailWorkspaceSection
                        divider
                        title="来源销售依据"
                        ariaLabel="来源销售依据"
                        className="py-4"
                    >
                        <InvoiceSalesBasisRail
                            instanceId={instanceId}
                            idPrefix={`${prefix}-inline-sales`}
                            materials={materials.data}
                            materialsLoading={materials.isPending}
                            materialsError={materials.error}
                            review={review.data}
                            onRetryMaterials={() => void materials.refetch()}
                            onPreview={onPreview}
                            focusTarget={inlineFocus}
                        />
                    </DetailWorkspaceSection>

                    <DetailWorkspaceSection
                        divider
                        title="票款与额度占用"
                        ariaLabel="票款与额度占用"
                        className="py-4"
                    >
                        <InvoiceFinanceRail
                            idPrefix={`${prefix}-inline-finance`}
                            review={review.data}
                            loading={review.isPending}
                            fetching={review.isFetching || materials.isFetching}
                            error={review.error}
                            onRefresh={refresh}
                            focusTarget={inlineFocus}
                        />
                    </DetailWorkspaceSection>

                    <DetailWorkspaceSection
                        id={`${prefix}-materials`}
                        tabIndex={-1}
                        divider
                        title="合同与提交凭证"
                        subtitle={
                            attachmentCount > 0 ? (
                                <span className="num">
                                    共 {attachmentCount} 个文件
                                </span>
                            ) : undefined
                        }
                        ariaLabel="合同与提交凭证"
                        className={cn(
                            "scroll-mt-16 rounded-md pt-4 pb-5 transition-colors",
                            materialsPulse != null &&
                                "bg-info-soft/25 ring-1 ring-info-border motion-safe:animate-pulse",
                        )}
                    >
                        {submittedFiles?.length ? (
                            <ApprovalMaterialFiles
                                instanceId={instanceId}
                                attachments={submittedFiles}
                                idPrefix={`${prefix}-submitted-file`}
                                onSelectFile={onSelectFile}
                                activeFileId={activeFileId}
                            />
                        ) : null}
                        {currentFiles ? (
                            <>
                                <p className="num text-xs text-muted-foreground">
                                    来源销售单 · V
                                    {currentFiles.source.revision_no} ·
                                    当前生效版本
                                </p>
                                <ApprovalMaterialFiles
                                    instanceId={instanceId}
                                    attachments={currentFiles.attachments}
                                    sourceRevisionId={
                                        currentFiles.source.revision_id
                                    }
                                    idPrefix={`${prefix}-current-file`}
                                    onSelectFile={onSelectFile}
                                    activeFileId={activeFileId}
                                    emptyMessage={
                                        currentFiles.unavailable_reason ??
                                        "此销售版本未关联可读取的合同或凭证，请联系销售核对归档资料。"
                                    }
                                />
                            </>
                        ) : !submittedFiles?.length ? (
                            <p className="text-xs text-muted-foreground">
                                {materials.isPending
                                    ? "正在读取合同与凭证…"
                                    : materials.isError
                                      ? "合同与凭证读取失败。"
                                      : "暂无提交附件或销售合同凭证。"}
                            </p>
                        ) : null}
                    </DetailWorkspaceSection>
                </>
            ) : null}
        </div>
    )
}

function CopyableTaxNumber({
    id,
    label,
    value,
}: {
    id: string
    label: string
    value?: string
}) {
    if (!value) return null
    return (
        <span className="inline-flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5">
            <span className="num min-w-0 select-all wrap-anywhere">
                {value}
            </span>
            <Button
                id={id}
                type="button"
                variant="ghost"
                size="xs"
                aria-label={`复制${label}`}
                className="h-5 px-1.5 text-tiny font-normal text-muted-foreground hover:text-foreground"
                onClick={async () => {
                    try {
                        await navigator.clipboard.writeText(value)
                        toast.add({
                            title: `已复制${label}`,
                            type: "success",
                        })
                    } catch {
                        toast.add({
                            title: `复制失败，请选中${label}手动复制`,
                            type: "error",
                        })
                    }
                }}
            >
                <CopyIcon aria-hidden="true" className="size-3" />
                复制
            </Button>
        </span>
    )
}

function Loading({ children }: { children: ReactNode }) {
    return (
        <p
            role="status"
            className="flex items-center gap-2 text-xs text-muted-foreground"
        >
            <Spinner />
            {children}
        </p>
    )
}

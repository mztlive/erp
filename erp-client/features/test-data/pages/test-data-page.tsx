"use client"

import { useState } from "react"
import type { ColumnDef } from "@tanstack/react-table"
import { RotateCcwIcon, SearchIcon } from "lucide-react"

import {
    BusinessEmptyState,
    BusinessFailureState,
    ListDataTable,
    QuickPreviewSheet,
    TableIdentityCell,
    TableRowActions,
    TableTextCell,
} from "@/components/business"
import { ListWorkspacePage } from "@/components/business/list-workspace"
import { FormalActionConfirmDialog } from "@/components/business/workflow"
import { Alert, AlertDescription } from "@/components/ui/alert"
import {
    DescriptionDetails,
    DescriptionItem,
    DescriptionList,
    DescriptionTerm,
} from "@/components/ui/description-list"
import { StatusBadge } from "@/components/ui/status-badge"
import { useAccountProfileQuery } from "@/features/auth/queries"
import type { IsolationBatch } from "@/features/test-data/api"
import { IsolationDialog } from "@/features/test-data/components/isolation-dialog"
import { IsolationItems } from "@/features/test-data/components/isolation-items"
import {
    useIsolationCommands,
    useIsolationHistory,
} from "@/features/test-data/hooks/queries"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime, unixSecondsToIsoOrEmpty } from "@/lib/datetime"
import { hasPermission } from "@/lib/permissions"

const PAGE_SIZE = 20

function formatTime(value: number | null) {
    return formatDateTime(unixSecondsToIsoOrEmpty(value))
}

export function TestDataPage() {
    const account = useAccountProfileQuery()
    const canRead = hasPermission(account.data?.permissions, "test_data:read")
    const canPreview =
        canRead && hasPermission(account.data?.permissions, "sales_order:list")
    const canManage = hasPermission(
        account.data?.permissions,
        "test_data:manage",
    )
    const [page, setPage] = useState(1)
    const [notice, setNotice] = useState<string | null>(null)
    const [creating, setCreating] = useState(false)
    const [preview, setPreview] = useState<IsolationBatch | null>(null)
    const [restoreBatch, setRestoreBatch] = useState<IsolationBatch | null>(
        null,
    )
    const history = useIsolationHistory(page, canRead)
    const { restore } = useIsolationCommands()

    const columns: ColumnDef<IsolationBatch>[] = [
        {
            accessorKey: "id",
            header: "隔离批次",
            cell: ({ row }) => <span className="num">{row.original.id}</span>,
            meta: { width: "reference" },
        },
        {
            accessorKey: "order_numbers",
            header: "销售单号",
            cell: ({ row }) => (
                <TableTextCell
                    numeric
                    value={row.original.order_numbers.join("、")}
                />
            ),
            meta: { width: "flex" },
        },
        {
            accessorKey: "reason",
            header: "隔离原因",
            cell: ({ row }) => <TableTextCell value={row.original.reason} />,
            meta: { width: "default" },
        },
        {
            accessorKey: "isolated_by",
            header: "隔离人 / 时间",
            cell: ({ row }) => (
                <TableIdentityCell
                    primary={row.original.isolated_by}
                    secondary={formatTime(row.original.isolated_at)}
                    numericSecondary
                />
            ),
            meta: { width: "default" },
        },
        {
            accessorKey: "restored_at",
            header: "状态",
            cell: ({ row }) => (
                <StatusBadge
                    tone={row.original.restored_at ? "neutral" : "info"}
                    label={row.original.restored_at ? "已恢复" : "已隔离"}
                />
            ),
            meta: { width: "status" },
        },
        ...(canManage
            ? [
                  {
                      id: "actions",
                      header: "操作",
                      cell: ({ row }) =>
                          row.original.restored_at ? null : (
                              <TableRowActions
                                  moreId={`test-data-actions-${toAutomationIdSegment(row.original.id)}`}
                                  moreLabel="更多隔离批次操作"
                                  actions={[
                                      {
                                          id: `test-data-restore-${toAutomationIdSegment(row.original.id)}`,
                                          label: "恢复",
                                          icon: RotateCcwIcon,
                                          onClick: () => {
                                              restore.reset()
                                              setRestoreBatch(row.original)
                                          },
                                      },
                                  ]}
                              />
                          ),
                      meta: { width: "actions", align: "end" },
                  } satisfies ColumnDef<IsolationBatch>,
              ]
            : []),
    ]

    return (
        <ListWorkspacePage
            title="测试数据管理"
            eyebrow=""
            loading={account.isPending}
            notices={
                notice ? (
                    <Alert variant="success" role="status">
                        <AlertDescription>{notice}</AlertDescription>
                    </Alert>
                ) : null
            }
            actions={
                canPreview
                    ? [
                          {
                              actionKey: "preview",
                              id: "test-data-open-isolation",
                              label: "预览测试单据",
                              type: "button",
                              tier: "primary",
                              icon: SearchIcon,
                              onClick: () => setCreating(true),
                          },
                      ]
                    : []
            }
            surface={{
                ariaLabel: "隔离记录",
                table: canRead ? (
                    <ListDataTable
                        id="test-data-history"
                        caption="隔离记录"
                        entityName="隔离记录"
                        data={history.data?.items ?? []}
                        columns={columns}
                        getRowId={(row) => row.id}
                        rowLabel={(row) => row.id}
                        onRowPreview={setPreview}
                        pagination={{
                            pageIndex: page - 1,
                            pageSize: PAGE_SIZE,
                        }}
                        pageSizeOptions={[PAGE_SIZE]}
                        onPaginationChange={({ pageIndex }) =>
                            setPage(pageIndex + 1)
                        }
                        rowCount={history.data?.total ?? 0}
                        loading={history.isPending || history.isFetching}
                        isError={history.isError}
                        error={history.error}
                        onRetry={() => void history.refetch()}
                        showColumnVisibility={false}
                        defaultColumnPinning={{
                            left: ["id"],
                            right: ["actions"],
                        }}
                        emptyCopy={{ emptyTitle: "暂无隔离记录" }}
                    />
                ) : account.isError ? (
                    <BusinessFailureState
                        error={account.error}
                        idPrefix="test-data-account-error"
                        onRetry={() => void account.refetch()}
                    />
                ) : (
                    <BusinessEmptyState
                        kind="no-scope"
                        title="你没有查看测试数据的权限"
                        description="请联系系统管理员开通权限。"
                    />
                ),
            }}
        >
            {canPreview && creating ? (
                <IsolationDialog
                    canManage={canManage}
                    onClose={() => setCreating(false)}
                    onIsolated={(batch) => {
                        setCreating(false)
                        setPage(1)
                        setNotice(
                            `已隔离 ${batch.order_numbers.length} 张销售单及其关联记录`,
                        )
                    }}
                />
            ) : null}
            {canRead && preview ? (
                <QuickPreviewSheet
                    idPrefix="test-data-batch-preview"
                    open
                    onOpenChange={(open) => !open && setPreview(null)}
                    title="隔离记录"
                    identity={<span className="num">{preview.id}</span>}
                    description={preview.reason}
                >
                    <DescriptionList columns="one" className="mb-4">
                        <DescriptionItem>
                            <DescriptionTerm>隔离人</DescriptionTerm>
                            <DescriptionDetails>
                                {preview.isolated_by}
                            </DescriptionDetails>
                        </DescriptionItem>
                        <DescriptionItem>
                            <DescriptionTerm>隔离时间</DescriptionTerm>
                            <DescriptionDetails className="num">
                                {formatTime(preview.isolated_at)}
                            </DescriptionDetails>
                        </DescriptionItem>
                        {preview.restored_at ? (
                            <>
                                <DescriptionItem>
                                    <DescriptionTerm>恢复人</DescriptionTerm>
                                    <DescriptionDetails>
                                        {preview.restored_by}
                                    </DescriptionDetails>
                                </DescriptionItem>
                                <DescriptionItem>
                                    <DescriptionTerm>恢复时间</DescriptionTerm>
                                    <DescriptionDetails className="num">
                                        {formatTime(preview.restored_at)}
                                    </DescriptionDetails>
                                </DescriptionItem>
                            </>
                        ) : null}
                    </DescriptionList>
                    <IsolationItems items={preview.items} />
                </QuickPreviewSheet>
            ) : null}
            {canRead && canManage && restoreBatch ? (
                <FormalActionConfirmDialog
                    idPrefix="test-data-restore-confirm"
                    open
                    onOpenChange={(open) => {
                        if (!open && !restore.isPending) setRestoreBatch(null)
                    }}
                    title="恢复测试单据"
                    description={`本批 ${restoreBatch.order_numbers.length} 张销售单及关联记录将重新出现在业务入口。`}
                    actionLabel="恢复"
                    confirmLabel="确认恢复"
                    cancelLabel="取消"
                    showStatusChange={false}
                    fromStatus="已隔离"
                    toStatus="已恢复"
                    summary={[restoreBatch.order_numbers.join("、")]}
                    pending={restore.isPending}
                    onConfirm={async () => {
                        await restore.mutateAsync(restoreBatch.id)
                        setRestoreBatch(null)
                        setNotice("测试单据已恢复")
                    }}
                />
            ) : null}
        </ListWorkspacePage>
    )
}

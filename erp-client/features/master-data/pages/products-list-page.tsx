"use client"

import * as React from "react"
import type { FixedSku } from "@/features/supplier-offerings/types"
import { useRouter } from "@/lib/navigation"
import { CircleAlertIcon, UploadIcon, XIcon } from "lucide-react"

import { ListDataTable } from "@/components/business/list-workspace"
import { Alert, AlertAction, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { toast } from "@/components/ui/toast"
import { LifecycleMetricStrip } from "@/features/master-data/components/list/lifecycle-metric-strip"
import { ListPageFrame } from "@/features/master-data/components/list/list-page-frame"
import { ProductListSelectionBar } from "@/features/master-data/components/list/product-list-selection-bar"
import { ProductListToolbar } from "@/features/master-data/components/list/product-list-toolbar"
import { productsListStyles } from "./products-list-styles"
import { ProductBatchListingDialog } from "@/features/master-data/components/product/product-batch-listing-dialog"
import { ProductSupplyDialog } from "@/features/master-data/components/product/product-supply-dialog"
import { ProductDisableDialog } from "@/features/master-data/components/shared/disable-action-dialog"
import { useListPageChrome } from "@/features/master-data/hooks/use-list-page-chrome"
import { useProductListColumns } from "@/features/master-data/hooks/use-product-list-columns"
import { useProductListSkusQuery } from "@/features/master-data/hooks/queries"
import { useProductListState } from "@/features/master-data/hooks/use-product-list-state"
import { masterDataCopy } from "@/features/master-data/lib/copy"
import {
    masterDataCreateAction,
    masterDataExportAction,
} from "@/features/master-data/lib/list-page-actions"
import { RegisterSupplyForSkuDialog } from "@/features/supplier-offerings/components/dialogs/register-supply-for-sku-dialog"
import { ProductImportDialog } from "@/features/master-data/components/product/product-import-dialog"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { launchNavDelivery } from "@/lib/nav-delivery"
import { hasPermission } from "@/lib/permissions"
import { openWorkspaceBackgroundTasks } from "@/lib/workspace-tabs"
import { useAccountProfileQuery } from "@/features/auth/queries"
import type {
    MasterDataListItem,
    ProductListSkuSummary,
} from "@/features/master-data/types"
import type { ProductImportJob } from "@/features/master-data/api/product-import"

/** 导入动作按钮与投递落点：动作 id 同时是动画起点。 */
const IMPORT_ACTION_ID = "master-data-products-list-import"
const BACKGROUND_TASKS_HREF = "/governance/background-jobs"

function toSupplySkus(
    product: MasterDataListItem,
    skus: readonly ProductListSkuSummary[],
): FixedSku[] {
    return skus.map((sku) => ({
        skuId: sku.skuId,
        skuCode: sku.skuNo,
        skuName: sku.skuName || product.name,
        productName: product.name,
        specification: sku.specification,
        baseUnit: sku.baseUnit,
        productKind: product.productKind,
    }))
}

export function ProductsListPage() {
    const router = useRouter()
    const accountProfile = useAccountProfileQuery()
    const canViewBackgroundJobs = hasPermission(
        accountProfile.data?.permissions,
        "background_job:list",
    )
    const [supplyDialogFixedSku, setSupplyDialogFixedSku] =
        React.useState<FixedSku>()
    const [supplyDialogProduct, setSupplyDialogProduct] =
        React.useState<MasterDataListItem | null>(null)
    const [importOpen, setImportOpen] = React.useState(false)
    const { searchInputRef, resultsHeadingRef, lastFocusedRowId } =
        useListPageChrome()
    const state = useProductListState(searchInputRef)
    const supplyOptionsQuery = useProductListSkusQuery(
        state.canAddSupply && supplyDialogProduct
            ? [supplyDialogProduct.stableId]
            : [],
        state.canReadUnits,
    )
    const exportPending = state.exportPending
    const { filters } = state
    const openSupply = (
        product: MasterDataListItem,
        skus: readonly ProductListSkuSummary[],
    ) => {
        const options = toSupplySkus(product, skus)
        setSupplyDialogFixedSku(options.length === 1 ? options[0] : undefined)
        setSupplyDialogProduct(product)
        state.setSupplyDialogSkus(options)
    }
    const columns = useProductListColumns({
        canUpdateProductListing: state.canUpdateProductListing,
        canReadSkus: state.canReadSkus,
        canReadOfferings: state.canReadOfferings,
        currentSupplySkuIds: state.currentSupplySkuIds,
        lastFocusedRowId,
        productSkusByProduct: state.productSkusByProduct,
        productSkusPending: state.productSkusQuery.isPending,
        productSkusError: state.productSkusQuery.isError,
        productListingPending: state.productListingMutation.isPending,
        productListingProductId:
            state.productListingMutation.variables?.productId,
        batchListingPending: state.batchProductListingMutation.isPending,
        rows: state.rows,
        supplierOfferingsPending: state.supplierOfferingsQuery.isPending,
        supplierOfferingsError: state.supplierOfferingsQuery.isError,
        onUpdateProductListing: state.updateProductListing,
        onSupplyProduct: state.setSupplyProduct,
        onSourceDiff: state.canReadProductDetail
            ? (product) => {
                  lastFocusedRowId.current = product.stableId
                  router.push(
                      `/master-data/products/${encodeURIComponent(product.stableId)}?sourceDiff=true`,
                  )
              }
            : undefined,
        onAddSupply: state.canAddSupply
            ? (product) => {
                  state.setSupplyProduct(null)
                  openSupply(
                      product,
                      state.productSkusByProduct.get(product.stableId) ?? [],
                  )
              }
            : undefined,
        onDisableTarget: state.canUpdateProductListing
            ? state.setDisableTarget
            : undefined,
    })
    const hasActiveFilters =
        filters.q.trim() !== "" || filters.hasStructuredProductFilters
    const noScope = state.listQuery.data?.emptyReason === "no_scope"
    const listLoadFailed = state.listQuery.isError || !state.listQuery.data
    const returnFocusToRow = () => {
        const rowId = lastFocusedRowId.current
        if (!rowId) return true
        const row = document
            .getElementById("master-data-products-list-table")
            ?.querySelector<HTMLElement>(
                `[data-row-id="${CSS.escape(rowId)}"][tabindex]`,
            )
        return row ?? true
    }
    const openCreate = () => router.push("/master-data/products/new")
    const openDetail = (stableId: string) => {
        lastFocusedRowId.current = stableId
        router.push(`/master-data/products/${stableId}?section=overview`)
    }
    // 导入只做任务投递：本页不留进度，用曲线把任务飞到侧栏「后台任务」，结果由 toast 交代。
    const onImportSubmitted = (job: ProductImportJob) => {
        launchNavDelivery(
            "background-task",
            document.getElementById(IMPORT_ACTION_ID),
        )
        toast.add({
            id: `master-data-products-list-import-${toAutomationIdSegment(job.id)}`,
            title: "导入任务已提交",
            description: `「${job.file_name ?? "所选文件"}」共 ${job.total_count} 行，正在后台逐行导入，进度与结果在「后台任务」查看。`,
            type: "success",
            timeout: 6000,
            actionProps: {
                children: "查看任务",
                onClick: () => {
                    if (canViewBackgroundJobs) {
                        router.push(BACKGROUND_TASKS_HREF)
                        return
                    }
                    openWorkspaceBackgroundTasks()
                },
            },
        })
    }

    return (
        <ListPageFrame
            resource="products"
            eyebrow=""
            title="商品列表"
            views={
                <LifecycleMetricStrip
                    idPrefix="master-data-products-list-metrics"
                    metrics={state.syncedMetrics}
                    metricKey={filters.metricKey}
                    ariaLabel="商品列表指标筛选"
                    allLabel="全部商品"
                    variant="inline"
                    onChangeLifecycle={filters.changeLifecycle}
                />
            }
            alerts={
                state.listingError ? (
                    <Alert variant="destructive" className="items-center">
                        <CircleAlertIcon aria-hidden="true" />
                        <AlertDescription className="text-body-compact">
                            {state.listingError}
                        </AlertDescription>
                        <AlertAction className="top-1/2 right-2.5 -translate-y-1/2">
                            <Button
                                id="master-data-products-list-listing-error-dismiss"
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                className="text-destructive-soft-foreground/80 hover:bg-destructive/10 hover:text-destructive-soft-foreground"
                                aria-label="关闭错误提示"
                                onClick={state.clearListingError}
                            >
                                <XIcon aria-hidden="true" />
                            </Button>
                        </AlertAction>
                    </Alert>
                ) : null
            }
            actions={[
                {
                    id: IMPORT_ACTION_ID,
                    actionKey: "import",
                    label: "导入",
                    icon: UploadIcon,
                    tier: "quiet",
                    hidden: !state.canCreate,
                    disabled: !state.canCreate,
                    title: !state.canCreate
                        ? state.createBlockedReason
                        : undefined,
                    onClick: () => setImportOpen(true),
                },
                {
                    ...masterDataExportAction({
                        id: "master-data-products-list-export",
                        pending: exportPending,
                        rowCount: state.rows.length,
                        onClick: state.onExport,
                    }),
                    tier: "quiet",
                },
                masterDataCreateAction({
                    id: "master-data-products-list-create",
                    canCreate: state.canCreate,
                    blockedReason: state.createBlockedReason,
                    onClick: openCreate,
                }),
            ]}
            resultsLabel={`商品列表 · ${state.rows.length} 条结果`}
            resultsHeadingRef={resultsHeadingRef}
            loading={state.listQuery.isPending}
            surface={{
                ariaLabel: "商品列表",
                toolbar: (
                    <ProductListToolbar
                        idPrefix="master-data-products-list-toolbar"
                        searchInputRef={searchInputRef}
                        filters={filters}
                        appliedChips={state.appliedChips}
                        productFilterOptionsQuery={
                            state.productFilterOptionsQuery
                        }
                        loading={state.listQuery.isFetching}
                        failed={state.listQuery.isError}
                    />
                ),
                selectionBarOpen:
                    state.canUpdateProductListing &&
                    state.selection.selectedCount > 0,
                selectionBar: state.canUpdateProductListing ? (
                    <ProductListSelectionBar
                        resultCount={state.rows.length}
                        pageRowCount={state.pageRows.length}
                        selectedCount={state.selection.selectedCount}
                        actionableCount={
                            state.batchListingPartition.actionable.length
                        }
                        skippedCount={
                            state.batchListingPartition.skipped.length
                        }
                        allPageSelected={state.selection.allPageSelected}
                        busy={state.batchProductListingMutation.isPending}
                        onSelectPage={state.selection.selectAllPage}
                        onClear={state.selection.clear}
                        onBatchList={state.openBatchListingDialog}
                    />
                ) : undefined,
                tableClassName: productsListStyles.table,
                table: (
                    <ListDataTable
                        id="master-data-products-list-table"
                        entityName="商品"
                        caption="商品列表"
                        data={state.pageRows}
                        columns={columns}
                        defaultColumnVisibility={{
                            stableNo: false,
                            revisionNo: false,
                            revisionTiming: false,
                            skuNames: false,
                            blocker: false,
                        }}
                        defaultColumnOrder={[
                            "__selection",
                            "name",
                            "maintainer",
                            "skuCount",
                            "skuPriceRange",
                            "supply",
                            "lifecycle",
                            "listing",
                            "sourceDiff",
                            "actions",
                            "stableNo",
                            "revisionNo",
                            "revisionTiming",
                            "skuNames",
                            "blocker",
                        ]}
                        getRowId={(row) => row.stableId}
                        rowLabel={(row) => `${row.name}（${row.stableNo}）`}
                        sorting={state.sorting}
                        onSortingChange={state.onSortingChange}
                        enableRowSelection={state.canUpdateProductListing}
                        rowSelection={state.selection.rowSelection}
                        onRowSelectionChange={
                            state.selection.onRowSelectionChange
                        }
                        rowCount={state.rows.length}
                        pagination={filters.pagination}
                        onPaginationChange={filters.changePagination}
                        loading={state.listQuery.isFetching}
                        defaultColumnPinning={{
                            left: ["name"],
                            right: ["actions"],
                        }}
                        isError={listLoadFailed}
                        error={state.listQuery.error}
                        onRetry={() => void state.listQuery.refetch()}
                        retryButtonId="master-data-products-list-retry"
                        noScope={noScope}
                        hasActiveFilters={hasActiveFilters}
                        onClearFilters={filters.clearAllFilters}
                        clearFiltersButtonId="master-data-products-list-empty-clear-filters"
                        canCreate={state.canCreate}
                        onCreate={openCreate}
                        createButtonId="master-data-products-list-empty-create"
                        createLabel={masterDataCopy.actionCreate}
                        emptyCopy={{
                            filterDescription:
                                masterDataCopy.filterEmptyDescription,
                        }}
                        onRowPreview={
                            state.canReadProductDetail
                                ? (row) => openDetail(row.stableId)
                                : undefined
                        }
                        onRowOpen={
                            state.canReadProductDetail
                                ? (row) => openDetail(row.stableId)
                                : undefined
                        }
                    />
                ),
            }}
        >
            {state.canReadOfferings && !state.supplyDialogSkus && (
                <ProductSupplyDialog
                    product={state.supplyProduct}
                    finalFocus={returnFocusToRow}
                    skus={
                        state.supplyProduct
                            ? (state.productSkusByProduct.get(
                                  state.supplyProduct.stableId,
                              ) ?? [])
                            : []
                    }
                    skuLoading={state.productSkusQuery.isPending}
                    skuError={state.productSkusQuery.error}
                    offerings={state.supplierOfferingsQuery.data ?? []}
                    offeringLoading={
                        state.productPageSkuIds.length > 0 &&
                        state.supplierOfferingsQuery.isPending
                    }
                    offeringError={state.supplierOfferingsQuery.error}
                    onRetrySkus={() => void state.productSkusQuery.refetch()}
                    onRetryOfferings={() =>
                        void state.supplierOfferingsQuery.refetch()
                    }
                    onAddSupply={(sku) => {
                        if (!state.supplyProduct) return
                        openSupply(state.supplyProduct, [sku])
                    }}
                    onOpenChange={(open) => {
                        if (!open) state.setSupplyProduct(null)
                    }}
                />
            )}
            {state.canAddSupply && state.supplyDialogSkus ? (
                <RegisterSupplyForSkuDialog
                    open
                    fixedSku={supplyDialogFixedSku}
                    skuOptions={state.supplyDialogSkus}
                    onRefreshSkus={async () => {
                        if (!supplyDialogProduct) return
                        const result = await supplyOptionsQuery.refetch({
                            throwOnError: true,
                        })
                        state.setSupplyDialogSkus(
                            toSupplySkus(
                                supplyDialogProduct,
                                result.data ?? [],
                            ),
                        )
                    }}
                    onOpenChange={(open) => {
                        if (!open) state.setSupplyDialogSkus(null)
                    }}
                />
            ) : null}
            <ProductDisableDialog
                open={
                    state.canUpdateProductListing && state.disableTarget != null
                }
                onOpenChange={(open) => {
                    if (!open) state.setDisableTarget(null)
                }}
                target={state.disableTarget}
            />
            {state.canUpdateProductListing
                ? state.listingConfirmationDialog
                : null}
            {state.canUpdateProductListing ? (
                <ProductBatchListingDialog
                    open={state.batchListingOpen}
                    rows={state.selection.selectedRows}
                    filterSummary={state.filterSnapshotLabel}
                    totalResultCount={state.rows.length}
                    pending={state.batchProductListingMutation.isPending}
                    progress={state.batchListingProgress}
                    result={state.batchListingResult}
                    onOpenChange={(open) => {
                        if (!open) state.closeBatchListingDialog()
                    }}
                    onRemove={state.selection.remove}
                    onConfirm={(actionable, skipped) =>
                        void state.submitBatchListing(actionable, skipped)
                    }
                    onRetryFailed={(failedRows) =>
                        void state.retryFailedBatchListing(failedRows)
                    }
                />
            ) : null}
            {state.canCreate && importOpen ? (
                <ProductImportDialog
                    onClose={() => setImportOpen(false)}
                    onSubmitted={onImportSubmitted}
                />
            ) : null}
        </ListPageFrame>
    )
}

"use client"

import * as React from "react"
import { useRouter } from "@/lib/navigation"
import {
    ChevronDownIcon,
    CircleHelpIcon,
    DownloadIcon,
    PackageSearchIcon,
} from "lucide-react"

import { PageScaffold } from "@/components/business"
import { Button } from "@/components/ui/button"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { LoadingButton } from "@/components/ui/loading-button"
import { toast } from "@/components/ui/toast"
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@/components/ui/popover"
import {
    ListDataTable,
    ListWorkSurface,
    ListWorkspaceHeader,
    listWorkspaceStyles as styles,
} from "@/components/business/list-workspace"
import { sellableItemsListStyles as poolStyles } from "./sellable-items-list-styles"
import {
    SellableGallerySelectionBar,
    SellableSelectAll,
} from "@/features/master-data/components/list/sellable-gallery-selection-bar"
import { SellableItemsListToolbar } from "@/features/master-data/components/list/sellable-items-list-toolbar"
import { SellableItemsGallery } from "@/features/master-data/components/list/sellable-gallery"
import { SellableLayoutToggle } from "@/features/master-data/components/list/sellable-layout-toggle"
import { SellablePreviewDialog } from "@/features/master-data/components/list/sellable-preview-dialog"
import { SellablePreviewSheet } from "@/features/master-data/components/list/sellable-preview-sheet"
import { useCreatePermission } from "@/features/master-data/hooks/use-create-permission"
import { useListPageChrome } from "@/features/master-data/hooks/use-list-page-chrome"
import {
    useSellableExcelExport,
    type SellableExcelExportMode,
} from "@/features/master-data/hooks/use-sellable-excel-export"
import { useSellableGallerySelection } from "@/features/master-data/hooks/use-sellable-gallery-selection"
import { useSellableListColumns } from "@/features/master-data/hooks/use-sellable-list-columns"
import { useSellableListState } from "@/features/master-data/hooks/use-sellable-list-state"
import { masterDataCopy } from "@/features/master-data/lib/copy"
import type { SellableListLayout } from "@/features/master-data/lib/sellable-list-layout"
import { BookCreateDialog } from "@/features/sales-selection/components/book-create-dialog"
import { launchNavDelivery } from "@/lib/nav-delivery"
import {
    describePoolSource,
    resolvePoolSourceKind,
} from "@/features/sales-selection/lib/pool-source"

export function SellableItemsListPage() {
    const router = useRouter()
    const { searchInputRef, resultsHeadingRef, lastFocusedRowId } =
        useListPageChrome()
    const state = useSellableListState(searchInputRef)
    const excelExport = useSellableExcelExport()
    const { filters } = state
    const layout = filters.layout
    const isGallery = layout === "gallery"
    const selectAllLabel = isGallery
        ? masterDataCopy.sellableSelectAll
        : masterDataCopy.sellableSelectAllPage
    const { canCreate: canExport } = useCreatePermission("sellable_sku:list")
    const { canCreate: canLaunchSelection } = useCreatePermission(
        "sales_selection_booklet:create",
    )
    const canSelect = canExport || canLaunchSelection
    const selection = useSellableGallerySelection(
        state.rows,
        `${canSelect}:${state.selectionResetKey}`,
    )
    const somePageSelected =
        selection.pageSelectedCount > 0 && !selection.allPageSelected
    const columns = useSellableListColumns()
    const hasActiveFilters =
        filters.q.trim() !== "" || filters.hasStructuredSellableFilters
    const listLoadFailed = state.list.isError
    const exportsSelection = isGallery || selection.selectedCount > 0
    const exportPending = excelExport.pending
    const listActionsBlocked = listLoadFailed || state.list.isPlaceholderData
    const exportDisabled =
        listActionsBlocked ||
        exportPending ||
        (exportsSelection
            ? selection.selectedCount === 0
            : state.list.total === 0)

    const [selectionLaunchOpen, setSelectionLaunchOpen] = React.useState(false)
    const launchButtonRef = React.useRef<HTMLSpanElement>(null)
    const hasSelection = canSelect && selection.selectedCount > 0
    const sourceKind = resolvePoolSourceKind(selection.selectedCount)
    const sourceSummary = describePoolSource({
        kind: sourceKind,
        itemCount:
            sourceKind === "SELECTION"
                ? selection.selectedCount
                : state.list.total,
        filterLabel: state.appliedChips.map((chip) => chip.label).join(" · "),
    })
    const launchDisabled =
        listActionsBlocked || (!hasSelection && state.list.total === 0)

    const changeLayout = React.useCallback(
        (next: SellableListLayout) => {
            if (next === layout) return
            state.setPreviewId(null)
            setSelectionLaunchOpen(false)
            filters.setLayout(next)
        },
        [filters, layout, state],
    )

    const handleExport = React.useCallback(
        (mode: SellableExcelExportMode) => {
            if (exportsSelection && selection.selectedCount === 0) return
            const request = exportsSelection
                ? {
                      mode,
                      query: {
                          resource: "sellable-items" as const,
                          q: filters.q.trim() || undefined,
                          productKind: filters.productKind,
                          productCategoryId: filters.productCategoryId,
                          productBrandId: filters.productBrandId,
                          deliveryRegion: filters.deliveryRegion,
                          deliveryExtent: filters.deliveryExtent,
                          includeFreightExtra: filters.includeFreightExtra,
                          productPriceKind: filters.productPriceKind,
                          productSalesPriceMin: filters.productSalesPriceMin,
                          productSalesPriceMax: filters.productSalesPriceMax,
                          // 只按勾选的商品复核，不重新取回全部结果。
                          skuIds: [...selection.selectedIds],
                      },
                      selectedIds: selection.selectedIds,
                  }
                : { mode, query: state.exportQuery }

            void excelExport.handleExcelExport(request)
        },
        [
            excelExport,
            exportsSelection,
            filters,
            selection.selectedCount,
            selection.selectedIds,
            state.exportQuery,
        ],
    )

    const isPrimaryExport =
        hasSelection && !canLaunchSelection && !filters.hasPendingChanges
    const exportButton = canExport ? (
        <DropdownMenu>
            <DropdownMenuTrigger
                disabled={exportDisabled}
                render={
                    <LoadingButton
                        id="master-data-sellable-items-list-export"
                        loading={exportPending}
                        type="button"
                        variant={
                            isPrimaryExport
                                ? exportDisabled
                                    ? "secondary"
                                    : "default"
                                : "ghost"
                        }
                        size="sm"
                        className={
                            isPrimaryExport ? undefined : styles.quietButton
                        }
                        disabled={exportDisabled}
                        title={
                            listLoadFailed
                                ? "请重试当前查询"
                                : state.list.isPlaceholderData
                                  ? "请等待当前查询完成"
                                  : isGallery && !hasSelection
                                    ? "请先勾选要导出的商品"
                                    : undefined
                        }
                    />
                }
            >
                {!exportPending ? (
                    <DownloadIcon data-icon="inline-start" aria-hidden="true" />
                ) : null}
                {exportPending
                    ? "导出中…"
                    : exportsSelection
                      ? `${masterDataCopy.sellableExportSelected}${selection.selectedCount > 0 ? ` ${selection.selectedCount}` : ""}`
                      : "导出当前结果"}
                {!exportPending ? (
                    <ChevronDownIcon
                        data-icon="inline-end"
                        aria-hidden="true"
                    />
                ) : null}
            </DropdownMenuTrigger>
            <DropdownMenuContent
                align="end"
                side={hasSelection ? "top" : "bottom"}
                className="w-64 p-1.5"
            >
                <DropdownMenuItem
                    id="master-data-sellable-items-export-external"
                    className="items-start gap-2.5 py-2"
                    disabled={exportDisabled}
                    onClick={() => handleExport("external")}
                >
                    <DownloadIcon
                        aria-hidden="true"
                        className="mt-0.5 size-4 text-muted-foreground"
                    />
                    <div className="min-w-0">
                        <p className="font-medium">导出对外版（给客户）</p>
                        <p className="text-xs text-muted-foreground">
                            隐藏内部参考价、起订量与供应商信息
                        </p>
                    </div>
                </DropdownMenuItem>
                <DropdownMenuItem
                    id="master-data-sellable-items-export-internal"
                    className="items-start gap-2.5 py-2"
                    disabled={exportDisabled}
                    onClick={() => handleExport("internal")}
                >
                    <DownloadIcon
                        aria-hidden="true"
                        className="mt-0.5 size-4 text-muted-foreground"
                    />
                    <div className="min-w-0">
                        <p className="font-medium">导出对内版（内部用）</p>
                        <p className="text-xs text-muted-foreground">
                            保留全部内部参考价与供应商信息
                        </p>
                    </div>
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    ) : null
    const launchButton = canLaunchSelection ? (
        <span ref={launchButtonRef} className="inline-flex max-w-full">
            <Button
                id="master-data-sellable-items-launch-selection"
                type="button"
                variant={
                    launchDisabled || filters.hasPendingChanges
                        ? "secondary"
                        : "default"
                }
                size="sm"
                disabled={launchDisabled}
                title={
                    listLoadFailed
                        ? "请重试当前查询"
                        : state.list.isPlaceholderData
                          ? "请等待当前查询完成"
                          : sourceSummary
                }
                onClick={() => setSelectionLaunchOpen(true)}
            >
                <PackageSearchIcon
                    data-icon="inline-start"
                    aria-hidden="true"
                />
                {hasSelection
                    ? `发起选品 ${selection.selectedCount}`
                    : "发起选品"}
            </Button>
        </span>
    ) : null
    const canSelectRows =
        canSelect && !listActionsBlocked && state.rows.length > 0
    const clearSelection = () => {
        if (
            document.activeElement?.closest('[data-slot="list-selection-dock"]')
        ) {
            const targetId = isGallery
                ? "master-data-sellable-items-gallery-select-all"
                : "master-data-sellable-items-list-table-select-all"
            const target = document.getElementById(targetId)
            if (target && !target.matches(":disabled")) target.focus()
            else searchInputRef.current?.focus()
        }
        selection.clear()
    }

    return (
        <PageScaffold density="compact" className={styles.page}>
            <ListWorkspaceHeader
                title="公司商品池"
                views={
                    <SellableLayoutToggle
                        layout={layout}
                        onLayoutChange={changeLayout}
                    />
                }
            >
                <Popover>
                    <PopoverTrigger
                        render={
                            <Button
                                id="master-data-sellable-items-help"
                                variant="ghost"
                                type="button"
                                size="sm"
                                className={styles.quietButton}
                            />
                        }
                    >
                        <CircleHelpIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        查询说明
                    </PopoverTrigger>
                    <PopoverContent align="end" className="rounded-lg p-5">
                        <p className="font-medium">商品池查询说明</p>
                        <p className="text-body-compact text-muted-foreground">
                            {masterDataCopy.sellableItemsHint}
                        </p>
                        {canExport ? (
                            <p className="text-body-compact text-muted-foreground">
                                表格和卡片均可勾选商品，导出对外版（已剔除内部参考价与供应商）或对内版
                                Excel，并附精简配送需求填写页。表格未勾选时导出当前筛选结果。
                            </p>
                        ) : null}
                        {canLaunchSelection ? (
                            <p className="text-body-compact text-muted-foreground">
                                发起选品时，已勾选则按勾选，未勾选则按当前筛选结果。
                            </p>
                        ) : null}
                    </PopoverContent>
                </Popover>
                {!hasSelection ? exportButton : null}
                {!hasSelection ? launchButton : null}
            </ListWorkspaceHeader>

            <h2
                id="master-data-sellable-items-results"
                ref={resultsHeadingRef}
                tabIndex={-1}
                className="sr-only outline-none"
            >
                {`公司商品池 · ${state.list.total} 条结果`}
            </h2>

            {canLaunchSelection ? (
                <BookCreateDialog
                    open={selectionLaunchOpen}
                    onOpenChange={setSelectionLaunchOpen}
                    sourceKind={sourceKind}
                    sourceSummary={sourceSummary}
                    initialFilter={{
                        q: filters.q.trim() || undefined,
                        product_kind: filters.productKind,
                        category_id: filters.productCategoryId,
                        brand_id: filters.productBrandId,
                        price_kind: filters.productPriceKind,
                        sales_price_min: filters.productSalesPriceMin,
                        sales_price_max: filters.productSalesPriceMax,
                        delivery_region_code: filters.deliveryRegion,
                        delivery_extent: filters.deliveryRegion
                            ? filters.deliveryExtent
                            : undefined,
                        include_freight_extra: filters.deliveryRegion
                            ? filters.includeFreightExtra
                            : undefined,
                    }}
                    initialSkuIds={
                        sourceKind === "SELECTION"
                            ? [...selection.selectedIds]
                            : []
                    }
                    onFlyToNav={() =>
                        launchNavDelivery(
                            "selection-booklet",
                            launchButtonRef.current,
                        )
                    }
                    onLaunched={({ bookId, customerName, prepared }) => {
                        toast.add({
                            title: prepared ? "正在准备选品册" : "选品册已创建",
                            description: prepared
                                ? `正在为「${customerName}」生成专属选品册商品清单。`
                                : `已为「${customerName}」创建选品册，准备未开始，可在选品册继续。`,
                            type: prepared ? "success" : "warning",
                            timeout: 6000,
                            actionProps: {
                                children: "查看这本",
                                onClick: () =>
                                    router.push(`/sales/selection/${bookId}`),
                            },
                        })
                    }}
                />
            ) : null}

            {isGallery ? (
                <SellablePreviewDialog
                    idPrefix="master-data-sellable-items-preview"
                    previewRow={state.previewRow}
                    lastFocusedRowId={lastFocusedRowId}
                    onClose={() => state.setPreviewId(null)}
                />
            ) : (
                <SellablePreviewSheet
                    idPrefix="master-data-sellable-items-preview"
                    previewRow={state.previewRow}
                    lastFocusedRowId={lastFocusedRowId}
                    onClose={() => state.setPreviewId(null)}
                />
            )}
            <ListWorkSurface
                ariaLabel="可售商品列表"
                toolbar={
                    <SellableItemsListToolbar
                        searchInputRef={searchInputRef}
                        filters={filters}
                        appliedChips={state.appliedChips}
                        filterOptions={state.productFilterOptionsQuery}
                        loading={state.list.isFetching}
                        failed={state.list.isError}
                    />
                }
                tableActions={
                    isGallery &&
                    (canSelect || (!listLoadFailed && state.list.total > 0)) ? (
                        <div className="flex items-center gap-2 text-xs text-muted-foreground">
                            {canSelect ? (
                                <SellableSelectAll
                                    idPrefix="master-data-sellable-items-gallery"
                                    label={selectAllLabel}
                                    disabled={!canSelectRows}
                                    allSelected={selection.allPageSelected}
                                    someSelected={somePageSelected}
                                    onSelectAll={selection.selectAllPage}
                                    onDeselectAll={selection.clearPage}
                                />
                            ) : null}
                            {!listLoadFailed && state.list.total > 0 ? (
                                <span className="num">
                                    共 {state.list.total} 件
                                </span>
                            ) : null}
                        </div>
                    ) : undefined
                }
                selectionBarOpen={hasSelection}
                selectionBar={
                    canSelect ? (
                        <SellableGallerySelectionBar
                            idPrefix={
                                isGallery
                                    ? "master-data-sellable-items-gallery"
                                    : "master-data-sellable-items-table"
                            }
                            selectAllLabel={selectAllLabel}
                            leadingControl={
                                !isGallery ? (
                                    <SellableSelectAll
                                        idPrefix="master-data-sellable-items-table"
                                        label={selectAllLabel}
                                        disabled={!canSelectRows}
                                        allSelected={selection.allPageSelected}
                                        someSelected={somePageSelected}
                                        onSelectAll={selection.selectAllPage}
                                        onDeselectAll={
                                            selection.pageSelectedCount ===
                                            selection.selectedCount
                                                ? clearSelection
                                                : selection.clearPage
                                        }
                                    />
                                ) : undefined
                            }
                            actions={
                                hasSelection ? (
                                    <>
                                        {exportButton}
                                        {launchButton}
                                    </>
                                ) : null
                            }
                            resultCount={state.list.total}
                            selectedCount={selection.selectedCount}
                            allSelected={selection.allPageSelected}
                            canSelectRows={canSelectRows}
                            busy={exportPending}
                            onSelectAll={selection.selectAllPage}
                            onClear={clearSelection}
                        />
                    ) : undefined
                }
                tableClassName={isGallery ? poolStyles.gallery : undefined}
                table={
                    isGallery ? (
                        <SellableItemsGallery
                            rows={state.rows}
                            total={state.list.total}
                            hasMore={
                                state.list.hasMore &&
                                !state.list.isPlaceholderData
                            }
                            loadingMore={state.list.loadingMore}
                            onLoadMore={state.list.loadMore}
                            loading={state.list.isFetching}
                            failed={listLoadFailed}
                            error={state.list.error}
                            hasActiveFilters={hasActiveFilters}
                            canSelect={canSelect}
                            selectionDisabled={!canSelectRows}
                            selectedIds={selection.selectedIds}
                            highlightedId={state.previewId ?? undefined}
                            lastFocusedRowId={lastFocusedRowId}
                            onRetry={state.list.refetch}
                            onClearFilters={filters.clearAllFilters}
                            onToggle={selection.toggle}
                            onPreview={(row) =>
                                state.setPreviewId(row.stableId)
                            }
                        />
                    ) : (
                        <ListDataTable
                            id="master-data-sellable-items-list-table"
                            data={state.rows}
                            columns={columns}
                            getRowId={(row) => row.stableId}
                            enableRowSelection={
                                canSelect ? () => canSelectRows : false
                            }
                            rowSelection={selection.rowSelection}
                            onRowSelectionChange={
                                canSelectRows
                                    ? selection.onRowSelectionChange
                                    : undefined
                            }
                            rowLabel={(row) => `${row.name}（${row.stableNo}）`}
                            rowCount={state.list.total}
                            pagination={filters.pagination}
                            onPaginationChange={filters.changePagination}
                            sorting={state.sorting}
                            onSortingChange={state.changeSorting}
                            manualSorting
                            manualPagination
                            loading={state.list.isFetching}
                            highlightedRowId={state.previewId ?? undefined}
                            showToolbarSummary={false}
                            caption="可售商品、销售参考价与供应保障"
                            defaultColumnOrder={[
                                "__selection",
                                "name",
                                "productNo",
                                "price",
                                "bulkPriceGross",
                                "marketPrice",
                                "bulkMinQuantity",
                                "supplierCodes",
                                "supplierCount",
                                "__preview",
                            ]}
                            defaultColumnVisibility={{ productNo: false }}
                            defaultColumnPinning={{
                                left: ["name"],
                                right: [],
                            }}
                            isError={listLoadFailed}
                            error={state.list.error}
                            onRetry={state.list.refetch}
                            retryButtonId="master-data-sellable-items-list-retry"
                            hasActiveFilters={hasActiveFilters}
                            onClearFilters={filters.clearAllFilters}
                            clearFiltersButtonId="master-data-sellable-items-list-empty-clear-filters"
                            emptyCopy={{
                                filterDescription:
                                    masterDataCopy.filterEmptyDescription,
                                emptyTitle: "还没有可销售的 SKU",
                                emptyDescription:
                                    "商品需要已上架、资料有效且存在有效供给，才会出现在这里。",
                            }}
                            onRowPreview={(row) => {
                                lastFocusedRowId.current = row.stableId
                                state.setPreviewId(row.stableId)
                            }}
                        />
                    )
                }
            />
        </PageScaffold>
    )
}

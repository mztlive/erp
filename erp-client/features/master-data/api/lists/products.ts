/** 商品列表查询、筛选选项、SKU 摘要与整组上/下架适配。 */

import { apiPut, getErrorMessage } from "@/lib/api"
import { hasPermission } from "@/lib/permissions"
import type {
    ProductBrandDto,
    ProductCategoryDto,
    ProductDto,
    ProductListingDto,
    SkuDto,
    SkuRevisionDto,
    SupplierDto,
    UnitOfMeasureDto,
} from "@/features/master-data/api/contracts"
import { mapProductRow } from "@/features/master-data/api/list-mappers"
import { asLifecycle } from "@/features/master-data/api/presentation"
import type {
    BatchProductListingItemResult,
    BatchProductListingProgress,
    BatchProductListingResult,
    BatchProductListingSkippedItem,
} from "@/features/master-data/lib/product-batch-listing"
import type {
    MasterDataListItem,
    MasterDataListQuery,
    ProductFilterOptions,
    ProductListSkuSummary,
    ProductListingStatus,
} from "@/features/master-data/types"
import { fetchCompleteList } from "@/lib/collect-pages"
import { fetchAllPages } from "./fetch-all"
import { productListParams } from "./query-params"

/** 读取 fetchAllPages 挂上的响应字段；没有该字段时返回 undefined，不编造。 */
function attachedEmptyReason(value: object): string | null | undefined {
    if (!("empty_reason" in value)) return undefined
    const reason = (value as { empty_reason?: unknown }).empty_reason
    if (typeof reason === "string" || reason === null) return reason
    return undefined
}

export async function listProducts(query: MasterDataListQuery): Promise<{
    rows: MasterDataListItem[]
    emptyReason?: string | null
}> {
    const page = await fetchCompleteList<ProductDto>(
        "/admin/products",
        productListParams(query),
    )
    return {
        rows: page.items.map((product) => mapProductRow(product)),
        emptyReason: page.empty_reason,
    }
}

/** 读取商品筛选使用的授权分类、品牌与供应商选项（含停用）。 */
export async function fetchProductFilterOptions(
    permissions: readonly string[],
): Promise<ProductFilterOptions> {
    const [categories, brands, suppliers] = await Promise.all([
        hasPermission(permissions, "product_category:list")
            ? fetchAllPages<ProductCategoryDto>("/admin/product-categories", {
                  sort_by: "name",
                  sort_dir: "asc",
              })
            : [],
        hasPermission(permissions, "product_brand:list")
            ? fetchAllPages<ProductBrandDto>("/admin/product-brands", {
                  sort_by: "name",
                  sort_dir: "asc",
              })
            : [],
        hasPermission(permissions, "supplier:list")
            ? fetchAllPages<SupplierDto>("/admin/suppliers", {})
            : [],
    ])
    const supplierOptions = suppliers
        .map((supplier) => ({
            value: supplier.id,
            label:
                (supplier.short_name ??
                    supplier.legal_name ??
                    supplier.supplier_no) +
                (supplier.status === "active" ? "" : "（停用）"),
            keywords: [
                supplier.supplier_no,
                supplier.party_no,
                supplier.short_name,
                supplier.legal_name,
            ]
                .filter(Boolean)
                .join(" "),
        }))
        .sort((left, right) => left.label.localeCompare(right.label, "zh-CN"))
    const unavailable: ("categories" | "brands" | "suppliers")[] = []
    if (!hasPermission(permissions, "product_category:list"))
        unavailable.push("categories")
    if (!hasPermission(permissions, "product_brand:list"))
        unavailable.push("brands")
    if (!hasPermission(permissions, "supplier:list"))
        unavailable.push("suppliers")
    const emptyReasons: {
        categories?: string | null
        brands?: string | null
        suppliers?: string | null
    } = {}
    const categoryEmptyReason = attachedEmptyReason(categories)
    const brandEmptyReason = attachedEmptyReason(brands)
    const supplierEmptyReason = attachedEmptyReason(suppliers)
    if (categoryEmptyReason !== undefined)
        emptyReasons.categories = categoryEmptyReason
    if (brandEmptyReason !== undefined) emptyReasons.brands = brandEmptyReason
    if (supplierEmptyReason !== undefined)
        emptyReasons.suppliers = supplierEmptyReason
    return {
        unavailable,
        categories: categories.map((category) => ({
            categoryId: category.id,
            categoryCode: category.category_code,
            categoryName:
                category.name +
                (category.status === "active" ? "" : "（停用）"),
            parentId: category.parent_category_id ?? undefined,
        })),
        brands: brands.map((brand) => ({
            value: brand.id,
            label: brand.name + (brand.status === "active" ? "" : "（停用）"),
            keywords: `${brand.brand_code} ${brand.name}`,
        })),
        suppliers: supplierOptions,
        ...(Object.keys(emptyReasons).length > 0 ? { emptyReasons } : {}),
    }
}

function chunkIds(ids: readonly string[], size = 50): string[][] {
    const chunks: string[][] = []
    for (let index = 0; index < ids.length; index += size) {
        chunks.push(ids.slice(index, index + size))
    }
    return chunks
}

/**
 * 读取商品列表当前页的启用 SKU 与当前一件代发价。
 *
 * 商品列表接口只返回 SKU 数量；这里按稳定商品 ID 补齐 SKU 当前修订，供列表展示
 * 一件代发价范围，并为新增供给 Dialog 提供固定 SKU 身份。
 */
export async function fetchProductListSkus(
    productIds: readonly string[],
    canReadUnits: boolean,
): Promise<readonly ProductListSkuSummary[]> {
    const uniqueProductIds = [...new Set(productIds.filter(Boolean))]
    if (uniqueProductIds.length === 0) return []
    const selectedProductIds = new Set(uniqueProductIds)

    const [skuBatches, units] = await Promise.all([
        Promise.all(
            chunkIds(uniqueProductIds).map((chunk) =>
                fetchAllPages<SkuDto>("/admin/skus", {
                    product_ids: chunk.join(","),
                    status: "active",
                }),
            ),
        ),
        canReadUnits
            ? fetchAllPages<UnitOfMeasureDto>("/admin/unit-of-measures", {})
            : [],
    ])
    const unitById = new Map(units.map((unit) => [unit.id, unit]))
    const selectedSkus = skuBatches
        .flat()
        .filter(
            (sku) =>
                selectedProductIds.has(sku.product_id) &&
                asLifecycle(sku.status) === "ENABLED",
        )
    const revisionIds = [
        ...new Set(
            selectedSkus
                .map((sku) => sku.current_revision_id)
                .filter((id): id is string => Boolean(id)),
        ),
    ]
    const revisionBatches = await Promise.all(
        chunkIds(revisionIds).map((chunk) =>
            fetchAllPages<SkuRevisionDto>("/admin/sku-revisions", {
                ids: chunk.join(","),
            }),
        ),
    )
    const revisionById = new Map(
        revisionBatches.flat().map((revision) => [revision.id, revision]),
    )

    return selectedSkus.map((sku) => {
        const revision = sku.current_revision_id
            ? revisionById.get(sku.current_revision_id)
            : undefined
        const unit = unitById.get(sku.base_unit_id)
        return {
            productId: sku.product_id,
            skuId: sku.id,
            skuNo: sku.sku_no,
            skuName: revision?.name ?? sku.sku_no,
            specification:
                revision?.specification ??
                sku.specification_signature ??
                "默认规格",
            baseUnit: unit?.name ?? "—",
            salesVisiblePriceGross:
                revision?.sales_visible_price_gross ?? undefined,
            bulkPriceGross: revision?.bulk_price_gross ?? undefined,
            bulkMinQuantity: revision?.bulk_min_quantity ?? undefined,
            marketPrice: revision?.market_price ?? undefined,
        }
    })
}

/** 整组切换 SPU 下全部当前启用 SKU 的上架状态。 */
export async function updateProductListingStatus(
    productId: string,
    listingStatus: Exclude<ProductListingStatus, "PARTIALLY_LISTED">,
): Promise<ProductListingDto> {
    return apiPut<ProductListingDto>(
        `/admin/products/${encodeURIComponent(productId)}/listing-status`,
        {
            listing_status: listingStatus === "LISTED" ? "listed" : "unlisted",
        },
    )
}

const BATCH_PRODUCT_LISTING_CONCURRENCY = 4

export type BatchUpdateProductListingInput = Readonly<{
    items: readonly MasterDataListItem[]
    skipped?: readonly BatchProductListingSkippedItem[]
    listingStatus: Exclude<ProductListingStatus, "PARTIALLY_LISTED">
    onProgress?: (progress: BatchProductListingProgress) => void
}>

/**
 * 批量整组上/下架商品。
 *
 * 当前通过受控并发逐项调用既有单条上架接口，汇总为统一分项结果；
 * 后续后端提供原生批量接口后，仅需替换本函数内部请求实现。
 */
export async function batchUpdateProductListingStatus({
    items,
    skipped = [],
    listingStatus,
    onProgress,
}: BatchUpdateProductListingInput): Promise<BatchProductListingResult> {
    const total = items.length
    const outcomes = Array.from<BatchProductListingItemResult | undefined>({
        length: total,
    })
    let cursor = 0
    let completed = 0

    const runWorker = async () => {
        while (cursor < total) {
            const index = cursor
            cursor += 1
            const item = items[index]
            if (!item) continue
            try {
                const updated = await updateProductListingStatus(
                    item.stableId,
                    listingStatus,
                )
                outcomes[index] = {
                    productId: item.stableId,
                    productNo: item.stableNo,
                    productName: item.name,
                    status: "succeeded",
                    listedSkuCount: updated.listed_sku_count,
                    skuCount: updated.sku_count,
                }
            } catch (error) {
                outcomes[index] = {
                    productId: item.stableId,
                    productNo: item.stableNo,
                    productName: item.name,
                    status: "failed",
                    reason: getErrorMessage(
                        error,
                        "上架状态更新失败，请刷新后重试。",
                    ),
                }
            } finally {
                completed += 1
                onProgress?.({ completed, total })
            }
        }
    }

    const workerCount = Math.min(BATCH_PRODUCT_LISTING_CONCURRENCY, total)
    await Promise.all(Array.from({ length: workerCount }, () => runWorker()))

    const succeeded: BatchProductListingItemResult[] = []
    const failed: BatchProductListingItemResult[] = []
    for (const outcome of outcomes) {
        if (!outcome) continue
        if (outcome.status === "succeeded") succeeded.push(outcome)
        else if (outcome.status === "failed") failed.push(outcome)
    }

    return {
        succeeded,
        skipped: skipped.map(({ product, reason }) => ({
            productId: product.stableId,
            productNo: product.stableNo,
            productName: product.name,
            status: "skipped" as const,
            reason,
        })),
        failed,
    }
}

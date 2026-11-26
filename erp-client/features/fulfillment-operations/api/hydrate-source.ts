import { getErrorMessage } from "@/lib/api/errors"
/**
 * 履约作业面补全来源单号、往来方和品名。
 * 列表投影只有对象 id；这里按销售单 / 采购单 / 仓库再取一层可读字段。
 */

import { apiGet } from "@/lib/api"
import { displayName } from "@/lib/display-name"
import { hasPermission } from "@/lib/permissions"
import { displayText } from "@/features/fulfillment-operations/lib/readable-label"
import type {
    FulfillmentOperation,
    FulfillmentSourceLine,
} from "@/features/fulfillment-operations/types"

type SalesOrderLineSnapshot = Readonly<{
    id?: string
    sales_order_line_id?: string
    item_name_snapshot?: string
    sku_id?: string | null
    unit_snapshot?: string | null
    unit_name?: string | null
    base_unit_code?: string | null
}>

type SalesOrderDisplay = Readonly<{
    id: string
    customer_id?: string
    order_no?: string
    current_revision_id?: string | null
    working_copy?: {
        customer_name?: string
        lines?: SalesOrderLineSnapshot[]
    } | null
    submissions?: Array<{
        customer_name?: string
        lines?: SalesOrderLineSnapshot[]
    }>
    revisions?: Array<{
        id?: string
        customer_name?: string
        lines?: Array<{ item_name?: string; unit?: string | null }>
        commercial_lines?: SalesOrderLineSnapshot[]
    }>
}>

type PurchaseOrderLineSnapshot = Readonly<{
    line_id?: string
    product_name?: string | null
    sku_id?: string | null
    base_unit_code?: string | null
    sales_order_line_id?: string | null
    procurement_confirmation_line_id?: string | null
}>

type PurchaseOrderDisplay = Readonly<{
    id: string
    purchase_no?: string
    sales_order_id?: string
    sales_order_no?: string
    supplier_id?: string
    supplier_name?: string
    lines?: PurchaseOrderLineSnapshot[]
}>

type WarehouseDisplay = Readonly<{
    id: string
    warehouse_code?: string
}>

function firstText(
    ...values: Array<string | null | undefined>
): string | undefined {
    for (const value of values) {
        const shown = displayText(value)
        if (shown) return shown
    }
    return undefined
}

function firstName(
    objectIds: Array<string | null | undefined>,
    ...values: Array<string | null | undefined>
): string | undefined {
    for (const value of values) {
        const name = displayName(value, ...objectIds)
        if (name && name !== "—") return name
    }
    return undefined
}

/** 头与行沿用同一版本；提交和版本历史均按最新在前返回。 */
function salesSnapshot(detail: SalesOrderDisplay):
    | {
          customer_name?: string
          lines?: SalesOrderLineSnapshot[]
      }
    | undefined {
    if (detail.current_revision_id) {
        const revision = detail.revisions?.find(
            (candidate) => candidate.id === detail.current_revision_id,
        )
        return revision
            ? {
                  customer_name: revision.customer_name,
                  lines: revision.commercial_lines,
              }
            : undefined
    }
    return detail.working_copy?.lines?.length
        ? detail.working_copy
        : detail.submissions?.[0]
}

function salesLineName(detail: SalesOrderDisplay, salesOrderLineId: string) {
    const lines = salesSnapshot(detail)?.lines ?? []
    const line = lines.find(
        (candidate) =>
            candidate.sales_order_line_id === salesOrderLineId ||
            candidate.id === salesOrderLineId,
    )
    return {
        itemName: firstName(
            [line?.id, line?.sales_order_line_id],
            line?.item_name_snapshot,
        ),
        unitCode: firstText(line?.unit_snapshot, line?.base_unit_code),
        unitName: firstText(line?.unit_name),
        skuId: line?.sku_id ?? undefined,
    }
}

function purchaseLineName(
    detail: PurchaseOrderDisplay,
    line: FulfillmentSourceLine,
) {
    const match = (detail.lines ?? []).find(
        (candidate) =>
            (line.purchaseRevisionLineId &&
                candidate.line_id === line.purchaseRevisionLineId) ||
            (line.salesOrderLineId &&
                (candidate.sales_order_line_id === line.salesOrderLineId ||
                    candidate.procurement_confirmation_line_id ===
                        line.salesOrderLineId)),
    )
    return {
        itemName: firstName(
            [match?.line_id, match?.sales_order_line_id],
            match?.product_name,
        ),
        unitCode: firstText(match?.base_unit_code),
        skuId: match?.sku_id ?? undefined,
    }
}

async function loadSalesOrder(
    salesOrderId: string,
): Promise<SalesOrderDisplay | null> {
    return await apiGet<SalesOrderDisplay>(
        `/admin/sales-orders/${encodeURIComponent(salesOrderId)}`,
    )
}

async function loadPurchaseOrder(
    purchaseOrderId: string,
): Promise<PurchaseOrderDisplay | null> {
    return await apiGet<PurchaseOrderDisplay>(
        `/admin/purchase-orders/${encodeURIComponent(purchaseOrderId)}`,
    )
}

async function loadWarehouse(warehouseId: string): Promise<string | undefined> {
    const warehouse = await apiGet<WarehouseDisplay>(
        `/admin/warehouses/${encodeURIComponent(warehouseId)}`,
    )
    return displayText(warehouse.warehouse_code, warehouse.id) || undefined
}

/**
 * 用关联单据补全作业面展示字段。补全失败时清空 id 占位，不把内部主键上屏。
 */
export async function enrichOperationDisplay(
    operation: FulfillmentOperation,
    sourcePermissions?: readonly string[],
): Promise<FulfillmentOperation> {
    const loadWarnings: string[] = []
    const optional = async <T>(
        request: Promise<T>,
        label: string,
    ): Promise<T | null> => {
        try {
            return await request
        } catch (error) {
            loadWarnings.push(`${label}读取失败：${getErrorMessage(error)}`)
            return null
        }
    }
    const salesOrderId = operation.source.salesOrderId.trim()
    const purchaseOrderId = operation.source.purchaseOrderId?.trim() ?? ""
    const warehouseId = operation.source.warehouseId?.trim() ?? ""
    const canReadSales =
        !sourcePermissions ||
        hasPermission(sourcePermissions, "sales_order:detail")
    const canReadPurchase =
        !sourcePermissions ||
        hasPermission(sourcePermissions, "purchase_order:detail")

    const [initialSalesOrder, purchaseOrder, warehouseLabel] =
        await Promise.all([
            salesOrderId && canReadSales
                ? optional(loadSalesOrder(salesOrderId), "销售单资料")
                : Promise.resolve(null),
            purchaseOrderId && canReadPurchase
                ? optional(loadPurchaseOrder(purchaseOrderId), "采购单资料")
                : Promise.resolve(null),
            warehouseId && !sourcePermissions
                ? optional(loadWarehouse(warehouseId), "仓库资料")
                : Promise.resolve(undefined),
        ])
    const linkedSalesOrderId =
        salesOrderId || purchaseOrder?.sales_order_id?.trim() || ""
    const salesOrder =
        initialSalesOrder ??
        (!salesOrderId && linkedSalesOrderId && canReadSales
            ? await optional(loadSalesOrder(linkedSalesOrderId), "销售单资料")
            : null)

    const salesOrderNo = firstText(
        displayText(salesOrder?.order_no, linkedSalesOrderId),
        displayText(purchaseOrder?.sales_order_no, linkedSalesOrderId),
        displayText(operation.source.salesOrderNo, linkedSalesOrderId),
    )
    const customerLabel = firstName(
        [salesOrder?.customer_id],
        salesOrder ? salesSnapshot(salesOrder)?.customer_name : undefined,
        operation.source.customerLabel,
    )
    const purchaseNo = firstText(
        displayText(purchaseOrder?.purchase_no, purchaseOrderId),
        displayText(operation.source.purchaseNo, purchaseOrderId),
    )
    const supplierLabel = firstName(
        [purchaseOrder?.supplier_id],
        purchaseOrder?.supplier_name,
        operation.source.supplierLabel,
    )
    const lines = operation.lines.map((line) => {
        const fromPurchase = purchaseOrder
            ? purchaseLineName(purchaseOrder, line)
            : undefined
        const fromSales = salesOrder
            ? salesLineName(salesOrder, line.salesOrderLineId)
            : undefined
        const unitCode =
            firstText(
                line.unitCode,
                fromPurchase?.unitCode,
                fromSales?.unitCode,
            ) ?? ""
        return {
            ...line,
            itemName:
                firstName(
                    [
                        line.lineId,
                        line.salesOrderLineId,
                        line.purchaseRevisionLineId,
                    ],
                    line.itemName,
                    fromPurchase?.itemName,
                    fromSales?.itemName,
                ) ?? "",
            skuId: line.skuId ?? fromPurchase?.skuId ?? fromSales?.skuId,
            unitCode,
            unitName:
                line.unitName ??
                (unitCode === fromSales?.unitCode
                    ? fromSales.unitName
                    : undefined),
        }
    })

    const nextWarehouseLabel = firstText(
        displayText(operation.source.warehouseLabel, warehouseId),
        warehouseLabel,
    )

    return {
        ...operation,
        loadWarnings: loadWarnings.sort(),
        source: {
            ...operation.source,
            salesOrderId: linkedSalesOrderId || operation.source.salesOrderId,
            salesOrderNo: salesOrderNo ?? "",
            customerLabel: customerLabel ?? "",
            purchaseNo,
            supplierLabel,
            warehouseLabel: nextWarehouseLabel,
        },
        lines,
        draft:
            operation.draft.type === "RECEIPT" ||
            operation.draft.type === "WAREHOUSE_SHIP"
                ? {
                      ...operation.draft,
                      warehouseLabel:
                          nextWarehouseLabel ?? operation.draft.warehouseLabel,
                  }
                : operation.draft,
    }
}

/**
 * 流程: [flow-15] 履约异常与售后退货全链路闭环（补发、直退供应商、退公司仓与公司仓退供应商、作废、工作台与权限）
 * 文档: docs/erp-phase-1.md §6.2 / §6.3 / §6.5.3 / §6.5.4 + 履约异常 / 售后退货统一闭环契约
 * 账号: admin / xiaoshou / lisiyong / caigou / caigoushenpi / cangchu / caiwu / fukuan
 *
 * 覆盖核心闭环:
 * 1. 短少补发闭环 + 作废恢复可验收资格 + /sales/returns 工作台与 RBAC:
 *    - 建销售单 → 供应商直发 → 登记短少异常单（全量）→ 可验收量归零 → 作废 → 验收资格与任务恢复 + 审计落盘；
 *    - 登记短少补发（1 件）→ `/sales/orders?summary=exception` 命中 → `/sales/returns?tab=sales&q=` 富化字段与权限验证
 *      （采购可读本人采购关联售后单且可补发；出纳只读无写按钮且写接口全 403；仓储经采购范围可见但 `can_view_sales_order=false` 且不收到直发补发待办）；
 *    - 采购处理 `SALES_RETURN_RESHIP_EXECUTION` 待办执行补发 → 幂等重放不重复出货 → 自动结案 → 采购 `change_bounds`
 *      不重复计入补发数量 → `erp-audit` 审计记录完整 → 销售对原批次余量 + 补发批次正向验收，交付进度完成。
 * 2. 验收后退货 → 直退供应商标准链（含部分客户退款关联售后单、销售改单、退货款交接与采购改单自动双结案）:
 *    - 供应商直发 2 件 → 全量客户验收 → 客户回款入账 + 供应商付款入账；
 *    - 销售建售后退货单（弹窗默认「退货」+ 选「直退供应商」1 件）→ 采购办理 `PURCHASE_DIRECT_RETURN` 待办确认供应商收货
 *      → 原子生成 `PurchaseReturnOrder`（`direct_to_supplier` / `returned`）、售后单转 `pending_finance`、写入 `received_quantity`、
 *      采购 `change_bounds.fulfilled_quantity` 扣减（2 → 1）；
 *    - 验证直退单禁止手动 `/complete` 与 `/void`，直发采购单退货页签隐藏「新建公司仓退供应商单」，`/sales/returns?tab=purchase&q=` 深链命中；
 *    - 出纳发起部分客户退款（1288.00）并关联 `sales_return_case_id` → 销售领导 → 财务总监审批过账；
 *    - 销售变更单减量（2 → 1）生效 → 采购「确认款项处理方式」交接财务 → 出纳办理 `PURCHASE_RETURN_REFUND` 待办提交供应商部分退款
 *      → 采购 → 财务总监审批过账 → 采购变更单减量（2 → 1）经仓储与财务审批生效 → 自动同步结案 `PurchaseReturnOrder` 与 `SalesReturnCase`。
 * 3. 退公司仓 + 公司仓退供应商（含仓储质检入库、库存流水、采购退货作废与出库、`change_bounds` 与人工结案守卫）:
 *    - 采购入仓（BJ-TZ-01）+ 仓发 2 件 → 客户验收 2 件；
 *    - 销售建退公司仓售后单（1 件）→ 仓储办理 `SALES_RETURN_WAREHOUSE_INSPECTION` 待办质检合格入库
 *      → 核验 `SALES_RETURN_IN` 库存流水与可用库存增加 + 审计记录；
 *    - 采购建公司仓退供应商单 #1 → 作废（关闭 `PURCHASE_RETURN_OUTBOUND` 待办、恢复可退额度、审计记录）；
 *    - 采购重建公司仓退供应商单 #2 → 仓储办理 `PURCHASE_RETURN_OUTBOUND` 待办出库
 *      → 核验 `PURCHASE_RETURN_OUT` 库存流水、可用库存回落、采购 `change_bounds.fulfilled_quantity` 扣减（2 → 1）；
 *    - 采购确认完成采购退货单 #2 → 核验售后单在无销售改单/退款前被服务端守卫阻断手动结案 → 销售改单生效后人工结案 + 全链审计落盘。
 */
import { randomUUID } from "node:crypto"
import { basename } from "node:path"
import { fileURLToPath } from "node:url"

import { toAutomationIdSegment } from "../../erp-client/lib/automation-id"
import { test, expect, type Browser, type Page } from "../helpers/test"
import { API_BASE, apiGet, apiToken } from "../helpers/api"
import {
    analyticsCommand,
    analyticsDate,
    uploadAnalyticsEvidence,
} from "../helpers/financial-analytics"
import {
    fillFirstDeliveryParcel,
    openFulfillmentTaskForSource,
} from "../helpers/fulfillment"
import { ensureWarehouseSalesSourceAccess } from "../helpers/inventory"
import { openLoggedInWorkspace, type LoggedInSession } from "../helpers/login"
import { payOnlySupplierTask } from "../helpers/payments"
import { ensureDefaultProcurementOwner } from "../helpers/procurement"
import {
    expectReceiptPreview,
    registerCustomerReceiptForOrder,
    submitCustomerRefundRequest,
} from "../helpers/receipts"
import { confirmSupplyAllocation, expandSourcingEditor } from "../helpers/sourcing"
import {
    UI_TIMEOUT,
    approveCurrentDocument,
    chooseOption,
    openFulfillmentWorkspaceForm,
    openWorkspaceTask,
    openWorkspaceTaskRow,
    optionalStepVisible,
    selectWorkspaceFamily,
    selectWorkspaceScope,
    workspaceTaskId,
} from "../helpers/ui"
import { workPage } from "../helpers/workspace-page"

test.describe.configure({ mode: "default" })

const FLOW_TIMEOUT = 15 * 60 * 1000
const VISIBLE = { timeout: UI_TIMEOUT }
const SKU_NO = "TEA-SF-LJ-250"
const SKU_NAME = "狮峰明前龙井礼盒"
const WAREHOUSE_CODE = "BJ-TZ-01"
const DIRECT_OPTION = /杭州狮峰茶叶有限公司.* · 代发直发/
const WAREHOUSE_OPTION = /杭州狮峰茶叶有限公司.*入仓/
const ACCEPTANCE_EVIDENCE_PATH = fileURLToPath(
    new URL("../fixtures/sample-contract.pdf", import.meta.url),
)
const SALES_QTY = "2"
const UNIT_PRICE = "1288.00"
const TOTAL_AMOUNT = "2576.00"
const HALF_AMOUNT = "1288.00"

type LoginName =
    | "admin"
    | "xiaoshou"
    | "lisiyong"
    | "caigou"
    | "caigoushenpi"
    | "cangchu"
    | "caiwu"
    | "fukuan"

type ApiEnvelope<T> = {
    success?: boolean
    errorMessage?: string
    data?: T
}

type CreatedPhysicalOrder = {
    salesOrderId: string
    salesOrderNo: string
    salesOrderLineId: string
    customerId: string
    customerName: string
    skuId: string
    skuName: string
}

type SourcedPurchase = {
    purchaseOrderId: string
    purchaseNo: string
}

type SalesReturnCaseDto = {
    id: string
    return_no: string
    sales_order_id: string
    sales_order_no?: string | null
    customer_name?: string | null
    case_type: string
    resolution_mode: string
    return_route: string
    status: string
    version: number
    lines: Array<{
        id: string
        sales_order_line_id: string
        product_name?: string | null
        specification?: string | null
        unit?: string | null
        requested_quantity: string
        received_quantity?: string | null
        restockable_quantity?: string | null
        reshipped_quantity: string
        remaining_reship_quantity: string
    }>
}

type PurchaseReturnOrderDto = {
    id: string
    purchase_return_no: string
    purchase_order_id: string
    purchase_order_no?: string | null
    supplier_name?: string | null
    sales_return_case_id?: string | null
    sales_return_no?: string | null
    return_mode: string
    status: string
    version: number
    lines: Array<{
        id: string
        purchase_order_revision_line_id: string
        return_quantity: string
        warehouse_id?: string | null
    }>
}

type DeliveryOptionsDto = {
    lines: Array<{
        sales_order_line_id: string
        quantity_bound?: {
            base_quantity: string
            sales_quantity: string
            fulfilled_quantity: string
            min_quantity: string
            max_quantity: string
        } | null
    }>
}

type AcceptanceEligibilityDto = {
    sales_lines: Array<{
        sales_order_line_id: string
        fulfillment_facts: Array<{
            fulfillment_line_id: string
            eligible_quantity: string
            returnable_quantity?: string | null
        }>
    }>
}

type AuditLogRow = {
    id: string
    action: string
    resource_type: string
    resource_id?: string | null
    success: boolean
}

type WorkItemRow = {
    id: string
    work_item_type: string
    business_object_id: string
    status: string
    impact_summary?: string | null
    route_context?: {
        sales_return_case_id?: string | null
        purchase_return_order_id?: string | null
    } | null
}

function escapeRe(value: string): string {
    return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
}

async function rawApiCall<T>(
    token: string,
    method: "GET" | "POST" | "PUT",
    path: string,
    body?: unknown,
): Promise<{ status: number; ok: boolean; envelope: ApiEnvelope<T>; raw: string }> {
    const response = await fetch(`${API_BASE}${path}`, {
        method,
        headers: {
            Authorization: `Bearer ${token}`,
            ...(body !== undefined ? { "Content-Type": "application/json" } : {}),
        },
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal: AbortSignal.timeout(30_000),
    })
    const raw = await response.text()
    let envelope: ApiEnvelope<T> = {}
    try {
        envelope = raw ? (JSON.parse(raw) as ApiEnvelope<T>) : {}
    } catch {
        // 非 JSON 错误体保留原文供断言诊断
    }
    return { status: response.status, ok: response.ok && envelope.success !== false, envelope, raw }
}

async function apiPostOk<T>(token: string, path: string, body: unknown): Promise<T> {
    const res = await rawApiCall<T>(token, "POST", path, body)
    expect(res.ok, `POST ${path} 失败 (HTTP ${res.status}): ${res.envelope.errorMessage ?? res.raw}`).toBe(true)
    return res.envelope.data as T
}

async function expectAuditLogged(
    adminToken: string,
    action: string,
    resourceId: string,
): Promise<void> {
    await expect
        .poll(
            async () => {
                const page = await apiGet<{ items: AuditLogRow[] }>(adminToken, "/admin/audit-logs", {
                    action,
                    success: "true",
                    page: 1,
                    page_size: 100,
                })
                return page.items.some((row) => row.resource_id === resourceId && row.success)
            },
            { timeout: UI_TIMEOUT, message: `应存在成功业务审计 ${action} (${resourceId})` },
        )
        .toBe(true)
}

async function readPoFulfilledQuantity(
    procurementToken: string,
    purchaseOrderId: string,
    salesOrderLineId: string,
): Promise<number> {
    const opts = await apiGet<DeliveryOptionsDto>(
        procurementToken,
        `/admin/purchase-orders/${purchaseOrderId}/delivery-options`,
    )
    const line = opts.lines.find((entry) => entry.sales_order_line_id === salesOrderLineId)
    expect(line?.quantity_bound, `采购单 ${purchaseOrderId} 应返回 quantity_bound`).toBeTruthy()
    return Number(line!.quantity_bound!.fulfilled_quantity)
}

async function readTotalEligibleQuantity(
    salesToken: string,
    salesOrderId: string,
): Promise<number> {
    const ws = await apiGet<AcceptanceEligibilityDto>(
        salesToken,
        "/admin/customer-acceptances/eligible",
        { sales_order_id: salesOrderId },
    )
    return ws.sales_lines.reduce(
        (sum, line) =>
            sum +
            line.fulfillment_facts.reduce(
                (inner, fact) => inner + Number(fact.eligible_quantity || "0"),
                0,
            ),
        0,
    )
}

async function findStockBalance(
    warehouseToken: string,
    warehouseId: string,
    skuId: string,
): Promise<{ onHand: number; available: number }> {
    const page = await apiGet<{
        items: Array<{
            warehouse_id: string
            sku_id: string
            on_hand_quantity: string
            available_quantity: string
        }>
    }>(warehouseToken, "/admin/stock-balances", {
        warehouse_id: warehouseId,
        sku_id: skuId,
        page: 1,
        page_size: 20,
    })
    const row = page.items.find((item) => item.warehouse_id === warehouseId && item.sku_id === skuId)
    return {
        onHand: Number(row?.on_hand_quantity ?? "0"),
        available: Number(row?.available_quantity ?? "0"),
    }
}

async function confirmFormalAlert(
    page: Page,
    title: string | RegExp,
    confirmName: string | RegExp,
): Promise<void> {
    const dialog = workPage(page).getByRole("alertdialog", { name: title })
    await expect(dialog).toBeVisible(VISIBLE)
    await dialog.getByRole("button", { name: confirmName }).click()
    await expect(dialog).toBeHidden(VISIBLE)
}

/**
 * 通过正式 API 建立独立隔离的实物销售单（含收货地址分配），并由采购完成销售单审批生效。
 */
async function createEffectivePhysicalOrder(
    browser: Browser,
    stamp: string,
    label: string,
): Promise<CreatedPhysicalOrder> {
    const adminToken = await apiToken("admin")
    const salesToken = await apiToken("xiaoshou")

    const [companies, admins, pool] = await Promise.all([
        apiGet<{ items: Array<{ id: string; party_no: string; legal_name: string }> }>(
            adminToken,
            "/admin/companies",
            { status: "active", page_size: 100 },
        ),
        apiGet<Array<{ id: string; account: string }>>(adminToken, "/admin/admins"),
        apiGet<{
            items: Array<{
                sku_id: string
                sku_revision_id: string
                sku_no: string
                name: string
                base_unit_code: string
                base_unit_name?: string
                sales_visible_price_gross?: string
                bulk_price_gross?: string
            }>
        }>(salesToken, "/admin/sellable-skus", { q: SKU_NO, page_size: 50 }),
    ])
    const company =
        companies.items.find((item) => item.party_no === "FSY" || item.legal_name === "北京福尚云科技有限公司") ??
        companies.items[0]
    expect(company, "应存在可用我方公司主体").toBeTruthy()
    const sales = admins.find((item) => item.account === "xiaoshou")
    expect(sales, "应存在销售账号 xiaoshou").toBeTruthy()
    const sku = pool.items.find((item) => item.sku_no === SKU_NO)
    expect(sku, `应存在可售实物 SKU ${SKU_NO}`).toBeTruthy()

    const customerName = `E2E售后闭环客户-${label}-${stamp}`
    const customer = await analyticsCommand<{ customer_id: string }>(
        salesToken,
        "/admin/customer-profiles",
        {
            idempotency_key: `f15-cust-${label}-${stamp}`,
            legal_name: customerName,
            unified_credit_code: null,
            default_payment_term_id: "POSTPAY_NET15",
            effective_from: analyticsDate(),
            change_reason: `E2E flow-15 ${label}`,
        },
    )
    const evidenceId = await uploadAnalyticsEvidence(salesToken)
    const supplyPrice = sku!.bulk_price_gross ?? sku!.sales_visible_price_gross ?? "650.00"
    const created = await analyticsCommand<{
        id: string
        order_no: string
        lines: Array<{ id: string }>
    }>(salesToken, "/admin/sales-orders", {
        order_no: `XS-F15-${label}-${stamp}`,
        business_type: "GOODS_SERVICE",
        contract_id: null,
        customer_id: customer.customer_id,
        idempotency_key: `f15-so-${label}-${stamp}`,
        intent: "SUBMIT",
        evidence_file_asset_ids: [evidenceId],
        draft: {
            editor_user_id: sales!.id,
            requested_contract_revision_id: null,
            no_contract_terms: {
                settlement_party_id: company!.id,
                payment_term_code: "POSTPAY_NET15",
                payment_term_name: "货到 15 天",
                invoice_type: "增值税专用发票",
                tax_point: "0.13",
            },
            lines: [
                {
                    line_no: 1,
                    line_type: "GOODS_SERVICE",
                    sales_tax_rate: "0.13",
                    item_name_snapshot: sku!.name || SKU_NAME,
                    spec_snapshot: "250g",
                    unit_snapshot: sku!.base_unit_name || "盒",
                    goods: {
                        sku_id: sku!.sku_id,
                        sku_revision_id: sku!.sku_revision_id,
                        welfare_scenario: "ANNUAL_GIFT_BAG",
                        fulfillment_due_at: Math.floor(Date.now() / 1000) + 21 * 86400,
                        quantity: SALES_QTY,
                        base_unit_code: sku!.base_unit_code,
                        unit_price_gross: UNIT_PRICE,
                        procurement_supply_price_gross: supplyPrice,
                        procurement_price_basis: "BULK",
                        pricing_mode: "MANUAL",
                        delivery_allocations: [
                            {
                                recipient: "李测",
                                phone: "13800138015",
                                region_code: "110105",
                                address: "朝阳区售后闭环路 15 号",
                                quantity: SALES_QTY,
                            },
                        ],
                    },
                },
            ],
        },
    })

    const proc = await openLoggedInWorkspace(browser, "caigou")
    await openWorkspaceTask(proc.page, "销售单审批", created.order_no, "approval")
    await approveCurrentDocument(proc.page)
    const effective = await apiGet<{
        id: string
        order_no: string
        commercial_status: string
        lines: Array<{ id: string }>
    }>(salesToken, `/admin/sales-orders/${created.id}`)
    expect(effective.commercial_status).toBe("EFFECTIVE")
    expect(effective.lines).toHaveLength(1)

    return {
        salesOrderId: effective.id,
        salesOrderNo: effective.order_no,
        salesOrderLineId: effective.lines[0]!.id,
        customerId: customer.customer_id,
        customerName,
        skuId: sku!.sku_id,
        skuName: sku!.name || SKU_NAME,
    }
}

/** 供给分配（直发或入仓）并完成采购部门内部审批，返回生效采购单。 */
async function sourceAndApprovePurchaseOrder(
    browser: Browser,
    order: CreatedPhysicalOrder,
    mode: "direct" | "warehouse",
): Promise<SourcedPurchase> {
    const proc = await openLoggedInWorkspace(browser, "caigou")
    await openWorkspaceTask(proc.page, "采购供给分配", order.salesOrderNo, "procurement")
    await expect(workPage(proc.page).getByRole("heading", { name: "供给分配" })).toBeVisible(VISIBLE)
    await expandSourcingEditor(proc.page)
    const sourcingOption = workPage(proc.page)
        .locator('[id^="procurement-orders-create-row-"][id$="-sourcing-option"]')
        .first()
    await expect(sourcingOption).toBeVisible(VISIBLE)
    if (mode === "direct") {
        await chooseOption(proc.page, sourcingOption, DIRECT_OPTION, "代发直发")
    } else {
        await chooseOption(proc.page, sourcingOption, WAREHOUSE_OPTION, "入仓")
        const whInput = workPage(proc.page)
            .locator('[id^="procurement-orders-create-row-"][id$="-warehouse"]')
            .first()
        await expect(whInput).toBeVisible(VISIBLE)
        await chooseOption(proc.page, whInput, new RegExp(WAREHOUSE_CODE), WAREHOUSE_CODE)
    }
    await workPage(proc.page).locator("#sourcing-product-adjust-done").click()
    await workPage(proc.page).locator("#procurement-orders-create-preview").click()
    await expect(
        workPage(proc.page).getByRole("dialog", { name: "预览供给分配", exact: true }),
    ).toBeVisible(VISIBLE)
    const allocation = await confirmSupplyAllocation(proc.page)
    expect(allocation.orders).toHaveLength(1)
    const po = allocation.orders[0]!

    const approver = await openLoggedInWorkspace(browser, "caigoushenpi")
    await openWorkspaceTask(approver.page, "采购单审批", po.purchase_no, "approval")
    await approveCurrentDocument(approver.page)

    const procToken = await apiToken("caigou")
    await expect
        .poll(
            async () =>
                (await apiGet<{ status: string }>(procToken, `/admin/purchase-orders/${po.purchase_order_id}`))
                    .status,
            VISIBLE,
        )
        .toBe("EFFECTIVE")

    return { purchaseOrderId: po.purchase_order_id, purchaseNo: po.purchase_no }
}

/** 采购执行供应商直发过账。 */
async function postSupplierDirectDelivery(
    browser: Browser,
    order: CreatedPhysicalOrder,
    po: SourcedPurchase,
    trackingNo: string,
): Promise<void> {
    const proc = await openLoggedInWorkspace(browser, "caigou")
    await openFulfillmentTaskForSource(proc.page, {
        salesOrderId: order.salesOrderId,
        purchaseOrderId: po.purchaseOrderId,
        operation: "SUPPLIER_DIRECT",
    })
    const dialog = await openFulfillmentWorkspaceForm(proc.page)
    await fillFirstDeliveryParcel(proc.page, trackingNo, "顺丰速运")
    const shipped = proc.page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            /^\/admin\/deliveries\/[^/]+\/post$/.test(new URL(response.url()).pathname),
        { timeout: UI_TIMEOUT },
    )
    await dialog.locator("#fulfillment-operations-work-surface-confirm").click()
    const response = await shipped
    expect(response.ok(), await response.text()).toBe(true)
    await expect(dialog).toBeHidden(VISIBLE)
}

/** 仓储执行采购入库与公司仓发货。 */
async function postWarehouseInboundAndShip(
    browser: Browser,
    order: CreatedPhysicalOrder,
    po: SourcedPurchase,
    trackingNo: string,
): Promise<void> {
    const wh = await openLoggedInWorkspace(browser, "cangchu")
    await openFulfillmentTaskForSource(wh.page, {
        salesOrderId: order.salesOrderId,
        purchaseOrderId: po.purchaseOrderId,
        operation: "RECEIPT",
    })
    const receiptForm = await openFulfillmentWorkspaceForm(wh.page)
    const confirmReceiptBtn = receiptForm.locator("#fulfillment-operations-work-surface-confirm")
    await expect(confirmReceiptBtn).toBeEnabled(VISIBLE)
    const receiptPosted = wh.page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            /^\/admin\/purchase-receipts\/[^/]+\/post$/.test(new URL(response.url()).pathname),
        { timeout: 60_000 },
    )
    await confirmReceiptBtn.click({ position: { x: 24, y: 14 } })
    const confirmAlert = workPage(wh.page).getByRole("alertdialog", { name: "确认入库？" })
    if (await optionalStepVisible(confirmAlert, receiptPosted)) {
        await confirmAlert.getByRole("button", { name: "确认入库" }).click()
        await expect(confirmAlert).toBeHidden(VISIBLE)
    }
    const receiptResp = await receiptPosted
    expect(receiptResp.ok(), await receiptResp.text()).toBe(true)

    await openFulfillmentTaskForSource(wh.page, {
        salesOrderId: order.salesOrderId,
        operation: "WAREHOUSE_SHIP",
    })
    const shipDialog = await openFulfillmentWorkspaceForm(wh.page)
    await fillFirstDeliveryParcel(wh.page, trackingNo, "顺丰速运")
    const shipped = wh.page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            /^\/admin\/deliveries\/[^/]+\/post$/.test(new URL(response.url()).pathname),
        { timeout: 60_000 },
    )
    await shipDialog
        .locator("#fulfillment-operations-work-surface-confirm")
        .click({ position: { x: 24, y: 14 } })
    const shippedResp = await shipped
    expect(shippedResp.ok(), await shippedResp.text()).toBe(true)
}

/** 销售在待办完成客户正向验收（覆盖当前所有待验收批次）。 */
async function registerFullCustomerAcceptance(
    browser: Browser,
    salesOrderNo: string,
): Promise<void> {
    const sales = await openLoggedInWorkspace(browser, "xiaoshou")
    await openWorkspaceTask(sales.page, "客户验收登记", salesOrderNo, "fulfillment")
    const taskRegion = workPage(sales.page).getByRole("region", { name: "当前工作台任务" })
    const fileInput = taskRegion.locator('input[type="file"]').first()
    await expect(fileInput).toBeEnabled(VISIBLE)
    await fileInput.setInputFiles(ACCEPTANCE_EVIDENCE_PATH)
    await expect(
        taskRegion
            .locator('[data-slot="attachment-title"]')
            .filter({ hasText: basename(ACCEPTANCE_EVIDENCE_PATH) })
            .first(),
    ).toBeVisible(VISIBLE)

    const reviewBtn = taskRegion.locator('button[id$="-review-submit"]').first()
    await expect(reviewBtn).toBeEnabled(VISIBLE)
    await reviewBtn.click({ position: { x: 24, y: 14 } })

    const confirmBtn = taskRegion.locator('button[id$="-confirm"]').first()
    await expect(confirmBtn).toBeVisible(VISIBLE)
    await expect(confirmBtn).toBeEnabled(VISIBLE)
    const posted = sales.page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            new URL(response.url()).pathname === "/admin/customer-acceptances/commit",
        { timeout: 60_000 },
    )
    await confirmBtn.click({ position: { x: 24, y: 14 } })
    const response = await posted
    expect(response.ok(), await response.text()).toBe(true)
}

/** 销售在销售单「变更与售后 → 售后记录」弹窗创建售后处理单。 */
async function createSalesReturnCaseViaUi(
    page: Page,
    salesOrderId: string,
    input: {
        caseTypeLabel?: string
        expectDefaultCaseType?: string
        resolutionLabel: string
        routeLabel: string
        quantity: string
        reason: string
    },
): Promise<SalesReturnCaseDto> {
    await page.goto(`/sales/orders/${salesOrderId}?section=returns`)
    const openBtn = workPage(page).locator("#sales-return-cases-open-create")
    await expect(openBtn).toBeVisible(VISIBLE)
    await openBtn.click()
    const dialog = workPage(page).getByRole("dialog", {
        name: "登记履约异常 / 售后处理单",
        exact: true,
    })
    await expect(dialog).toBeVisible(VISIBLE)

    const qtyInput = dialog.locator("#sales-return-create-quantity")
    // 等待弹窗挂载后的可处理批次查询完成并自动填好默认数量，再做选项切换和手填数量，避免被自动选批 effect 覆盖。
    await expect(qtyInput).not.toHaveValue("", VISIBLE)

    const caseTypeInput = dialog.locator("#sales-return-create-case-type")
    if (input.expectDefaultCaseType) {
        await expect(caseTypeInput).toHaveValue(input.expectDefaultCaseType, VISIBLE)
    }
    if (input.caseTypeLabel && (await caseTypeInput.inputValue()).trim() !== input.caseTypeLabel) {
        await chooseOption(page, caseTypeInput, input.caseTypeLabel)
    }
    const resolutionInput = dialog.locator("#sales-return-create-resolution-mode")
    if ((await resolutionInput.inputValue()).trim() !== input.resolutionLabel) {
        await chooseOption(page, resolutionInput, input.resolutionLabel)
    }
    const routeInput = dialog.locator("#sales-return-create-route")
    if ((await routeInput.inputValue()).trim() !== input.routeLabel) {
        await chooseOption(page, routeInput, input.routeLabel)
    }
    await qtyInput.fill(input.quantity)
    await expect(qtyInput).toHaveValue(input.quantity, VISIBLE)
    await dialog.locator("#sales-return-create-reason").fill(input.reason)

    const created = page.waitForResponse(
        (response) =>
            response.request().method() === "POST" &&
            new URL(response.url()).pathname === "/admin/sales-return-cases",
        { timeout: 60_000 },
    )
    await dialog.locator("#sales-return-create-submit").click()
    const response = await created
    const text = await response.text()
    expect(response.ok(), `创建售后处理单失败: ${text}`).toBe(true)
    const parsed = JSON.parse(text) as ApiEnvelope<SalesReturnCaseDto>
    expect(parsed.success).toBe(true)
    await expect(dialog).toBeHidden(VISIBLE)
    return parsed.data!
}

/** 销售变更单减量（2 → targetQty），经采购与财务审批生效。 */
async function submitAndApproveSalesQuantityChange(
    browser: Browser,
    order: CreatedPhysicalOrder,
    baseRevisionNo: number,
    targetQty: string,
    reason: string,
): Promise<string> {
    const salesToken = await apiToken("xiaoshou")
    const change = await apiPostOk<{ id: string }>(salesToken, "/admin/sales-change-orders", {
        sales_order_id: order.salesOrderId,
        expected_base_revision_no: baseRevisionNo,
        change_type: "QUANTITY",
        reason,
        idempotency_key: randomUUID(),
    })
    const draft = await apiGet<{
        version: number
        working_copy_version: number
        business_remark: string | null
        lines: Array<{
            goods?: {
                quantity: string
                delivery_allocations?: Array<{ quantity: string; [key: string]: unknown }>
                [key: string]: unknown
            } | null
            [key: string]: unknown
        }>
    }>(salesToken, `/admin/sales-change-orders/${change.id}/draft`)
    const lines = draft.lines.map((line) => {
        if (!line.goods) return line
        const nextAllocations = line.goods.delivery_allocations?.map((alloc, index) =>
            index === 0 ? { ...alloc, quantity: targetQty } : alloc,
        )
        return {
            ...line,
            goods: {
                ...line.goods,
                quantity: targetQty,
                ...(nextAllocations ? { delivery_allocations: nextAllocations } : {}),
            },
        }
    })
    const saved = await apiPostOk<{ version: number }>(
        salesToken,
        `/admin/sales-change-orders/${change.id}/draft`,
        {
            expected_version: draft.version,
            expected_working_copy_version: draft.working_copy_version,
            reason,
            business_remark: draft.business_remark,
            lines,
        },
    )
    await apiPostOk(salesToken, `/admin/sales-change-orders/${change.id}/submit-impact`, {
        version: saved.version,
        idempotency_key: randomUUID(),
    })

    const proc = await openLoggedInWorkspace(browser, "caigou")
    await openWorkspaceTask(proc.page, "销售变更单审批", change.id, "approval")
    await approveCurrentDocument(proc.page)

    const fin = await openLoggedInWorkspace(browser, "caiwu")
    await openWorkspaceTask(fin.page, "销售变更单审批", change.id, "approval")
    await approveCurrentDocument(fin.page)

    await expect
        .poll(
            async () =>
                (await apiGet<{ status: string }>(salesToken, `/admin/sales-change-orders/${change.id}`))
                    .status,
            VISIBLE,
        )
        .toBe("EFFECTIVE")
    return change.id
}

async function openPurchaseApprovalTask(
    page: Page,
    role: "cangchu" | "caiwu",
    purchaseOrderId: string,
    documentId: string,
): Promise<void> {
    const token = await apiToken(role)
    const readTasks = async (scope: "mine" | "managed") => {
        const { items } = await apiGet<{ items: Array<{ id: string; business_object_id: string }> }>(
            token,
            "/admin/work-items",
            {
                scope,
                work_item_type: "DOCUMENT_APPROVAL",
                purchase_order_ids: purchaseOrderId,
                page_size: 20,
            },
        )
        return items.filter((item) => item.business_object_id === documentId)
    }
    let tasks: Array<{ id: string; business_object_id: string }> = []
    let usedManaged = false
    await expect
        .poll(
            async () => {
                const mine = await readTasks("mine")
                if (mine.length) {
                    tasks = mine
                    usedManaged = false
                    return mine.length
                }
                const managed = await readTasks("managed")
                tasks = managed
                usedManaged = true
                return managed.length
            },
            VISIBLE,
        )
        .toBe(1)
    await page.goto("/workspace/tasks")
    if (usedManaged) await selectWorkspaceScope(page, "managed")
    await openWorkspaceTaskRow(page, tasks[0]!.id)
}

async function findOpenWorkItem(
    token: string,
    workItemType: string,
    hint: string,
): Promise<WorkItemRow & { usedManaged: boolean }> {
    let found: (WorkItemRow & { usedManaged: boolean }) | undefined
    const matches = (item: WorkItemRow) =>
        item.status === "OPEN" &&
        (item.impact_summary?.includes(hint) ||
            item.business_object_id === hint ||
            item.route_context?.sales_return_case_id === hint ||
            item.route_context?.purchase_return_order_id === hint)
    await expect
        .poll(
            async () => {
                for (const scope of ["mine", "managed"] as const) {
                    const page = await apiGet<{ items: WorkItemRow[] }>(token, "/admin/work-items", {
                        scope,
                        work_item_type: workItemType,
                        page: 1,
                        page_size: 50,
                    })
                    const hit = page.items.find(matches)
                    if (hit) {
                        found = { ...hit, usedManaged: scope === "managed" }
                        return true
                    }
                }
                return false
            },
            { timeout: UI_TIMEOUT, message: `应存在开放待办 ${workItemType} (${hint})` },
        )
        .toBe(true)
    return found!
}

/** 监测页面网络响应，确保目标业务接口无 403/500。 */
function trackServerOrAuthErrors(page: Page): () => void {
    const failures: string[] = []
    const listener = (response: { url: () => string; status: () => number }) => {
        const url = response.url()
        if (!url.includes("/admin/")) return
        if (response.status() === 403 || response.status() >= 500) {
            failures.push(`${response.status()} ${new URL(url).pathname}`)
        }
    }
    page.on("response", listener)
    return () => {
        page.off("response", listener)
        expect(failures, `页面请求不应出现 403/500: ${failures.join(", ")}`).toEqual([])
    }
}

test.describe("flow-15 履约异常与售后退货统一闭环", () => {
    test("场景 1：短少补发、作废恢复验收资格、工作台富化深链与岗位权限隔离", async ({
        browser,
    }) => {
        test.setTimeout(FLOW_TIMEOUT)
        const stamp = Date.now().toString(36).toUpperCase()
        const adminToken = await apiToken("admin")
        const salesToken = await apiToken("xiaoshou")
        const procToken = await apiToken("caigou")
        const cashierToken = await apiToken("fukuan")
        const warehouseToken = await apiToken("cangchu")

        // 0) 准备默认采购调度人 + 隔离实物直发订单（2 件）
        const adminSession = await openLoggedInWorkspace(browser, "admin")
        await ensureDefaultProcurementOwner(adminSession.page)

        const order = await createEffectivePhysicalOrder(browser, stamp, "RESHIP")
        const po = await sourceAndApprovePurchaseOrder(browser, order, "direct")
        await postSupplierDirectDelivery(browser, order, po, `SF15R${stamp.slice(-6)}`)

        expect(await readTotalEligibleQuantity(salesToken, order.salesOrderId)).toBe(2)
        expect(await readPoFulfilledQuantity(procToken, po.purchaseOrderId, order.salesOrderLineId)).toBe(2)

        // 1) 作废恢复验收资格：先建全量（2 件）短少处理单使待验收归零，再通过 UI 作废，确认验收资格与待办恢复
        const salesSession = await openLoggedInWorkspace(browser, "xiaoshou")
        const voidTarget = await createSalesReturnCaseViaUi(salesSession.page, order.salesOrderId, {
            caseTypeLabel: "短少",
            resolutionLabel: "补发 / 重做",
            routeLabel: "无实物退回",
            quantity: "2",
            reason: "误报全量短少，用于验证作废后恢复客户验收资格",
        })
        expect(voidTarget.status).toBe("processing")
        expect(voidTarget.sales_order_no).toBe(order.salesOrderNo)
        expect(voidTarget.customer_name).toBe(order.customerName)
        expect(voidTarget.lines[0]?.product_name).toContain(SKU_NAME)
        await expect
            .poll(() => readTotalEligibleQuantity(salesToken, order.salesOrderId), VISIBLE)
            .toBe(0)

        // 异常销售单筛选命中进行中售后单
        await salesSession.page.goto("/sales/orders?summary=exception")
        await expect(
            workPage(salesSession.page).getByText(order.salesOrderNo).first(),
        ).toBeVisible(VISIBLE)

        // UI 作废处理单
        await salesSession.page.goto(`/sales/orders/${order.salesOrderId}?section=returns`)
        const voidSeg = toAutomationIdSegment(voidTarget.id)
        await workPage(salesSession.page).locator(`#sales-return-case-${voidSeg}-void`).click()
        await workPage(salesSession.page)
            .locator("#sales-return-void-reason")
            .fill("核对为快递拆包，作废异常单并恢复验收")
        const voidedResp = salesSession.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname === `/admin/sales-return-cases/${voidTarget.id}/void`,
            { timeout: UI_TIMEOUT },
        )
        await workPage(salesSession.page).locator("#sales-return-void-confirm").click()
        expect((await voidedResp).ok()).toBe(true)

        await expect
            .poll(
                async () =>
                    (await apiGet<SalesReturnCaseDto>(salesToken, `/admin/sales-return-cases/${voidTarget.id}`))
                        .status,
                VISIBLE,
            )
            .toBe("voided")
        await expect
            .poll(() => readTotalEligibleQuantity(salesToken, order.salesOrderId), VISIBLE)
            .toBe(2)
        await expectAuditLogged(adminToken, "sales_return_case.void", voidTarget.id)

        // 2) 建 1 件短少补发处理单 → 原批次剩余 1 件可验收，同时派发 SALES_RETURN_RESHIP_EXECUTION 给采购
        const reshipCase = await createSalesReturnCaseViaUi(salesSession.page, order.salesOrderId, {
            caseTypeLabel: "短少",
            resolutionLabel: "补发 / 重做",
            routeLabel: "无实物退回",
            quantity: "1",
            reason: "实到 1 盒、短少 1 盒，申请供应商直发补发",
        })
        expect(reshipCase.status).toBe("processing")
        expect(reshipCase.lines).toHaveLength(1)
        const reshipLineId = reshipCase.lines[0]!.id
        await expect
            .poll(() => readTotalEligibleQuantity(salesToken, order.salesOrderId), VISIBLE)
            .toBe(1)

        // 3) 权限与工作台验收（/sales/returns 富化视图、?tab=sales&q= 深链与双向同步、无 403/500、出纳只读、采购可见、仓储严格隔离非仓发直发单）
        const procSession = await openLoggedInWorkspace(browser, "caigou")
        const checkProcErrors = trackServerOrAuthErrors(procSession.page)
        await procSession.page.goto(
            `/sales/returns?tab=sales&q=${encodeURIComponent(reshipCase.return_no)}`,
        )
        await expect(workPage(procSession.page).getByRole("heading", { name: "售后与异常" })).toBeVisible(
            VISIBLE,
        )
        const procRow = workPage(procSession.page).locator(
            `#returns-workbench-sales-table-row-${toAutomationIdSegment(reshipCase.id)}`,
        )
        await expect(procRow).toBeVisible(VISIBLE)
        await expect(procRow).toContainText(reshipCase.return_no)
        await expect(procRow).toContainText(order.salesOrderNo)
        await expect(procRow).toContainText(order.customerName)
        await expect(procRow).toContainText(SKU_NAME)
        await expect(procRow.getByText("销售明细 · 1")).toHaveCount(0)

        // 切换采购退货页签时 URL ?tab= 双向同步
        const currentReturnsUrl = () =>
            procSession.page
                .frames()
                .find((frame) => frame.url().includes("/sales/returns"))
                ?.url() ?? procSession.page.url()
        await workPage(procSession.page).locator("#returns-workbench-tab-purchase").click()
        await expect
            .poll(() => new URL(currentReturnsUrl()).searchParams.get("tab"), VISIBLE)
            .toBe("purchase")
        await workPage(procSession.page).locator("#returns-workbench-tab-sales").click()
        await expect
            .poll(() => new URL(currentReturnsUrl()).searchParams.get("tab"), VISIBLE)
            .toBe("sales")
        checkProcErrors()

        // 采购可读关联售后单详情（双范围并集 scope_spec）+ customer_id 精确筛选与视图字段
        const procCaseDetail = await apiGet<SalesReturnCaseDto & { customer_id?: string | null }>(
            procToken,
            `/admin/sales-return-cases/${reshipCase.id}`,
        )
        expect(procCaseDetail.id).toBe(reshipCase.id)
        expect(procCaseDetail.customer_id).toBe(order.customerId)
        expect(procCaseDetail.lines[0]?.product_name).toContain(SKU_NAME)

        const byCustomer = await apiGet<{ items: Array<SalesReturnCaseDto & { customer_id?: string | null }> }>(
            salesToken,
            "/admin/sales-return-cases",
            { customer_id: order.customerId, page: 1, page_size: 20 },
        )
        expect(byCustomer.items.some((item) => item.id === reshipCase.id)).toBe(true)
        expect(byCustomer.items.every((item) => item.customer_id === order.customerId)).toBe(true)

        // 仓储（role-warehouse 持公司级 purchase_order:list 但无 sales_order:detail）：
        // 经来源采购范围可读该售后单，但 can_view_sales_order 必须为 false（禁止渲染 403 销售单链接），
        // 且纯供应商直发补发待办只派采购、不得错派给仓储。
        const whList = await apiGet<{
            items: Array<SalesReturnCaseDto & { can_view_sales_order?: boolean }>
        }>(warehouseToken, "/admin/sales-return-cases", {
            return_no: reshipCase.return_no,
            page: 1,
            page_size: 20,
        })
        const whItem = whList.items.find((item) => item.id === reshipCase.id)
        expect(whItem, "仓储应可通过采购单范围读取关联售后单摘要").toBeTruthy()
        expect(whItem!.can_view_sales_order, "仓储无 sales_order:detail 时 can_view_sales_order 必须为 false").toBe(
            false,
        )
        const whReshipTasks = await apiGet<{ items: WorkItemRow[] }>(
            warehouseToken,
            "/admin/work-items",
            {
                scope: "mine",
                work_item_type: "SALES_RETURN_RESHIP_EXECUTION",
                page: 1,
                page_size: 50,
            },
        )
        expect(
            whReshipTasks.items.some(
                (item) =>
                    item.status === "OPEN" &&
                    (item.route_context?.sales_return_case_id === reshipCase.id ||
                        item.impact_summary?.includes(reshipCase.return_no)),
            ),
            "供应商直发短少补发待办不得错派给仓储",
        ).toBe(false)

        // 出纳（role-cashier）：/sales/returns 严格只读（无写操作按钮，无 403/500），且所有退货写接口返回 403
        const cashierSession = await openLoggedInWorkspace(browser, "fukuan")
        const checkCashierErrors = trackServerOrAuthErrors(cashierSession.page)
        await cashierSession.page.goto(
            `/sales/returns?tab=sales&q=${encodeURIComponent(reshipCase.return_no)}`,
        )
        const cashierRow = workPage(cashierSession.page).locator(
            `#returns-workbench-sales-table-row-${toAutomationIdSegment(reshipCase.id)}`,
        )
        await expect(cashierRow).toBeVisible(VISIBLE)
        await expect(cashierRow.getByRole("button", { name: /作废|补发|验收|结案/ })).toHaveCount(0)
        checkCashierErrors()

        for (const attempt of [
            {
                path: "/admin/sales-return-cases",
                body: {
                    sales_order_id: order.salesOrderId,
                    case_type: "shortage",
                    resolution_mode: "reship",
                    reason: "出纳越权测试",
                    discovered_at: Math.floor(Date.now() / 1000),
                    return_route: "no_physical_return",
                    lines: [{ sales_order_line_id: order.salesOrderLineId, requested_quantity: "1" }],
                },
            },
            {
                path: `/admin/sales-return-cases/${reshipCase.id}/void`,
                body: { expected_version: reshipCase.version, reason: "出纳越权作废" },
            },
            {
                path: `/admin/sales-return-cases/${reshipCase.id}/reship`,
                body: {
                    expected_version: reshipCase.version,
                    lines: [{ sales_return_line_id: reshipLineId, quantity: "1" }],
                    idempotency_key: randomUUID(),
                },
            },
            {
                path: `/admin/sales-return-cases/${reshipCase.id}/complete`,
                body: { expected_version: reshipCase.version },
            },
            {
                path: "/admin/purchase-return-orders",
                body: {
                    purchase_order_id: po.purchaseOrderId,
                    return_mode: "company_warehouse_to_supplier",
                    lines: [
                        {
                            purchase_order_revision_line_id: "00000000-0000-0000-0000-000000000001",
                            return_quantity: "1",
                            warehouse_id: null,
                        },
                    ],
                },
            },
        ]) {
            const denied = await rawApiCall(cashierToken, "POST", attempt.path, attempt.body)
            expect(denied.status, `出纳调用 ${attempt.path} 必须被 403 拒绝`).toBe(403)
        }

        // 4) 采购通过工作台 SALES_RETURN_RESHIP_EXECUTION 待办执行供应商直发补发 → 自动结案
        const reshipTask = await findOpenWorkItem(
            procToken,
            "SALES_RETURN_RESHIP_EXECUTION",
            reshipCase.return_no,
        )
        await procSession.page.goto("/workspace/tasks")
        await selectWorkspaceFamily(procSession.page, "fulfillment")
        if (reshipTask.usedManaged) await selectWorkspaceScope(procSession.page, "managed")
        await openWorkspaceTaskRow(procSession.page, reshipTask.id)
        const reshipTaskPrefix = `workspace-sales-return-reship-${toAutomationIdSegment(reshipTask.id)}`
        await workPage(procSession.page).locator(`#${reshipTaskPrefix}-carrier`).fill("顺丰速运")
        await workPage(procSession.page)
            .locator(`#${reshipTaskPrefix}-tracking-no`)
            .fill(`SFRS${stamp.slice(-6)}`)
        await workPage(procSession.page)
            .locator(`#${reshipTaskPrefix}-note`)
            .fill("供应商直发补发 1 盒")

        const reshipped = procSession.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname === `/admin/sales-return-cases/${reshipCase.id}/reship`,
            { timeout: 60_000 },
        )
        await workPage(procSession.page).locator(`#${reshipTaskPrefix}-submit`).click()
        const reshipResponse = await reshipped
        expect(reshipResponse.ok(), await reshipResponse.text()).toBe(true)
        const reshipReqBody = reshipResponse.request().postDataJSON() as Record<string, unknown>
        const reshipResult = ((await reshipResponse.json()) as ApiEnvelope<SalesReturnCaseDto>).data!
        expect(reshipResult.status).toBe("completed")
        expect(reshipResult.lines[0]?.reshipped_quantity).toMatch(/^1(?:\.0+)?$/)
        expect(reshipResult.lines[0]?.remaining_reship_quantity).toMatch(/^0(?:\.0+)?$/)

        // 幂等重放：同操作人同 idempotency_key 再次提交不得报超额补发，返回已结案视图
        const replay = await apiPostOk<SalesReturnCaseDto>(
            procToken,
            `/admin/sales-return-cases/${reshipCase.id}/reship`,
            reshipReqBody,
        )
        expect(replay.status).toBe("completed")
        expect(replay.lines[0]?.reshipped_quantity).toMatch(/^1(?:\.0+)?$/)

        // 采购 change_bounds 不重复统计补发批次（仍为 2，不是 3）
        expect(await readPoFulfilledQuantity(procToken, po.purchaseOrderId, order.salesOrderLineId)).toBe(2)

        // 业务审计核验
        await expectAuditLogged(adminToken, "sales_return_case.create", reshipCase.id)
        await expectAuditLogged(adminToken, "sales_return_case.reship", reshipCase.id)

        // 5) 补发唤醒客户验收：原批次余量 1 + 补发批次 1 = 2 件全部正向签收，订单履约完成
        await expect
            .poll(() => readTotalEligibleQuantity(salesToken, order.salesOrderId), VISIBLE)
            .toBe(2)
        await registerFullCustomerAcceptance(browser, order.salesOrderNo)

        await expect
            .poll(
                async () =>
                    (
                        await apiGet<{ fulfillment_progress: string }>(
                            salesToken,
                            `/admin/sales-orders/${order.salesOrderId}`,
                        )
                    ).fulfillment_progress,
                VISIBLE,
            )
            .toBe("COMPLETED")
    })

    test("场景 2：验收后退货 → 直退供应商标准链（含部分退款关联售后单与改单自动双结案）", async ({
        browser,
    }) => {
        test.setTimeout(FLOW_TIMEOUT)
        const stamp = Date.now().toString(36).toUpperCase()
        const adminToken = await apiToken("admin")
        const salesToken = await apiToken("xiaoshou")
        const procToken = await apiToken("caigou")
        const cashierToken = await apiToken("fukuan")

        // 0) 建直发销售单（2 件）→ 直发 → 全量验收 → 客户全额回款 + 供应商全额付款
        const order = await createEffectivePhysicalOrder(browser, stamp, "DIRECT")
        const po = await sourceAndApprovePurchaseOrder(browser, order, "direct")
        await postSupplierDirectDelivery(browser, order, po, `SF15D${stamp.slice(-6)}`)
        await registerFullCustomerAcceptance(browser, order.salesOrderNo)

        const cashier = await openLoggedInWorkspace(browser, "fukuan")
        const postedReceipt = await registerCustomerReceiptForOrder(cashier.page, {
            customerName: order.customerName,
            orderNo: order.salesOrderNo,
            amount: TOTAL_AMOUNT,
            bankReference: `RC15D${stamp}`,
        })
        const finance = await openLoggedInWorkspace(browser, "caiwu")
        await openWorkspaceTask(finance.page, "回款复核", postedReceipt.receiptNo, "approval")
        await approveCurrentDocument(finance.page)

        await payOnlySupplierTask(cashier.page, po.purchaseNo)

        // 1) 销售发起验收后退货（直退供应商 1 件）：弹窗应默认「退货」
        const sales = await openLoggedInWorkspace(browser, "xiaoshou")
        const returnCase = await createSalesReturnCaseViaUi(sales.page, order.salesOrderId, {
            expectDefaultCaseType: "退货",
            resolutionLabel: "退货 / 减量",
            routeLabel: "客户直退供应商",
            quantity: "1",
            reason: "客户验收后发现礼盒轻微压痕，退回 1 盒直退供应商",
        })
        expect(returnCase.case_type).toBe("return")
        expect(returnCase.return_route).toBe("direct_to_supplier")
        expect(returnCase.status).toBe("pending_procurement")

        // 2) 采购办理 PURCHASE_DIRECT_RETURN 待办，确认供应商收货
        const directTask = await findOpenWorkItem(
            procToken,
            "PURCHASE_DIRECT_RETURN",
            returnCase.return_no,
        )
        const proc = await openLoggedInWorkspace(browser, "caigou")
        await proc.page.goto("/workspace/tasks")
        await selectWorkspaceFamily(proc.page, "procurement")
        if (directTask.usedManaged) await selectWorkspaceScope(proc.page, "managed")
        await openWorkspaceTaskRow(proc.page, directTask.id)
        const directPrefix = `workspace-direct-return-${toAutomationIdSegment(directTask.id)}`
        await workPage(proc.page)
            .locator(`#${directPrefix}-receipt`)
            .fill(`供应商签收单 SUP-RCV-${stamp}`)
        const confirmed = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname ===
                    `/admin/purchase-direct-return-tasks/${directTask.id}/confirm`,
            { timeout: 60_000 },
        )
        await workPage(proc.page).locator(`#${directPrefix}-submit`).click()
        const confirmResp = await confirmed
        expect(confirmResp.ok(), await confirmResp.text()).toBe(true)

        // 核验 PurchaseReturnOrder 已创建（returned）且 SalesReturnCase 推进为 pending_finance + 写入 received_quantity
        const prPage = await apiGet<{ items: PurchaseReturnOrderDto[] }>(
            procToken,
            "/admin/purchase-return-orders",
            { purchase_order_id: po.purchaseOrderId, page: 1, page_size: 20 },
        )
        const directPr = prPage.items.find((row) => row.sales_return_case_id === returnCase.id)
        expect(directPr, "确认直退后应自动生成关联的采购退货单").toBeTruthy()
        expect(directPr!.return_mode).toBe("direct_to_supplier")
        expect(directPr!.status).toBe("returned")

        const afterConfirmCase = await apiGet<SalesReturnCaseDto>(
            salesToken,
            `/admin/sales-return-cases/${returnCase.id}`,
        )
        expect(afterConfirmCase.status).toBe("pending_finance")
        expect(afterConfirmCase.lines[0]?.received_quantity).toMatch(/^1(?:\.0+)?$/)

        // PO change_bounds.fulfilled_quantity 已扣除直退 1 件（2 → 1）
        expect(await readPoFulfilledQuantity(procToken, po.purchaseOrderId, order.salesOrderLineId)).toBe(1)

        // 3) 守卫与 UI 检查：直退单禁止手动 complete / void；直发采购单不显示「新建公司仓退供应商单」；/sales/returns?tab=purchase&q= 深链命中
        const badCaseComplete = await rawApiCall(
            salesToken,
            "POST",
            `/admin/sales-return-cases/${returnCase.id}/complete`,
            { expected_version: afterConfirmCase.version },
        )
        expect(badCaseComplete.ok, "直退售后单禁止手动结案").toBe(false)
        const badCaseVoid = await rawApiCall(
            salesToken,
            "POST",
            `/admin/sales-return-cases/${returnCase.id}/void`,
            { expected_version: afterConfirmCase.version, reason: "测试守卫" },
        )
        expect(badCaseVoid.ok, "已确认供应商收货的直退售后单禁止作废").toBe(false)
        const badPrComplete = await rawApiCall(
            procToken,
            "POST",
            `/admin/purchase-return-orders/${directPr!.id}/complete`,
            { expected_version: directPr!.version },
        )
        expect(badPrComplete.ok, "直退采购退货单禁止手动完成").toBe(false)
        const badPrVoid = await rawApiCall(
            procToken,
            "POST",
            `/admin/purchase-return-orders/${directPr!.id}/void`,
            { expected_version: directPr!.version, reason: "测试守卫" },
        )
        expect(badPrVoid.ok, "已确认直退采购退货单禁止作废").toBe(false)

        await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}?section=returns`)
        await expect(workPage(proc.page).getByText(directPr!.purchase_return_no)).toBeVisible(VISIBLE)
        await expect(workPage(proc.page).locator("#purchase-return-create-open")).toHaveCount(0)

        const checkWorkbenchErrors = trackServerOrAuthErrors(proc.page)
        await proc.page.goto(
            `/sales/returns?tab=purchase&q=${encodeURIComponent(directPr!.purchase_return_no)}`,
        )
        await expect(workPage(proc.page).locator("#returns-workbench-purchase-search")).toHaveValue(
            directPr!.purchase_return_no,
            VISIBLE,
        )
        const purchaseRow = workPage(proc.page).locator(
            `#returns-workbench-purchase-table-row-${toAutomationIdSegment(directPr!.id)}`,
        )
        await expect(purchaseRow).toBeVisible(VISIBLE)
        await expect(purchaseRow).toHaveAttribute("data-row-id", directPr!.id)
        await expect(purchaseRow).toContainText(directPr!.purchase_return_no)
        await expect(purchaseRow).toContainText(po.purchaseNo)
        checkWorkbenchErrors()

        // 客户维度过滤核验：出纳发起客户退款按 customer_id 筛选仅命中本客户售后单
        const customerFilteredCases = await apiGet<{ items: SalesReturnCaseDto[] }>(
            cashierToken,
            "/admin/sales-return-cases",
            { customer_id: order.customerId, page: 1, page_size: 20 },
        )
        expect(customerFilteredCases.items.some((item) => item.id === returnCase.id)).toBe(true)
        expect(
            customerFilteredCases.items.every((item) => item.customer_name === order.customerName),
            "按 customer_id 过滤的售后单不得混入其他客户记录",
        ).toBe(true)

        // 4) 出纳发起部分客户退款（1288.00）并关联 sales_return_case_id → 销售领导 → 财务总监审批过账
        await cashier.page.goto("/finance/customer-accounts?view=receipt")
        await expect(workPage(cashier.page).getByRole("heading", { name: "客户往来" })).toBeVisible(
            VISIBLE,
        )
        await workPage(cashier.page).locator("#customer-receivables-view-receipt").click()
        await workPage(cashier.page)
            .locator("#customer-receivables-toolbar-search")
            .fill(postedReceipt.receiptNo)
        await workPage(cashier.page).locator("#customer-receivables-toolbar-search").press("Enter")
        const receiptRow = workPage(cashier.page)
            .getByRole("row")
            .filter({ hasText: postedReceipt.receiptNo })
        await expect(receiptRow).toBeVisible(VISIBLE)
        await receiptRow.click()
        await expectReceiptPreview(cashier.page, postedReceipt.receiptNo)
        await workPage(cashier.page)
            .locator("#customer-receivables-preview-receipt-refund")
            .click({ position: { x: 10, y: 12 } })
        const refund = await submitCustomerRefundRequest(
            cashier.page,
            `直退 1 盒部分退款（关联 ${returnCase.return_no}）`,
            { amount: HALF_AMOUNT, salesReturnCaseNo: returnCase.return_no },
        )
        expect(refund.refundId).toBeTruthy()
        expect(refund.salesReturnCaseId).toBe(returnCase.id)

        const salesLeader = await openLoggedInWorkspace(browser, "lisiyong")
        await openWorkspaceTask(salesLeader.page, "客户退款审批", refund.refundNo, "approval")
        await approveCurrentDocument(salesLeader.page)

        await openWorkspaceTask(finance.page, "客户退款审批", refund.refundNo, "approval")
        await approveCurrentDocument(finance.page)

        const postedRefund = await apiGet<{
            status: string
            amount: string
            sales_return_case_id?: string | null
        }>(cashierToken, `/admin/customer-refunds/${refund.refundId}`)
        expect(postedRefund.status.toLowerCase()).toBe("posted")
        expect(Number(postedRefund.amount)).toBe(Number(HALF_AMOUNT))
        expect(postedRefund.sales_return_case_id).toBe(returnCase.id)

        // 5) 销售变更单减量（2 → 1）生效（部分退款后净实收已降为 1288，满足早检守卫）
        await submitAndApproveSalesQuantityChange(
            browser,
            order,
            1,
            "1",
            `客户直退 1 盒（${returnCase.return_no}），销售单同步减量`,
        )

        // 6) 采购确认退货款处理方式 → 出纳办理 PURCHASE_RETURN_REFUND 待办提交供应商部分退款 → 采购 + 财务审批入账
        await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}?section=returns`)
        const settlementBtn = workPage(proc.page).locator("#purchase-source-register-return")
        await expect(settlementBtn).toBeVisible(VISIBLE)
        await settlementBtn.click()
        const settlementDialog = workPage(proc.page).getByRole("dialog", {
            name: "确认退货款处理方式",
            exact: true,
        })
        await expect(settlementDialog).toBeVisible(VISIBLE)
        await settlementDialog
            .locator("#return-settlement-confirmation")
            .fill(`供应商确认直退 1 盒按实付差额现金退款（${stamp}）`)
        const synced = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname ===
                    `/admin/purchase-orders/${po.purchaseOrderId}/return-finance/sync`,
            { timeout: 60_000 },
        )
        await settlementDialog.locator("#return-settlement-submit").click()
        expect((await synced).ok()).toBe(true)
        await expect(settlementDialog).toBeHidden(VISIBLE)

        const returnRefundTask = await findOpenWorkItem(
            cashierToken,
            "PURCHASE_RETURN_REFUND",
            po.purchaseOrderId,
        )
        await cashier.page.goto("/workspace/tasks")
        await selectWorkspaceFamily(cashier.page, "finance")
        if (returnRefundTask.usedManaged) await selectWorkspaceScope(cashier.page, "managed")
        await openWorkspaceTaskRow(cashier.page, returnRefundTask.id)
        const rfId = `workspace-return-finance-${toAutomationIdSegment(returnRefundTask.id)}`
        await workPage(cashier.page).locator(`#${rfId}-start`).click()
        const supplierRefundDlg = workPage(cashier.page)
            .getByRole("dialog")
            .filter({ has: workPage(cashier.page).getByRole("heading", { name: /供应商退款/ }) })
        await expect(supplierRefundDlg).toBeVisible(VISIBLE)
        await supplierRefundDlg
            .locator("#supplier-payables-refund-request-reason")
            .fill(`直退 1 盒供应商退款（${directPr!.purchase_return_no}）`)
        const supplierRefundCommitted = cashier.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                response.url().includes("/admin/supplier-refunds/commit"),
            { timeout: 60_000 },
        )
        await supplierRefundDlg.locator("#supplier-payables-refund-request-submit").click()
        const supplierRefundConfirm = workPage(cashier.page).getByRole("alertdialog", {
            name: /确认提交退款|提交退款/,
        })
        if (await optionalStepVisible(supplierRefundConfirm, supplierRefundCommitted)) {
            await workPage(cashier.page)
                .locator("#supplier-payables-refund-submit-confirm-confirm")
                .click()
        }
        const supplierRefundResp = await supplierRefundCommitted
        expect(supplierRefundResp.ok(), await supplierRefundResp.text()).toBe(true)
        const supplierRefundData = ((await supplierRefundResp.json()) as ApiEnvelope<{
            refund_no?: string
            refundNo?: string
        }>).data!
        const supplierRefundNo = (supplierRefundData.refund_no ?? supplierRefundData.refundNo ?? "").trim()
        expect(supplierRefundNo.length).toBeGreaterThan(2)

        await openWorkspaceTask(proc.page, "供应商退款审批", supplierRefundNo, "approval")
        await approveCurrentDocument(proc.page)
        await openWorkspaceTask(finance.page, "供应商退款审批", supplierRefundNo, "approval")
        await approveCurrentDocument(finance.page)

        // 7) 采购变更单减量（2 → 1）经仓储与财务审批生效 → 自动同步结案 PurchaseReturnOrder 与 SalesReturnCase
        await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}`)
        await workPage(proc.page).locator("#procurement-orders-detail-change").click()
        const poChangeDlg = workPage(proc.page).getByRole("dialog", { name: "采购改单", exact: true })
        await expect(poChangeDlg).toBeVisible(VISIBLE)
        await poChangeDlg
            .locator('input[id^="purchase-change-edit-"][id$="-quantity"]')
            .first()
            .fill("1")
        const deliveryQtyInput = poChangeDlg
            .locator('input[id^="purchase-change-edit-"][id*="-delivery-"][id$="-quantity"]')
            .first()
        if (await deliveryQtyInput.isVisible()) {
            await deliveryQtyInput.fill("1")
        }
        await poChangeDlg
            .locator('textarea[id^="purchase-change-edit-"][id$="-reason"]')
            .fill(`直退 1 盒且退货款已结清，采购单同步调减（${directPr!.purchase_return_no}）`)
        const poChangeSubmitted = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                /\/admin\/purchase-change-orders\/[^/]+\/submit$/.test(new URL(response.url()).pathname),
            { timeout: 60_000 },
        )
        await poChangeDlg.getByRole("button", { name: "提交改单", exact: true }).click()
        const poChangeResp = await poChangeSubmitted
        expect(poChangeResp.ok(), await poChangeResp.text()).toBe(true)
        await expect(poChangeDlg).toBeHidden(VISIBLE)
        const poChangeId = new URL(poChangeResp.url()).pathname.split("/").at(-2)!

        const warehouse = await openLoggedInWorkspace(browser, "cangchu")
        await openPurchaseApprovalTask(warehouse.page, "cangchu", po.purchaseOrderId, poChangeId)
        await approveCurrentDocument(warehouse.page)
        await openPurchaseApprovalTask(finance.page, "caiwu", po.purchaseOrderId, poChangeId)
        await approveCurrentDocument(finance.page)

        // 核验：采购变更生效后自动双结案（PurchaseReturnOrder + SalesReturnCase 均为 completed）
        await expect
            .poll(
                async () =>
                    (
                        await apiGet<PurchaseReturnOrderDto>(
                            procToken,
                            `/admin/purchase-return-orders/${directPr!.id}`,
                        )
                    ).status,
                VISIBLE,
            )
            .toBe("completed")
        await expect
            .poll(
                async () =>
                    (
                        await apiGet<SalesReturnCaseDto>(
                            salesToken,
                            `/admin/sales-return-cases/${returnCase.id}`,
                        )
                    ).status,
                VISIBLE,
            )
            .toBe("completed")
        const finalPo = await apiGet<{ source_update: unknown }>(
            procToken,
            `/admin/purchase-orders/${po.purchaseOrderId}`,
        )
        expect(finalPo.source_update).toBeNull()
        await expectAuditLogged(adminToken, "sales_return_case.create", returnCase.id)
    })

    test("场景 3：退公司仓入库检验 + 公司仓退供应商出库/作废/结案 + 库存流水与 change_bounds", async ({
        browser,
    }) => {
        test.setTimeout(FLOW_TIMEOUT)
        const stamp = Date.now().toString(36).toUpperCase()
        const adminToken = await apiToken("admin")
        const salesToken = await apiToken("xiaoshou")
        const procToken = await apiToken("caigou")
        const warehouseToken = await apiToken("cangchu")

        // 0) 准备隔离库仓储对来源销售单的只读权限（仓库维度库存范围已由 seed-person-data-scopes 配置）
        if (process.env.ERP_E2E_ISOLATED === "1") {
            await ensureWarehouseSalesSourceAccess()
        }

        const warehouses = await apiGet<{ items: Array<{ id: string; warehouse_code: string }> }>(
            adminToken,
            "/admin/warehouses",
            { warehouse_code: WAREHOUSE_CODE, page: 1, page_size: 20 },
        )
        const warehouse = warehouses.items.find((row) => row.warehouse_code === WAREHOUSE_CODE)
        expect(warehouse, `应存在测试仓库 ${WAREHOUSE_CODE}`).toBeTruthy()
        const warehouseId = warehouse!.id

        // 1) 建采购入仓订单（2 件）→ 入库 → 仓发 → 客户验收 2 件
        const order = await createEffectivePhysicalOrder(browser, stamp, "WHRET")
        const po = await sourceAndApprovePurchaseOrder(browser, order, "warehouse")
        await postWarehouseInboundAndShip(browser, order, po, `SF15W${stamp.slice(-6)}`)
        await registerFullCustomerAcceptance(browser, order.salesOrderNo)

        const baselineStock = await findStockBalance(warehouseToken, warehouseId, order.skuId)
        expect(await readPoFulfilledQuantity(procToken, po.purchaseOrderId, order.salesOrderLineId)).toBe(2)

        // 2) 销售创建「退公司仓」售后退货单（1 件）→ 派发 SALES_RETURN_WAREHOUSE_INSPECTION 给仓储
        const sales = await openLoggedInWorkspace(browser, "xiaoshou")
        const returnCase = await createSalesReturnCaseViaUi(sales.page, order.salesOrderId, {
            expectDefaultCaseType: "退货",
            resolutionLabel: "退货 / 减量",
            routeLabel: "退回公司仓",
            quantity: "1",
            reason: "客户退回 1 盒至北京通州仓，检验合格后转退供应商",
        })
        expect(returnCase.return_route).toBe("company_warehouse")
        expect(returnCase.status).toBe("pending_warehouse_acceptance")

        // 仓储正向可见：退入本人授权仓库（BJ-TZ-01）且已派发验收待办的售后单，仓储可查可见（与场景 1 直发补发隔离形成正反闭环）
        const whVisibleList = await apiGet<{ items: SalesReturnCaseDto[] }>(
            warehouseToken,
            "/admin/sales-return-cases",
            { return_no: returnCase.return_no, page: 1, page_size: 20 },
        )
        expect(
            whVisibleList.items.some((item) => item.id === returnCase.id),
            "仓储应可见授权仓库（BJ-TZ-01）的退公司仓售后处理单",
        ).toBe(true)

        // 仓储越权负向：仓储不能新建/作废销售退货单或新建采购退货单
        for (const deniedReq of [
            {
                path: `/admin/sales-return-cases/${returnCase.id}/void`,
                body: { expected_version: returnCase.version, reason: "仓储越权作废" },
            },
            {
                path: "/admin/purchase-return-orders",
                body: {
                    purchase_order_id: po.purchaseOrderId,
                    return_mode: "company_warehouse_to_supplier",
                    lines: [
                        {
                            purchase_order_revision_line_id: "00000000-0000-0000-0000-000000000001",
                            return_quantity: "1",
                            warehouse_id: null,
                        },
                    ],
                },
            },
        ]) {
            const res = await rawApiCall(warehouseToken, "POST", deniedReq.path, deniedReq.body)
            expect(res.status, `仓储调用 ${deniedReq.path} 必须被 403 拒绝`).toBe(403)
        }

        // 3) 仓储办理 SALES_RETURN_WAREHOUSE_INSPECTION 待办 → 质检合格重新入库 1 件 → 产生 SALES_RETURN_IN 流水
        const inspectTask = await findOpenWorkItem(
            warehouseToken,
            "SALES_RETURN_WAREHOUSE_INSPECTION",
            returnCase.return_no,
        )
        const wh = await openLoggedInWorkspace(browser, "cangchu")
        await wh.page.goto("/workspace/tasks")
        await selectWorkspaceFamily(wh.page, "fulfillment")
        if (inspectTask.usedManaged) await selectWorkspaceScope(wh.page, "managed")
        await openWorkspaceTaskRow(wh.page, inspectTask.id)
        const inspectPrefix = `workspace-sales-return-warehouse_inspection-${toAutomationIdSegment(inspectTask.id)}`
        await chooseOption(
            wh.page,
            workPage(wh.page).locator(`#${inspectPrefix}-warehouse`),
            new RegExp(WAREHOUSE_CODE),
            WAREHOUSE_CODE,
        )
        await workPage(wh.page).locator(`#${inspectPrefix}-note`).fill("外箱完好，1 盒质检合格入库")
        const inspected = wh.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname ===
                    `/admin/sales-return-cases/${returnCase.id}/warehouse-inspect`,
            { timeout: 60_000 },
        )
        await workPage(wh.page).locator(`#${inspectPrefix}-submit`).click()
        const inspectResp = await inspected
        expect(inspectResp.ok(), await inspectResp.text()).toBe(true)
        const afterInspect = ((await inspectResp.json()) as ApiEnvelope<SalesReturnCaseDto>).data!
        expect(afterInspect.status).toBe("pending_procurement")
        expect(afterInspect.lines[0]?.restockable_quantity).toMatch(/^1(?:\.0+)?$/)

        // 核验库存余额增加 +1 与 SALES_RETURN_IN 流水 + 审计落盘
        const afterReturnInStock = await findStockBalance(warehouseToken, warehouseId, order.skuId)
        expect(afterReturnInStock.onHand).toBe(baselineStock.onHand + 1)
        expect(afterReturnInStock.available).toBe(baselineStock.available + 1)
        const returnInMovements = await apiGet<{
            items: Array<{
                movement_type: string
                direction: string
                quantity: string
                source_document_id?: string | null
            }>
        }>(warehouseToken, "/admin/stock-movements", {
            warehouse_id: warehouseId,
            sku_id: order.skuId,
            movement_type: "SALES_RETURN_IN",
            page: 1,
            page_size: 20,
        })
        expect(
            returnInMovements.items.some(
                (m) =>
                    m.movement_type === "SALES_RETURN_IN" &&
                    m.direction === "INCREASE" &&
                    Number(m.quantity) === 1 &&
                    m.source_document_id === returnCase.id,
            ),
            "应生成关联该售后单的 SALES_RETURN_IN 入库流水",
        ).toBe(true)
        await expectAuditLogged(adminToken, "sales_return_case.warehouse_inspect", returnCase.id)

        // 4) 采购新建公司仓退供应商单 #1 → 测试 UI 作废（关闭出库待办、恢复额度）
        const proc = await openLoggedInWorkspace(browser, "caigou")
        const createWarehousePurchaseReturn = async (): Promise<PurchaseReturnOrderDto> => {
            await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}?section=returns`)
            await workPage(proc.page).locator("#purchase-return-create-open").click()
            const dlg = workPage(proc.page).getByRole("dialog", {
                name: "新建公司仓退供应商单",
                exact: true,
            })
            await expect(dlg).toBeVisible(VISIBLE)
            await chooseOption(
                proc.page,
                dlg.locator("#purchase-return-create-warehouse"),
                new RegExp(WAREHOUSE_CODE),
                WAREHOUSE_CODE,
            )
            await dlg.locator('input[id^="purchase-return-create-qty-"]').first().fill("1")
            await chooseOption(
                proc.page,
                dlg.locator("#purchase-return-create-sales-case"),
                new RegExp(escapeRe(returnCase.return_no)),
                returnCase.return_no,
            )
            const created = proc.page.waitForResponse(
                (response) =>
                    response.request().method() === "POST" &&
                    new URL(response.url()).pathname === "/admin/purchase-return-orders",
                { timeout: 60_000 },
            )
            await dlg.locator("#purchase-return-create-submit").click()
            const resp = await created
            expect(resp.ok(), await resp.text()).toBe(true)
            await expect(dlg).toBeHidden(VISIBLE)
            return ((await resp.json()) as ApiEnvelope<PurchaseReturnOrderDto>).data!
        }

        const pr1 = await createWarehousePurchaseReturn()
        expect(pr1.status).toBe("pending_execution")
        expect(pr1.return_mode).toBe("company_warehouse_to_supplier")
        expect(pr1.sales_return_case_id).toBe(returnCase.id)
        const outboundTask1 = await findOpenWorkItem(
            warehouseToken,
            "PURCHASE_RETURN_OUTBOUND",
            pr1.purchase_return_no,
        )

        // 作废采购退货单 #1
        const pr1Seg = toAutomationIdSegment(pr1.id)
        await workPage(proc.page).locator(`#purchase-return-void-open-${pr1Seg}`).click()
        await workPage(proc.page)
            .locator("#purchase-return-void-reason")
            .fill("核对退货单号重开，验证作废关闭出库待办")
        const pr1Voided = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname === `/admin/purchase-return-orders/${pr1.id}/void`,
            { timeout: UI_TIMEOUT },
        )
        await workPage(proc.page).locator("#purchase-return-void-confirm").click()
        expect((await pr1Voided).ok()).toBe(true)
        await expect
            .poll(
                async () =>
                    (await apiGet<PurchaseReturnOrderDto>(procToken, `/admin/purchase-return-orders/${pr1.id}`))
                        .status,
                VISIBLE,
            )
            .toBe("voided")
        await expect
            .poll(
                async () =>
                    (await apiGet<{ status: string }>(warehouseToken, `/admin/work-items/${outboundTask1.id}`))
                        .status,
                VISIBLE,
            )
            .toBe("CLOSED")
        await expectAuditLogged(adminToken, "purchase_return_order.void", pr1.id)

        // 5) 重建公司仓退供应商单 #2 → 仓储办理 PURCHASE_RETURN_OUTBOUND 待办出库 → 核验 PURCHASE_RETURN_OUT 与 change_bounds
        const pr2 = await createWarehousePurchaseReturn()
        expect(pr2.status).toBe("pending_execution")
        const outboundTask2 = await findOpenWorkItem(
            warehouseToken,
            "PURCHASE_RETURN_OUTBOUND",
            pr2.purchase_return_no,
        )

        await wh.page.goto("/workspace/tasks")
        await selectWorkspaceFamily(wh.page, "fulfillment")
        if (outboundTask2.usedManaged) await selectWorkspaceScope(wh.page, "managed")
        await openWorkspaceTaskRow(wh.page, outboundTask2.id)
        const outPrefix = `workspace-purchase-return-outbound-${toAutomationIdSegment(outboundTask2.id)}`
        await workPage(wh.page).locator(`#${outPrefix}-note`).fill("供应商自提退回 1 盒")
        const outboundDone = wh.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname === `/admin/purchase-return-orders/${pr2.id}/outbound`,
            { timeout: 60_000 },
        )
        await workPage(wh.page).locator(`#${outPrefix}-submit`).click()
        const outboundResp = await outboundDone
        expect(outboundResp.ok(), await outboundResp.text()).toBe(true)
        expect(((await outboundResp.json()) as ApiEnvelope<PurchaseReturnOrderDto>).data?.status).toBe(
            "returned",
        )

        // 库存回落至基线 + PURCHASE_RETURN_OUT 流水落盘 + PO change_bounds 扣减（2 → 1）
        const afterReturnOutStock = await findStockBalance(warehouseToken, warehouseId, order.skuId)
        expect(afterReturnOutStock.onHand).toBe(baselineStock.onHand)
        expect(afterReturnOutStock.available).toBe(baselineStock.available)
        const returnOutMovements = await apiGet<{
            items: Array<{
                movement_type: string
                direction: string
                quantity: string
                source_document_id?: string | null
            }>
        }>(warehouseToken, "/admin/stock-movements", {
            warehouse_id: warehouseId,
            sku_id: order.skuId,
            movement_type: "PURCHASE_RETURN_OUT",
            page: 1,
            page_size: 20,
        })
        expect(
            returnOutMovements.items.some(
                (m) =>
                    m.movement_type === "PURCHASE_RETURN_OUT" &&
                    m.direction === "DECREASE" &&
                    Number(m.quantity) === 1 &&
                    m.source_document_id === pr2.id,
            ),
            "应生成关联该采购退货单的 PURCHASE_RETURN_OUT 出库流水",
        ).toBe(true)
        expect(await readPoFulfilledQuantity(procToken, po.purchaseOrderId, order.salesOrderLineId)).toBe(1)
        await expectAuditLogged(adminToken, "purchase_return_order.outbound", pr2.id)

        // 6) 采购 UI 确认完成采购退货单 #2
        await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}?section=returns`)
        const pr2Seg = toAutomationIdSegment(pr2.id)
        await workPage(proc.page).locator(`#purchase-return-complete-open-${pr2Seg}`).click()
        await workPage(proc.page)
            .locator("#purchase-return-complete-note")
            .fill("供应商已签收退货并确认冲减对账")
        const pr2Completed = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname === `/admin/purchase-return-orders/${pr2.id}/complete`,
            { timeout: UI_TIMEOUT },
        )
        await workPage(proc.page).locator("#purchase-return-complete-confirm").click()
        expect((await pr2Completed).ok()).toBe(true)
        await expect
            .poll(
                async () =>
                    (await apiGet<PurchaseReturnOrderDto>(procToken, `/admin/purchase-return-orders/${pr2.id}`))
                        .status,
                VISIBLE,
            )
            .toBe("completed")
        await expectAuditLogged(adminToken, "purchase_return_order.complete", pr2.id)

        // 7) 售后单结案闭环守卫：未发生销售变更生效或关联客户退款时拒绝手动结案；销售变更生效后 UI 成功结案
        const currentCase = await apiGet<SalesReturnCaseDto>(
            salesToken,
            `/admin/sales-return-cases/${returnCase.id}`,
        )
        const prematureComplete = await rawApiCall(
            salesToken,
            "POST",
            `/admin/sales-return-cases/${returnCase.id}/complete`,
            { expected_version: currentCase.version },
        )
        expect(prematureComplete.ok, "未完成销售变更或关联客户退款时应拒绝手动结案").toBe(false)

        await submitAndApproveSalesQuantityChange(
            browser,
            order,
            1,
            "1",
            `退公司仓 1 盒已完成（${returnCase.return_no}），销售单同步减量`,
        )

        // P0 #5 闭环守卫：销售减量后关联采购单仍有未完结的采购依据更新（PurchaseSourceUpdate），此时禁止绕过采购变更直接结案
        const blockedByPoUpdate = await rawApiCall(
            salesToken,
            "POST",
            `/admin/sales-return-cases/${returnCase.id}/complete`,
            { expected_version: currentCase.version },
        )
        expect(blockedByPoUpdate.ok, "存在未完成的采购依据更新时应拒绝手动结案").toBe(false)

        // 完成采购变更单减量（2 → 1）经仓储与财务审批生效，关闭采购依据更新
        const finance = await openLoggedInWorkspace(browser, "caiwu")
        await proc.page.goto(`/procurement/orders/${po.purchaseOrderId}`)
        await workPage(proc.page).locator("#procurement-orders-detail-change").click()
        const poChangeDlg = workPage(proc.page).getByRole("dialog", { name: "采购改单", exact: true })
        await expect(poChangeDlg).toBeVisible(VISIBLE)
        await poChangeDlg
            .locator('input[id^="purchase-change-edit-"][id$="-quantity"]')
            .first()
            .fill("1")
        const deliveryQtyInput = poChangeDlg
            .locator('input[id^="purchase-change-edit-"][id*="-delivery-"][id$="-quantity"]')
            .first()
        if (await deliveryQtyInput.isVisible()) {
            await deliveryQtyInput.fill("1")
        }
        await poChangeDlg
            .locator('textarea[id^="purchase-change-edit-"][id$="-reason"]')
            .fill(`公司仓退供应商 1 盒已完成（${pr2.purchase_return_no}），采购单同步减量`)
        const poChangeSubmitted = proc.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                /\/admin\/purchase-change-orders\/[^/]+\/submit$/.test(new URL(response.url()).pathname),
            { timeout: 60_000 },
        )
        await poChangeDlg.getByRole("button", { name: "提交改单", exact: true }).click()
        const poChangeResp = await poChangeSubmitted
        expect(poChangeResp.ok(), await poChangeResp.text()).toBe(true)
        await expect(poChangeDlg).toBeHidden(VISIBLE)
        const poChangeId = new URL(poChangeResp.url()).pathname.split("/").at(-2)!

        await openPurchaseApprovalTask(wh.page, "cangchu", po.purchaseOrderId, poChangeId)
        await approveCurrentDocument(wh.page)
        await openPurchaseApprovalTask(finance.page, "caiwu", po.purchaseOrderId, poChangeId)
        await approveCurrentDocument(finance.page)

        await expect
            .poll(
                async () =>
                    (
                        await apiGet<{ source_update: unknown }>(
                            procToken,
                            `/admin/purchase-orders/${po.purchaseOrderId}`,
                        )
                    ).source_update,
                VISIBLE,
            )
            .toBeNull()

        await sales.page.goto(`/sales/orders/${order.salesOrderId}?section=returns`)
        const caseSeg = toAutomationIdSegment(returnCase.id)
        await workPage(sales.page).locator(`#sales-return-case-${caseSeg}-complete`).click()
        await workPage(sales.page)
            .locator("#sales-return-complete-note")
            .fill("仓储入库、采购退货出库与销售变更均已闭环")
        const caseCompleted = sales.page.waitForResponse(
            (response) =>
                response.request().method() === "POST" &&
                new URL(response.url()).pathname ===
                    `/admin/sales-return-cases/${returnCase.id}/complete`,
            { timeout: UI_TIMEOUT },
        )
        await workPage(sales.page).locator("#sales-return-complete-confirm").click()
        expect((await caseCompleted).ok()).toBe(true)
        await expect
            .poll(
                async () =>
                    (
                        await apiGet<SalesReturnCaseDto>(
                            salesToken,
                            `/admin/sales-return-cases/${returnCase.id}`,
                        )
                    ).status,
                VISIBLE,
            )
            .toBe("completed")
        await expectAuditLogged(adminToken, "sales_return_case.complete", returnCase.id)
    })
})

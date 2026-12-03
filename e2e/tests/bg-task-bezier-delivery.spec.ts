/**
 * F2 — Bézier Curve Star Delivery Across Trigger Sites & Iframes (16 tests, Tiers 1–2).
 *
 * Uses `recordNavDeliveryFlight` + `centerOfLocator` + `assertBezierTrajectory` from
 * `../helpers/nav-delivery` to mathematically prove:
 * - `data-origin-x/y` matches the trigger button bounding-box center (translated from iframe),
 * - `data-target-x/y` matches `#workspace-topbar-tasks-trigger` (or portal `[data-workspace-nav="supplier-portal-tasks"]`),
 * - Sampled intermediate coordinates along `#nav-delivery-active-star` (`data-slot="nav-delivery-star"`)
 *   form a non-collinear quadratic Bézier curve (`maxChordDeviation >= 15px`),
 * - Arrival pulse `[data-slot="nav-delivery-pulse"]` fires at target.
 */
import { createRequire } from "node:module"
import type { CellValue } from "../../erp-client/node_modules/exceljs"

import { expect, test, type Page } from "../helpers/test"
import {
    assertBezierTrajectory,
    centerOfLocator,
    recordNavDeliveryFlight,
    type Point,
} from "../helpers/nav-delivery"
import {
    createTaskCenterMock,
    makeAdoptionBatchTask,
    makeContractImportTask,
    makeExportTask,
    makeSelectionPrepareTask,
    type TaskCenterMock,
} from "../helpers/task-center-mock"
import { workPage } from "../helpers/workspace-page"

const VISIBLE = { timeout: 20_000 }

const requireClient = createRequire(
    new URL("../../erp-client/package.json", import.meta.url),
)
const { Workbook: ExcelWorkbook } = requireClient(
    "exceljs",
) as typeof import("../../erp-client/node_modules/exceljs")

async function buildXlsxBuffer(
    sheetName: string,
    headers: readonly string[],
    rows: readonly (readonly CellValue[])[],
): Promise<Buffer> {
    const workbook = new ExcelWorkbook()
    const sheet = workbook.addWorksheet(sheetName)
    sheet.addRow([...headers])
    for (const row of rows) sheet.addRow([...row])
    sheet.columns.forEach((col) => {
        col.numFmt = "@"
    })
    const raw = await workbook.xlsx.writeBuffer()
    return Buffer.from(raw)
}

function buildMinimalPdfBuffer(): Buffer {
    return Buffer.from(
        "%PDF-1.4\n" +
            "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n" +
            "2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n" +
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>\nendobj\n" +
            "trailer\n<< /Root 1 0 R >>\n%%EOF\n",
        "utf8",
    )
}

function topnavTarget(page: Page) {
    return page.locator("#workspace-topbar-tasks-trigger")
}

async function expectCurvedFlight(
    page: Page,
    expectedOrigin: Point,
    expectedTarget: Point,
    triggerAction: () => Promise<void>,
    options?: {
        originTolerancePx?: number
        expectReducedMotion?: boolean
    },
) {
    const captured = await recordNavDeliveryFlight(page, triggerAction, {
        timeoutMs: 8_000,
    })
    assertBezierTrajectory(captured, {
        expectedOrigin,
        expectedTarget,
        originTolerancePx: options?.originTolerancePx ?? 28,
        targetTolerancePx: 20,
        minChordDeviationPx: 15,
        expectReducedMotion: options?.expectReducedMotion,
    })
    if (!options?.expectReducedMotion) {
        expect(captured.pulseSeen).toBe(true)
    }
    return captured
}

async function stubMasterDataPageRoutes(mock: TaskCenterMock): Promise<void> {
    const now = Math.floor(Date.now() / 1000)
    await mock.on("GET", /^\/account\/regions$/, async (_route, ctx) => {
        await ctx.fulfillJson([])
    })
    await mock.on("GET", /^\/admin\/product-categories$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "cat-1",
                    category_code: "TEA",
                    name: "茶叶",
                    product_kind: "GOODS",
                    status: "active",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/product-brands$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "brand-1",
                    brand_code: "SF",
                    name: "狮峰",
                    status: "active",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/suppliers$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "sup-1",
                    supplier_no: "SUP-001",
                    party_id: "party-sup-1",
                    party_no: "P-001",
                    legal_name: "杭州测试供应商有限公司",
                    short_name: "杭供",
                    status: "active",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/suppliers\/[^/]+$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            id: "sup-1",
            supplier_no: "SUP-001",
            party_id: "party-sup-1",
            legal_name: "杭州测试供应商有限公司",
            short_name: "杭供",
            status: "active",
            version: 1,
            created_at: now,
        })
    })
    await mock.on("GET", /^\/admin\/unit-of-measures$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "uom-1",
                    code: "BOX",
                    name: "盒",
                    symbol: "盒",
                    status: "active",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/sellable-skus$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "sku-1",
                    sku_id: "sku-1",
                    sku_no: "SKU-001",
                    product_id: "prod-1",
                    product_no: "SPU-001",
                    product_name: "西湖龙井礼盒",
                    name: "西湖龙井礼盒",
                    specification: "250g/盒",
                    product_kind: "GOODS",
                    category_id: "cat-1",
                    category_name: "茶叶",
                    brand_id: "brand-1",
                    brand_name: "狮峰",
                    unit: "BOX",
                    unit_name: "盒",
                    sales_price_gross: "198.00",
                    market_price: "258.00",
                    supplier_count: 1,
                    status: "active",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 20,
        })
    })
    await mock.on("GET", /^\/admin\/products$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "prod-1",
                    product_no: "SPU-001",
                    name: "西湖龙井礼盒",
                    product_kind: "GOODS",
                    category_id: "cat-1",
                    category_name: "茶叶",
                    brand_id: "brand-1",
                    brand_name: "狮峰",
                    status: "active",
                    listing_status: "LISTED",
                    sku_count: 1,
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/skus$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "sku-1",
                    sku_no: "SKU-001",
                    product_id: "prod-1",
                    name: "西湖龙井礼盒",
                    specification: "250g/盒",
                    unit: "BOX",
                    status: "active",
                    version: 1,
                },
            ],
            total: 1,
            page: 1,
            page_size: 100,
        })
    })
    await mock.on("GET", /^\/admin\/supplier-offerings$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "off-1",
                    sku_id: "sku-1",
                    sku_no: "SKU-001",
                    sku_name: "西湖龙井礼盒",
                    product_name: "西湖龙井礼盒",
                    supplier_id: "sup-1",
                    supplier_name: "杭州测试供应商有限公司",
                    supplier_sku_code: "SUP-SKU-001",
                    source_type: "MANUAL",
                    status: "ACTIVE",
                    current_revision_no: 1,
                    dropship_supply_price_gross: "95.00",
                    bulk_supply_price_gross: "85.00",
                    input_tax_rate: "0.13",
                    bulk_minimum_order_quantity: "10",
                    product_capabilities: [],
                    valid_from: "2026-01-01",
                    valid_to: null,
                    availability_status: "AVAILABLE",
                    available_quantity: "100",
                    availability_version: 1,
                    unit_code: "BOX",
                    version: 1,
                    created_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 50,
            scope_version: "mock-off-v1",
        })
    })
    await mock.on("GET", /^\/admin\/(?:salespeople|procurement-people|business-people)(?:\/selected)?$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [],
            total: 0,
            page: 1,
            page_size: 20,
            scope_version: "mock-people-v1",
            as_of: new Date().toISOString(),
            empty_reason: null,
        })
    })
    await mock.on("GET", /^\/admin\/org-units$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            version: 1,
            units: [],
            memberships: [],
            management: [],
            people: [],
            roles: [],
            scope_version: "mock-org-v1",
            as_of: new Date().toISOString(),
            empty_reason: null,
            scope_summary: "Mock org",
            ownership_basis: "org_unit",
        })
    })
    await mock.on("GET", /^\/admin\/(?:customers(?:\/all-authorized)?|customer-options)$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "cust-1",
                    party_id: "party-cust-1",
                    legal_name: "贝塞尔客户公司",
                    short_name: "贝塞尔客户",
                    customer_no: "C-001",
                    status: "active",
                    owner_user_id: "user-admin",
                    owner_user_name: "系统管理员",
                    collaborator_count: 0,
                    scope_tags: ["assigned"],
                    version: 1,
                    created_at: now,
                    updated_at: now,
                },
            ],
            total: 1,
            page: 1,
            page_size: 20,
            scope_version: "mock-cust-v1",
            scope_summary: "Mock customer scope",
            as_of: new Date().toISOString(),
            ownership_basis: "customer_assignment_owner",
            empty_reason: null,
            owner_options: [{ value: "user-admin", label: "系统管理员" }],
        })
    })
}

test("[F2-T1-01] DATA_TRANSFER export (product_pool_excel) inside /master-data/sellable-items launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await page.goto("/master-data/sellable-items")
        const frame = workPage(page)
        const exportTrigger = frame.locator("#master-data-sellable-items-list-export")
        await expect(exportTrigger).toBeVisible(VISIBLE)
        await exportTrigger.click()

        const internalExport = frame.locator("#master-data-sellable-items-export-internal")
        await expect(internalExport).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(internalExport)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await internalExport.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-02] DATA_TRANSFER export (sales_orders) inside /sales/orders launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        await mock.on("GET", /^\/admin\/sales-orders$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                items: [
                    {
                        id: "so-1",
                        order_no: "SO-001",
                        business_type: "GOODS_SERVICE",
                        origin_system: "ERP",
                        customer_id: "cust-1",
                        customer_name: "贝塞尔客户公司",
                        commercial_status: "DRAFT",
                        review_status: "NOT_SUBMITTED",
                        fulfillment_progress: "NOT_STARTED",
                        collection_progress: "NOT_COLLECTED",
                        invoice_progress: "NOT_INVOICED",
                        close_status: "OPEN",
                        version: 1,
                        created_at: now,
                        updated_at: now,
                        owner_user_id: "user-admin",
                        owner_user_name: "系统管理员",
                        stage: { code: "draft", label: "草稿", tone: "neutral" },
                    },
                ],
                total: 1,
                page: 1,
                page_size: 20,
                scope_version: "mock-so-v1",
                policy_version: 1,
                organization_version: 1,
                scope_summary: "Mock sales orders",
                as_of: new Date().toISOString(),
                ownership_basis: "document_sales_owner",
                empty_reason: null,
                owner_options: [{ value: "user-admin", label: "系统管理员" }],
            })
        })

        await page.goto("/sales/orders")
        const btn = workPage(page).locator("#sales-orders-list-header-export")
        await expect(btn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(btn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await btn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-03] DATA_TRANSFER export (master_data) inside /master-data/products launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await page.goto("/master-data/products")
        const btn = workPage(page).locator("#master-data-products-list-export")
        await expect(btn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(btn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await btn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-04] DATA_TRANSFER preview import (inquiry_preview) inside /sales/inquiries/[id] launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        await mock.on("GET", /^\/admin\/sales-inquiries\/inq-1$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                id: "inq-1",
                version: 1,
                inquiry_no: "XJ-2026-001",
                customer_id: "cust-1",
                customer_name: "贝塞尔客户公司",
                sales_owner_user_id: "user-admin",
                business_org_unit_id: "org-1",
                deadline_at: 0,
                status: "draft",
                requirement_version: 0,
                feedback_round: 0,
                created_at: now,
                updated_at: now,
                draft: {
                    lines: [],
                    note: "",
                },
                requirements: [],
                feedbacks: [],
                acceptances: [],
                reinquiries: [],
                events: [],
                sales_progress: {
                    transfer_status: "not_started",
                    total_lines: 0,
                    completed_lines: 0,
                    quote_validity: "unavailable",
                    can_create_sales: false,
                },
                copied_from_inquiry_id: null,
                quantity_ledger: [],
                fee_allocations: [],
                fee_ledger: [],
                fee_statuses: [],
            })
        })
        await mock.on(
            "GET",
            /^\/admin\/sales-inquiries\/inq-1\/fee-sales$/,
            async (_route, ctx) => {
                await ctx.fulfillJson([])
            },
        )
        await mock.on(
            "GET",
            /^\/account\/data-transfers\/[^/]+\/result$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    file_name: "inquiry_preview.json",
                    content_type: "application/json; charset=utf-8",
                    content_base64: Buffer.from(
                        JSON.stringify({
                            expected_version: 1,
                            preview_id: "prev-1",
                            template_version: "1",
                            input_fingerprint: "fp-1",
                            data: { lines: [], note: "" },
                            errors: [],
                            merges: [],
                            expires_at: now + 3600,
                        }),
                        "utf8",
                    ).toString("base64"),
                })
            },
        )

        const xlsxBuffer = await buildXlsxBuffer(
            "商品需求",
            ["SKU编码", "商品名称", "规格", "单位", "需求数量", "销售价", "需求备注", "单位编码"],
            [["SKU-001", "西湖龙井礼盒", "250g/盒", "盒", "10", "198", "", "BOX"]],
        )

        await page.goto("/sales/inquiries/inq-1")
        const frame = workPage(page)
        const importTrigger = frame.locator("#sales-inquiry-detail-import")
        await expect(importTrigger).toBeVisible(VISIBLE)
        await importTrigger.click()

        await frame.locator("#sales-inquiry-import-file-input").setInputFiles({
            name: "客户选品.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        const submitBtn = frame.locator("#sales-inquiry-import-submit")
        await expect(submitBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(submitBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await submitBtn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-05] DATA_TRANSFER batch write (supply_batch) inside /procurement/supplier-offerings launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await mock.on(
            "GET",
            /^\/admin\/supplier-offerings\/delivery-templates$/,
            async (_route, ctx) => {
                await ctx.fulfillJson([])
            },
        )
        await mock.on(
            "GET",
            /^\/account\/data-transfers\/[^/]+\/result$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    file_name: "supply_batch.json",
                    content_type: "application/json; charset=utf-8",
                    content_base64: Buffer.from(
                        JSON.stringify({
                            rows: [
                                {
                                    row_id: "off-1",
                                    status: "SUCCEEDED",
                                    message: "已更新",
                                },
                            ],
                        }),
                        "utf8",
                    ).toString("base64"),
                })
            },
        )

        await page.goto("/procurement/supplier-offerings")
        const frame = workPage(page)
        const row = frame.locator('tr[data-row-id="off-1"]')
        await expect(row).toBeVisible(VISIBLE)
        await row.getByRole("checkbox").check()

        await frame.locator("#supplier-offerings-batch-availability").click()
        const submitBtn = frame.locator("#batch-supply-submit")
        await expect(submitBtn).toBeVisible(VISIBLE)
        await expect(submitBtn).toBeEnabled(VISIBLE)
        const expectedOrigin = await centerOfLocator(submitBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await submitBtn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-06] Row import PRODUCT_IMPORT inside /master-data/products launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    upload_id: "up-1",
                    object_key: "imports/up-1.xlsx",
                    part_size: 5 * 1024 * 1024,
                    total_parts: 1,
                    part_url_ttl_secs: 300,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/products\/import-uploads\/up-1\/parts\/1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    url: `${mock.apiOrigin}/mock-presigned-put/up-1/1`,
                    expires_in_secs: 300,
                })
            },
        )
        await mock.on(
            "PUT",
            /^\/mock-presigned-put\/up-1\/1$/,
            async (route) => {
                await route.fulfill({
                    status: 200,
                    headers: {
                        "access-control-allow-origin": "*",
                        "access-control-expose-headers": "etag",
                        etag: '"mock-etag-1"',
                    },
                    body: "",
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads\/up-1\/complete$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-prod-import-1",
                    task_no: "IMP-PROD-1",
                    task_family: "row_import",
                    domain_job_type: "PRODUCT_IMPORT",
                    title: "商品档案批量导入",
                    file_name: "商品导入.xlsx",
                    status: "running",
                    total_count: 1,
                })
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    status: job.status,
                    file_name: job.file_name,
                    total_count: job.total_count,
                    processed_count: 0,
                    success_count: 0,
                    skipped_count: 0,
                    failed_count: 0,
                    started_at: job.started_at,
                    finished_at: null,
                    error_summary: null,
                    version: 1,
                    created_at: job.created_at,
                })
            },
        )

        const xlsxBuffer = await buildXlsxBuffer(
            "商品",
            ["产品编码", "产品名称", "品牌", "产品类别"],
            [["SPU-NEW-1", "测试新品", "狮峰", "茶叶"]],
        )

        await page.goto("/master-data/products")
        const frame = workPage(page)
        const triggerBtn = frame.locator("#master-data-products-list-import")
        await expect(triggerBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await triggerBtn.click()
        await frame.locator("#product-import-file").setInputFiles({
            name: "商品导入.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await frame.locator("#product-import-submit").click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-07] Row import BRAND_IMPORT inside /master-data/brands launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await mock.on(
            "POST",
            /^\/admin\/product-brands\/import\/jobs$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-brand-1",
                    task_no: "IMP-BRD-1",
                    task_family: "row_import",
                    domain_job_type: "BRAND_IMPORT",
                    title: "品牌批量导入",
                    file_name: "品牌导入.xlsx",
                    status: "running",
                    total_count: 1,
                })
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    job_type: "row_import",
                    domain_job_type: "BRAND_IMPORT",
                    status: "running",
                    total_count: 1,
                    processed_count: 0,
                    success_count: 0,
                    skipped_count: 0,
                    failed_count: 0,
                    version: 1,
                    created_at: job.created_at,
                })
            },
        )

        const xlsxBuffer = await buildXlsxBuffer(
            "品牌",
            ["品牌名称", "品牌代码"],
            [["贝塞尔新品牌", "BSR"]],
        )

        await page.goto("/master-data/brands")
        const frame = workPage(page)
        const triggerBtn = frame.locator("#master-data-brands-list-import")
        await expect(triggerBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await triggerBtn.click()
        await frame.locator("#brand-import-file").setInputFiles({
            name: "品牌导入.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        await expect(frame.locator("#brand-import-submit")).toBeEnabled(VISIBLE)

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await frame.locator("#brand-import-submit").click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-08] Row import SUPPLIER_IMPORT inside /master-data/suppliers launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await mock.on(
            "POST",
            /^\/admin\/supplier-profiles\/import\/jobs$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-sup-1",
                    task_no: "IMP-SUP-1",
                    task_family: "row_import",
                    domain_job_type: "SUPPLIER_IMPORT",
                    title: "供应商批量导入",
                    file_name: "供应商导入.xlsx",
                    status: "running",
                    total_count: 1,
                })
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    job_type: "row_import",
                    domain_job_type: "SUPPLIER_IMPORT",
                    status: "running",
                    total_count: 1,
                    processed_count: 0,
                    success_count: 0,
                    skipped_count: 0,
                    failed_count: 0,
                    version: 1,
                    created_at: job.created_at,
                })
            },
        )

        const headers = [
            "供应商编号",
            "供应商全称",
            "联系人",
            "联系方式",
            "对公银行账号",
            "开户行",
            "供应商地址",
            "公司签约主体",
            "公司付款主体",
            "结算方式",
            "经营类目",
            "合同编号",
            "合同有效期",
            "合同文件",
            "授权书文件",
            "授权书有效期",
            "食品经营许可证",
            "供应商法人身份证",
            "发票类型",
            "发票税点",
            "供应商合作期初评分",
            "供应商评级",
            "供应商合作中评分",
        ]
        const row = Array<string>(headers.length).fill("")
        row[0] = "0000123"
        row[1] = "贝塞尔导入供应商有限公司"
        row[2] = "李四"
        row[3] = "13800138000"
        row[4] = "6222000011112222"
        row[5] = "测试银行"
        row[7] = "我方公司主体"
        row[9] = "月结"
        row[10] = "茶叶礼盒"
        row[18] = "专票"
        row[19] = "13%"

        const xlsxBuffer = await buildXlsxBuffer("供应商信息", headers, [row])

        await page.goto("/master-data/suppliers")
        const frame = workPage(page)
        const triggerBtn = frame.locator("#master-data-suppliers-list-import")
        await expect(triggerBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await triggerBtn.click()
        await frame.locator("#supplier-import-file").setInputFiles({
            name: "供应商导入.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        await expect(frame.locator("#supplier-import-submit")).toBeEnabled(VISIBLE)

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await frame.locator("#supplier-import-submit").click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T1-09] Row import CUSTOMER_IMPORT inside /sales/customers launches Bézier star (newly wired)", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        await mock.on(
            "POST",
            /^\/admin\/customers\/import\/jobs$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-cust-1",
                    task_no: "IMP-CUST-1",
                    task_family: "row_import",
                    domain_job_type: "CUSTOMER_IMPORT",
                    title: "客户档案批量导入",
                    file_name: "客户导入.xlsx",
                    status: "running",
                    total_count: 1,
                })
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    job_type: "row_import",
                    domain_job_type: "CUSTOMER_IMPORT",
                    status: "running",
                    total_count: 1,
                    processed_count: 0,
                    success_count: 0,
                    skipped_count: 0,
                    failed_count: 0,
                    version: 1,
                    created_at: job.created_at,
                })
            },
        )

        const xlsxBuffer = await buildXlsxBuffer(
            "客户",
            ["客户名称", "客户简称", "统一社会信用代码"],
            [["贝塞尔客户导入有限公司", "贝塞尔", ""]],
        )

        await page.goto("/sales/customers")
        const frame = workPage(page)
        const triggerBtn = frame.locator("#customers-directory-import")
        await expect(triggerBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await triggerBtn.click()
        await frame.locator("#customers-import-file").setInputFiles({
            name: "客户导入.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        await expect(frame.locator("#customers-import-submit")).toBeEnabled(VISIBLE)

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await frame.locator("#customers-import-submit").click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-10] Business job SUPPLIER_HEALTH_CHECK inside /supplier-api/connections/[id] launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "conn-1",
                    supplier_id: "sup-1",
                    connection_code: "CONN-001",
                    connector_type: "HTTP_JSON",
                    connector_type_label: "标准接口",
                    status: "disabled",
                    safe_references: {
                        endpoint: { state: "BOUND", alias: "ep", version: "1", visible: true },
                        credential: { state: "BOUND", alias: "cr", version: "1", visible: true },
                    },
                    technical_config_version: 1,
                    allowed_actions: ["RUN_HEALTH_CHECK", "START_CATALOG_SYNC", "ENABLE"],
                    action_blockers: [],
                    version: 1,
                    created_at: now,
                    deployment_ready: true,
                    deployment_message: "已就绪",
                    declared_capabilities: ["catalog", "order"],
                    health_records: [],
                    health_check_types: ["AUTHENTICATION"],
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/supplier-api-connections\/conn-1\/commands$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-health-1",
                    task_no: "HLT-001",
                    task_family: "business_task",
                    domain_job_type: "SUPPLIER_HEALTH_CHECK",
                    status: "running",
                })
                await ctx.fulfillJson({
                    outcome: "PROCESSING",
                    action: "RUN_HEALTH_CHECK",
                    operation_id: "op-health-1",
                    connection_version: 1,
                    job_id: job.id,
                    job_no: job.task_no,
                    audit_event_id: "audit-health-1",
                })
            },
        )

        await page.goto("/supplier-api/connections/conn-1")
        const frame = workPage(page)
        const btn = frame.locator("#supplier-api-connection-conn-1-run-health")
        await expect(btn).toBeVisible(VISIBLE)
        await expect(btn).toBeEnabled(VISIBLE)
        const expectedOrigin = await centerOfLocator(btn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await btn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-11] Business job SUPPLIER_CATALOG_SYNC inside /supplier-api/catalog launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "conn-1",
                    supplier_id: "sup-1",
                    connection_code: "CONN-001",
                    connector_type: "HTTP_JSON",
                    connector_type_label: "标准接口",
                    status: "active",
                    safe_references: {
                        endpoint: { state: "BOUND", alias: "ep", version: "1", visible: true },
                        credential: { state: "BOUND", alias: "cr", version: "1", visible: true },
                    },
                    technical_config_version: 1,
                    allowed_actions: ["RUN_HEALTH_CHECK", "START_CATALOG_SYNC"],
                    action_blockers: [],
                    version: 1,
                    created_at: now,
                    deployment_ready: true,
                    deployment_message: "已就绪",
                    declared_capabilities: ["catalog"],
                    health_records: [],
                    health_check_types: ["AUTHENTICATION"],
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1\/catalog$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                    jobs: [],
                    filters: { categories: [], brands: [] },
                    sync_mode: "FULL",
                    coverage: "COMPLETE",
                    incremental_supported: false,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1\/adoption-batches$/,
            async (_route, ctx) => {
                await ctx.fulfillJson([])
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/supplier-api-connections\/conn-1\/commands$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-sync-1",
                    task_no: "SYN-001",
                    task_family: "business_task",
                    domain_job_type: "SUPPLIER_CATALOG_SYNC",
                    title: "供应商商品目录同步",
                    status: "running",
                })
                await ctx.fulfillJson({
                    outcome: "PROCESSING",
                    action: "START_CATALOG_SYNC",
                    operation_id: "op-sync-1",
                    connection_version: 1,
                    job_id: job.id,
                    job_no: job.task_no,
                    audit_event_id: "audit-sync-1",
                })
            },
        )

        await page.goto("/supplier-api/catalog?connectionId=conn-1")
        const frame = workPage(page)
        const btn = frame.locator("#supplier-api-connections-catalog-sync")
        await expect(btn).toBeVisible(VISIBLE)
        await expect(btn).toBeEnabled(VISIBLE)
        const expectedOrigin = await centerOfLocator(btn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await btn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-12] Business job LEGACY_IMPORT inside /governance/imports launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        await mock.on(
            "GET",
            /^\/admin\/legacy-import-batches\/batch-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "batch-1",
                    batch_no: "IMP-OPEN-1",
                    source_system_id: "src-1",
                    source_system_name: "旧ERP",
                    source_object_set: "CUSTOMER",
                    baseline_date: "2026-10-01",
                    import_rule_version: "v1",
                    status: "importing",
                    total_rows: 10,
                    success_rows: 4,
                    skipped_rows: 0,
                    failed_rows: 0,
                    background_job_id: "job-leg-1",
                    version: 2,
                    created_at: now,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/legacy-import-confirmations$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    items: [
                        {
                            id: "conf-1",
                            batch_id: "batch-1",
                            confirmation_scope: "SALES",
                            status: "CONFIRMED",
                            trial_version: 1,
                            work_item_id: "wi-1",
                            work_item: {
                                work_item_id: "wi-1",
                                work_item_type: "IMPORT_BUSINESS_CONFIRMATION",
                                handler_key: "import_business_confirmation",
                                destination_workspace_id: "W18",
                                task_version: 1,
                                subject_version: 1,
                                status: "COMPLETED",
                                processing_state: "COMPLETED",
                                allowed_actions: ["VIEW"],
                                action_blockers: [],
                            },
                        },
                    ],
                    total: 1,
                    page: 1,
                    page_size: 50,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/legacy-import-batches\/batch-1\/rows$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/legacy-import-batches\/batch-1\/commands$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-leg-1",
                    task_no: "LEG-001",
                    task_family: "business_task",
                    domain_job_type: "LEGACY_IMPORT",
                    title: "期初历史数据导入",
                    status: "cancelled",
                })
                await ctx.fulfillJson({
                    action: "CANCEL_PENDING",
                    result_status: "CANCELLED",
                    batch_id: "batch-1",
                    batch_status: "cancelled",
                    batch_version: "3",
                    trial_version: "1",
                    background_job_id: job.id,
                    background_job_status: "cancelled",
                    background_job_version: "2",
                    affected_items: 6,
                    next_step: "REVIEW_RESULT",
                    audit_receipt: "rcpt-leg-1",
                })
            },
        )

        await page.goto(
            "/governance/imports?environment=PRODUCTION&batchId=batch-1&section=progress",
        )
        const frame = workPage(page)
        const cancelTrigger = frame.locator(
            "#operations-import-batch-detail-execution-cancel-pending",
        )
        await expect(cancelTrigger).toBeVisible(VISIBLE)
        await cancelTrigger.click()

        const submitBtn = frame.locator(
            "#operations-import-batch-detail-execution-cancel-submit",
        )
        await expect(submitBtn).toBeVisible(VISIBLE)
        const expectedOrigin = await centerOfLocator(submitBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await submitBtn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-13] Tier B SalesSelectionPrepareTask (create from sellable-items AND reprepare from selection detail) launches Bézier star", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        const bookDetail = {
            id: "book-bez-1",
            book_no: "XB-BEZ-1",
            customer_id: "cust-1",
            customer_name: "贝塞尔客户公司",
            form: "SINGLE_SKU",
            selection_form: "SINGLE_SKU",
            submit_mode: "BY_QUANTITY",
            source_kind: "FILTER",
            pool_filter: { q: "龙井" },
            status: "PREPARING",
            access_password_set: true,
            display_count: 0,
            removed_count: 0,
            missing_image_count: 0,
            items: [],
            tiers: [],
            version: 1,
            created_at: now,
        }

        await mock.on(
            "POST",
            /^\/admin\/sales-selection-books$/,
            async (_route, ctx) => {
                mock.upsertTask(
                    makeSelectionPrepareTask({
                        id: "book-bez-1",
                        status: "running",
                    }),
                )
                await ctx.fulfillJson(bookDetail)
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/sales-selection-books\/book-bez-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    ...bookDetail,
                    status: "PENDING_PUBLISH",
                    display_count: 1,
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/sales-selection-books\/book-bez-1\/prepare$/,
            async (_route, ctx) => {
                mock.upsertTask(
                    makeSelectionPrepareTask({
                        id: "book-bez-1",
                        status: "running",
                    }),
                )
                await ctx.fulfillJson({
                    ...bookDetail,
                    status: "PREPARING",
                    version: 2,
                })
            },
        )

        // Part A: Create from sellable-items
        await page.goto("/master-data/sellable-items")
        const frame = workPage(page)
        const launchBtn = frame.locator("#master-data-sellable-items-launch-selection")
        await expect(launchBtn).toBeVisible(VISIBLE)
        const expectedOriginCreate = await centerOfLocator(launchBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await launchBtn.click()
        const customerInput = frame.locator("#sales-selection-create-customer")
        await customerInput.click()
        await customerInput.fill("贝塞尔")
        const option = frame.getByRole("option", { name: /贝塞尔客户公司/ }).first()
        await expect(option).toBeVisible(VISIBLE)
        await option.click()
        await frame
            .locator("#sales-selection-create-access-password")
            .fill("12345678")

        await expectCurvedFlight(
            page,
            expectedOriginCreate,
            expectedTarget,
            async () => {
                await frame.locator("#sales-selection-create-submit").click()
            },
        )

        // Part B: Reprepare from selection book detail
        await page.goto("/sales/selection/book-bez-1")
        const reprepareBtn = frame.locator("#sales-selection-detail-reprepare")
        await expect(reprepareBtn).toBeVisible(VISIBLE)
        await reprepareBtn.click()

        const submitReprepare = frame.locator("#selection-reprepare-submit")
        await expect(submitReprepare).toBeVisible(VISIBLE)
        const expectedOriginReprepare = await centerOfLocator(submitReprepare)

        await expectCurvedFlight(
            page,
            expectedOriginReprepare,
            expectedTarget,
            async () => {
                await submitReprepare.click()
            },
            { originTolerancePx: 40 },
        )
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-14] Tier B ContractImport upload and CatalogAdoptionBatch configure launch Bézier stars", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)

        // Part A: ContractImport upload on /sales/contracts
        await mock.on("GET", /^\/admin\/contracts$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                scope_version: "mock-ctr-v1",
                scope_summary: "Mock contracts",
                as_of: new Date().toISOString(),
                ownership_basis: "customer_current_owner",
                empty_reason: null,
                owner_options: [],
                settlement_options: [],
                metrics: {
                    all: 0,
                    effective: 0,
                    expiring_30d: 0,
                    expired: 0,
                    terminated: 0,
                },
            })
        })
        await mock.on("GET", /^\/admin\/contract-imports$/, async (_route, ctx) => {
            await ctx.fulfillJson({ items: [], total: 0, page: 1, page_size: 20 })
        })
        await mock.on("POST", /^\/admin\/contracts\/upload$/, async (_route, ctx) => {
            const task = makeContractImportTask({
                id: "ctr-bez-1",
                status: "running",
            })
            mock.upsertTask(task)
            await ctx.fulfillJson({
                id: "ctr-bez-1",
                source_file_asset_id: "asset-ctr-1",
                version: 1,
                file_name: "contract.pdf",
                page_count: 1,
                status: "processing",
                stage: "ocr",
            })
        })
        await mock.on(
            "POST",
            /^\/admin\/contract-imports\/ctr-bez-1\/run$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "ctr-bez-1",
                    source_file_asset_id: "asset-ctr-1",
                    version: 1,
                    file_name: "contract.pdf",
                    page_count: 1,
                    status: "processing",
                    stage: "ocr",
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/contract-imports\/ctr-bez-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "ctr-bez-1",
                    source_file_asset_id: "asset-ctr-1",
                    version: 1,
                    file_name: "contract.pdf",
                    page_count: 1,
                    status: "processing",
                    stage: "ocr",
                })
            },
        )

        await page.goto("/sales/contracts")
        const frame = workPage(page)
        const uploadBtn = frame
            .getByRole("button", { name: "上传合同 PDF" })
            .first()
        await expect(uploadBtn).toBeVisible(VISIBLE)
        const expectedOriginCtr = await centerOfLocator(uploadBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        await expectCurvedFlight(page, expectedOriginCtr, expectedTarget, async () => {
            await frame.locator("#contracts-list-upload-input").setInputFiles({
                name: "contract.pdf",
                mimeType: "application/pdf",
                buffer: buildMinimalPdfBuffer(),
            })
        })

        // Part B: CatalogAdoptionBatch on /supplier-api/catalog
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    id: "conn-1",
                    supplier_id: "sup-1",
                    connection_code: "CONN-001",
                    connector_type: "HTTP_JSON",
                    connector_type_label: "标准接口",
                    status: "active",
                    safe_references: {
                        endpoint: { state: "BOUND", alias: "ep", version: "1", visible: true },
                        credential: { state: "BOUND", alias: "cr", version: "1", visible: true },
                    },
                    technical_config_version: 1,
                    allowed_actions: ["RUN_HEALTH_CHECK", "START_CATALOG_SYNC"],
                    action_blockers: [],
                    version: 1,
                    created_at: now,
                    deployment_ready: true,
                    deployment_message: "已就绪",
                    declared_capabilities: ["catalog"],
                    health_records: [],
                    health_check_types: ["AUTHENTICATION"],
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1\/catalog$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    items: [
                        {
                            id: "cat-item-1",
                            version: 1,
                            product_id: "ext-p1",
                            spec_id: "ext-s1",
                            name: "外部西湖龙井",
                            specification: "250g",
                            unit: "盒",
                            purchase_price: "90.00",
                            observed_at: now,
                            sku_id: null,
                            sku_no: null,
                            company_product_id: null,
                            offering_id: null,
                            category_id: null,
                            category_name: null,
                            brand_id: null,
                            brand_name: null,
                            description: null,
                            images: [],
                            detail_images: [],
                            availability: "AVAILABLE",
                            available_quantity: "50",
                            quantity_unbounded: false,
                            requires_identity_review: false,
                            source_fingerprint: "fp-1",
                        },
                    ],
                    total: 1,
                    can_read_cost: true,
                    page: 1,
                    page_size: 20,
                    jobs: [],
                    filters: { categories: [], brands: [] },
                    sync_mode: "FULL",
                    coverage: "COMPLETE",
                    incremental_supported: false,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/supplier-api-connections\/conn-1\/adoption-batches$/,
            async (_route, ctx) => {
                await ctx.fulfillJson([])
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/supplier-api-connections\/conn-1\/adoption-batches$/,
            async (_route, ctx) => {
                mock.upsertTask(
                    makeAdoptionBatchTask({
                        id: "adp-bez-1",
                        status: "running",
                    }),
                )
                await ctx.fulfillJson({
                    batch: {
                        id: "adp-bez-1",
                        connection_id: "conn-1",
                        status: "PREPARING",
                        selected_count: 1,
                        selection_complete: false,
                        excluded_ids: [],
                        preparation: { status: "PREPARING", completed: 0 },
                    },
                    rows: [],
                })
            },
        )

        await page.goto("/supplier-api/catalog?connectionId=conn-1")
        const row = frame.locator('tr[data-row-id="cat-item-1"]')
        await expect(row).toBeVisible(VISIBLE)
        await row.getByRole("checkbox").check()

        const configureBtn = frame.locator("#supplier-catalog-batch-configure")
        await expect(configureBtn).toBeEnabled(VISIBLE)
        const expectedOriginAdp = await centerOfLocator(configureBtn)

        await expectCurvedFlight(page, expectedOriginAdp, expectedTarget, async () => {
            await configureBtn.click()
        })
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-15] Supplier Portal (PortalShell) portal_batch delivers to portal nav AND prefers-reduced-motion: reduce", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context(), {
        session: "supplier-portal",
    })
    try {
        const now = Math.floor(Date.now() / 1000)
        let latestRowIds: string[] = []
        await mock.on("GET", /^\/supplier-portal\/offerings$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                items: [
                    {
                        id: "poff-1",
                        sku_id: "sku-1",
                        sku_no: "SKU-001",
                        name: "西湖龙井礼盒",
                        sku_name: "西湖龙井礼盒",
                        specification: "250g/盒",
                        unit_name: "盒",
                        writable: true,
                        supplier_sku_code: "SUP-SKU-001",
                        source_type: "MANUAL",
                        status: "ACTIVE",
                        version: 1,
                        current_revision_no: 1,
                        availability_status: "AVAILABLE",
                        available_quantity: "50",
                        availability_version: 1,
                        terms: {
                            dropship_supply_price_gross: "95.00",
                            bulk_supply_price_gross: "85.00",
                            input_tax_rate: "0.13",
                            bulk_minimum_order_quantity: "10",
                            product_capabilities: [],
                            valid_from: "2026-01-01",
                            valid_to: null,
                        },
                        created_at: now,
                    },
                ],
                total: 1,
                page: 1,
                page_size: 20,
            })
        })
        await mock.on(
            "POST",
            /^\/supplier-portal\/batch$/,
            async (_route, ctx) => {
                const payload = ctx.body as {
                    rows?: Array<{ row_id: string }>
                } | null
                const reqRows = Array.isArray(payload?.rows) ? payload.rows : []
                latestRowIds = reqRows.map((item) => item.row_id)
                await ctx.fulfillJson({
                    valid: true,
                    rows: reqRows.map((item) => ({
                        row_id: item.row_id,
                        status: "valid",
                        message: "校验通过",
                    })),
                })
            },
        )
        await mock.on(
            "GET",
            /^\/supplier-portal\/data-transfers\/[^/]+\/result$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    file_name: "portal_batch.json",
                    content_type: "application/json; charset=utf-8",
                    content_base64: Buffer.from(
                        JSON.stringify({
                            rows: latestRowIds.map((rowId) => ({
                                row_id: rowId,
                                status: "succeeded",
                                message: "可供情况已更新",
                            })),
                        }),
                        "utf8",
                    ).toString("base64"),
                })
            },
        )

        const fillValidPortalAvailabilityRow = async () => {
            const addRowBtn = page.locator(
                "#supplier-portal-batch-availability-add-row",
            )
            await expect(addRowBtn).toBeVisible(VISIBLE)
            await addRowBtn.click()
            const dialog = page.locator('[role="dialog"]:not([data-slot="toast"])')
            await dialog.getByLabel("公司商品编号").last().fill("SKU-001")
            await dialog
                .getByLabel("供应商订货编码")
                .last()
                .fill("SUP-SKU-001")
            await dialog.getByLabel("可供数量").last().fill("50")
            await dialog.getByLabel("报送说明").last().fill("日常库存同步")
        }

        // Portal renders directly on `page` (no iframe)
        await page.goto("/supplier-portal/offerings")
        const portalNavTarget = page.locator(
            '[data-workspace-nav="supplier-portal-tasks"]',
        )
        await expect(portalNavTarget).toBeVisible(VISIBLE)
        await expect(
            page.locator("#supplier-portal-batch-availability"),
        ).toBeVisible(VISIBLE)

        // Part A: Normal curved flight on PortalShell
        await page.locator("#supplier-portal-batch-availability").click()
        await fillValidPortalAvailabilityRow()
        const submitBtn = page.locator(
            "#supplier-portal-batch-availability-submit",
        )
        await expect(submitBtn).toBeVisible(VISIBLE)
        await expect(submitBtn).toBeEnabled(VISIBLE)
        const expectedOrigin = await centerOfLocator(submitBtn)
        const expectedTarget = await centerOfLocator(portalNavTarget)

        await expectCurvedFlight(page, expectedOrigin, expectedTarget, async () => {
            await submitBtn.click()
        })

        // Close completed Part A dialog before reopening for Part B
        await expect(
            page.locator('[role="dialog"]:not([data-slot="toast"])'),
        ).toContainText("本批可供情况已全部更新", VISIBLE)
        const closeBtn = page.locator(
            "#supplier-portal-batch-availability-close",
        )
        await expect(closeBtn).toBeEnabled(VISIBLE)
        await closeBtn.click()
        await expect(submitBtn).toHaveCount(0, VISIBLE)

        // Part B: prefers-reduced-motion: reduce
        await page.emulateMedia({ reducedMotion: "reduce" })
        await page.locator("#supplier-portal-batch-availability").click()
        await fillValidPortalAvailabilityRow()
        await expect(submitBtn).toBeVisible(VISIBLE)
        await expect(submitBtn).toBeEnabled(VISIBLE)
        const originReduced = await centerOfLocator(submitBtn)

        await expectCurvedFlight(
            page,
            originReduced,
            expectedTarget,
            async () => {
                await submitBtn.click()
            },
            { expectReducedMotion: true },
        )
    } finally {
        await mock.dispose()
    }
})

test("[F2-T2-16] Rapid multi-trigger launches preserve per-origin coords after scroll & inactive tab suppresses animation", async ({
    page,
}) => {
    const mock = await createTaskCenterMock(page.context())
    try {
        await stubMasterDataPageRoutes(mock)
        const now = Math.floor(Date.now() / 1000)
        const manyProducts = Array.from({ length: 40 }, (_, i) => ({
            id: `prod-${i + 1}`,
            product_no: `SPU-${String(i + 1).padStart(3, "0")}`,
            name: `贝塞尔滚动商品 ${i + 1}`,
            product_kind: "GOODS",
            category_id: "cat-1",
            category_name: "茶叶",
            brand_id: "brand-1",
            brand_name: "狮峰",
            status: "active",
            listing_status: "LISTED",
            sku_count: 1,
            version: 1,
            created_at: now,
        }))
        await mock.on("GET", /^\/admin\/products$/, async (_route, ctx) => {
            await ctx.fulfillJson({
                items: manyProducts,
                total: manyProducts.length,
                page: 1,
                page_size: 100,
            })
        })
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    upload_id: "up-multi-1",
                    object_key: "imports/up-multi-1.xlsx",
                    part_size: 5 * 1024 * 1024,
                    total_parts: 1,
                    part_url_ttl_secs: 300,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/products\/import-uploads\/up-multi-1\/parts\/1$/,
            async (_route, ctx) => {
                await ctx.fulfillJson({
                    url: `${mock.apiOrigin}/mock-presigned-put/up-multi-1/1`,
                    expires_in_secs: 300,
                })
            },
        )
        await mock.on(
            "PUT",
            /^\/mock-presigned-put\/up-multi-1\/1$/,
            async (route) => {
                await route.fulfill({
                    status: 200,
                    headers: {
                        "access-control-allow-origin": "*",
                        "access-control-expose-headers": "etag",
                        etag: '"mock-etag-multi"',
                    },
                    body: "",
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads\/up-multi-1\/complete$/,
            async (_route, ctx) => {
                const job = mock.upsertTask({
                    id: "job-prod-multi-1",
                    task_no: "IMP-MULTI-1",
                    task_family: "row_import",
                    domain_job_type: "PRODUCT_IMPORT",
                    status: "running",
                    total_count: 1,
                })
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    status: "running",
                    file_name: "商品导入.xlsx",
                    total_count: 1,
                    processed_count: 0,
                    success_count: 0,
                    skipped_count: 0,
                    failed_count: 0,
                    started_at: job.started_at,
                    finished_at: null,
                    error_summary: null,
                    version: 1,
                    created_at: job.created_at,
                })
            },
        )

        await page.goto("/master-data/products")
        const frame = workPage(page)
        const exportBtn = frame.locator("#master-data-products-list-export")
        const importBtn = frame.locator("#master-data-products-list-import")
        await expect(exportBtn).toBeVisible(VISIBLE)
        await expect(importBtn).toBeVisible(VISIBLE)

        // Scroll inside iframe and verify export trigger center updates accurately
        await frame.locator("html").evaluate(() => {
            const scroller =
                document.querySelector<HTMLElement>('[class*="overflow-auto"]') ??
                document.scrollingElement ??
                document.documentElement
            scroller.scrollTop = 180
        })
        const exportOrigin = await centerOfLocator(exportBtn)
        const importOrigin = await centerOfLocator(importBtn)
        const expectedTarget = await centerOfLocator(topnavTarget(page))

        // Flight 1: Export button
        const flight1 = await expectCurvedFlight(
            page,
            exportOrigin,
            expectedTarget,
            async () => {
                await exportBtn.click()
            },
        )

        // Flight 2: Rapidly trigger second distinct origin (Import button)
        const xlsxBuffer = await buildXlsxBuffer(
            "商品",
            ["产品编码", "产品名称", "品牌", "产品类别"],
            [["SPU-M1", "连发测试", "狮峰", "茶叶"]],
        )
        await importBtn.click()
        await frame.locator("#product-import-file").setInputFiles({
            name: "商品导入.xlsx",
            mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        const flight2 = await expectCurvedFlight(
            page,
            importOrigin,
            expectedTarget,
            async () => {
                await frame.locator("#product-import-submit").click()
            },
        )
        expect(
            Math.hypot(
                flight1.origin.x - flight2.origin.x,
                flight1.origin.y - flight2.origin.y,
            ),
        ).toBeGreaterThan(10)

        // Part B: Inactive tab suppression (animate: false when source iframe is inactive)
        // Switch via WorkspaceSidebarNav brand-home link (#workspace-sidebar-brand-home) which opens/activates /workspace tab
        await page.locator("#workspace-sidebar-brand-home").click()
        await expect(page).toHaveURL(/\/workspace/, VISIBLE)
        await expect(page.locator('[role="tab"]')).toHaveCount(2, VISIBLE)
        await expect(
            page.locator('iframe[data-workspace-frame][data-workspace-active="false"]'),
        ).toHaveCount(1, VISIBLE)

        // Install MutationObserver on host before dispatching delivery from inactive iframe
        const dispatchedFromInactive = await page.evaluate(() => {
            const starSelector =
                '#nav-delivery-active-star, [data-slot="nav-delivery-star"]'
            const win = window as Window & {
                __inactiveTabStarWatch?: {
                    seenCount: number
                    cleanup: () => void
                }
                erpWorkspaceHost?: {
                    deliver: (
                        source: Window,
                        request: {
                            kind: string
                            origin: { x: number; y: number }
                            task?: { id: string; jobNo: string }
                        },
                    ) => void
                }
            }
            win.__inactiveTabStarWatch?.cleanup()
            const state = {
                seenCount: document.querySelectorAll(starSelector).length,
                cleanup: () => {},
            }
            const observer = new MutationObserver(() => {
                if (document.querySelector(starSelector)) {
                    state.seenCount += 1
                }
            })
            observer.observe(document.body, {
                childList: true,
                subtree: true,
                attributes: true,
                attributeFilter: ["id", "data-slot"],
            })
            state.cleanup = () => observer.disconnect()
            win.__inactiveTabStarWatch = state

            const frames = Array.from(
                document.querySelectorAll<HTMLIFrameElement>(
                    "iframe[data-workspace-frame]",
                ),
            )
            const inactive = frames.find(
                (f) => f.getAttribute("data-workspace-active") !== "true",
            )
            if (!inactive?.contentWindow || !win.erpWorkspaceHost) {
                return false
            }
            win.erpWorkspaceHost.deliver(inactive.contentWindow, {
                kind: "background-task",
                origin: { x: 400, y: 120 },
                task: { id: "inactive-tab-task-1", jobNo: "BG-INACT-1" },
            })
            return true
        })
        expect(dispatchedFromInactive).toBe(true)

        // Wait >=200ms and several rAF ticks to ensure no async/React-scheduled star appears
        await page.waitForTimeout(220)
        const starWatchResult = await page.evaluate(
            () =>
                new Promise<{ seenCount: number; currentCount: number }>(
                    (resolve) => {
                        const finish = () => {
                            const win = window as Window & {
                                __inactiveTabStarWatch?: {
                                    seenCount: number
                                    cleanup: () => void
                                }
                            }
                            const seenCount =
                                win.__inactiveTabStarWatch?.seenCount ?? 0
                            win.__inactiveTabStarWatch?.cleanup()
                            delete win.__inactiveTabStarWatch
                            const currentCount = document.querySelectorAll(
                                '#nav-delivery-active-star, [data-slot="nav-delivery-star"]',
                            ).length
                            resolve({ seenCount, currentCount })
                        }
                        requestAnimationFrame(() =>
                            requestAnimationFrame(() =>
                                requestAnimationFrame(finish),
                            ),
                        )
                    },
                ),
        )
        expect(starWatchResult.seenCount).toBe(0)
        expect(starWatchResult.currentCount).toBe(0)
        // Ensure mocked task toast/state does not break host shell
        mock.upsertTask(makeExportTask({ id: "inactive-check", status: "running" }))
    } finally {
        await mock.dispose()
    }
})

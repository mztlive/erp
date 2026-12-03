/**
 * [浏览器模拟覆盖] F3–F7 分任务类型进行中、结果展示与防错引导测试（32 条）。
 * 使用 `e2e/helpers/task-center-mock.ts` 替换 API 与 SSE，仅用于校验前端展示、
 * 语义引导与交互守卫；不计入真实数据库或后端权限验收。
 */
import { createRequire } from "node:module"
import type { CellValue } from "../../erp-client/node_modules/exceljs"

import {
    expect,
    test,
    type Download,
    type Locator,
    type Page,
} from "../helpers/test"
import {
    createTaskCenterMock,
    makeAdoptionBatchTask,
    makeBatchWriteTask,
    makeBusinessTask,
    makeContractImportTask,
    makeExportTask,
    makePreviewImportTask,
    makeRowImportTask,
    makeSelectionPrepareTask,
    type BusinessEffectStatus,
    type TaskCenterMock,
    type TaskCenterSource,
    type TaskCenterStatus,
    type TaskFamily,
} from "../helpers/task-center-mock"
import { workPage } from "../helpers/workspace-page"

const UI_TIMEOUT = 20_000

const activeMocks: TaskCenterMock[] = []

test.afterEach(async () => {
    while (activeMocks.length > 0) {
        const mock = activeMocks.pop()
        if (mock) await mock.dispose()
    }
})

function registerMock(mock: TaskCenterMock): TaskCenterMock {
    activeMocks.push(mock)
    return mock
}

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

function toAutomationIdSegment(value: unknown): string {
    let normalized: string
    try {
        normalized = String(value ?? "")
            .normalize("NFKD")
            .toLowerCase()
            .replace(/[\u0300-\u036f]/g, "")
    } catch {
        return "item"
    }
    return (
        normalized.replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "item"
    )
}

function taskCard(page: Page, taskId: string): Locator {
    return page.locator(
        `#workspace-task-card-${toAutomationIdSegment(taskId)}`,
    )
}

async function openTasksPopover(page: Page): Promise<Locator> {
    const trigger = page.locator("#workspace-topbar-tasks-trigger")
    await expect(trigger).toBeVisible({ timeout: UI_TIMEOUT })
    const popover = page.locator("#workspace-tasks-popover")
    if (!(await popover.isVisible().catch(() => false))) {
        await trigger.click()
    }
    await expect(popover).toBeVisible({ timeout: UI_TIMEOUT })
    return popover
}

async function expectCardContract(
    card: Locator,
    expected: {
        id: string
        source: TaskCenterSource
        family: TaskFamily
        status: TaskCenterStatus
        effect: BusinessEffectStatus
    },
): Promise<void> {
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT })
    await expect(card).toHaveAttribute("data-task-id", expected.id)
    await expect(card).toHaveAttribute("data-task-source", expected.source)
    await expect(card).toHaveAttribute("data-task-family", expected.family)
    await expect(card).toHaveAttribute("data-task-status", expected.status)
    await expect(card).toHaveAttribute(
        "data-business-effect",
        expected.effect,
    )
}

async function readDownloadText(download: Download): Promise<string> {
    const stream = await download.createReadStream()
    if (!stream) return ""
    const chunks: Buffer[] = []
    for await (const chunk of stream) {
        chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk))
    }
    return Buffer.concat(chunks).toString("utf8")
}

async function stubSellablePoolRoutes(mock: TaskCenterMock): Promise<void> {
    await mock.on("GET", /^\/admin\/sellable-skus\/?$/, async (_route, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "sku-pool-1",
                    sku_no: "SKU-POOL-001",
                    name: "测试商品甲",
                    specification_signature: "500g/盒",
                    brand_name: "测试品牌",
                    category_name: "默认分类",
                    sales_visible_price_gross: "49.00",
                    bulk_price_gross: "42.00",
                    bulk_min_quantity: "10",
                    market_price: "69.00",
                    supplier_count: 1,
                    version: 1,
                },
            ],
            total: 1,
            page: 1,
            page_size: 20,
        })
    })
    for (const prefix of [
        /^\/admin\/brands\/?$/,
        /^\/admin\/product-categories\/?$/,
        /^\/admin\/suppliers\/?$/,
    ]) {
        await mock.on("GET", prefix, async (_route, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
            })
        })
    }
}

async function stubSalesInquiryDetailRoutes(
    mock: TaskCenterMock,
    inquiryId = "inq-1",
): Promise<void> {
    await mock.on("GET", /^\/account\/regions\/?$/, async (_route, ctx) => {
        await ctx.fulfillJson([])
    })
    await mock.on(
        "GET",
        new RegExp(`^/admin/sales-inquiries/${inquiryId}/fee-sales/?$`),
        async (_route, ctx) => {
            await ctx.fulfillJson([])
        },
    )
    await mock.on(
        "GET",
        new RegExp(`^/admin/sales-inquiries/${inquiryId}/?$`),
        async (_route, ctx) => {
            await ctx.fulfillJson({
                id: inquiryId,
                version: 1,
                inquiry_no: "XJ-2026-001",
                customer_id: "cust-1",
                customer_name: "演示客户有限公司",
                sales_owner_user_id: "u-admin",
                business_org_unit_id: "org-1",
                deadline_at: 0,
                status: "draft",
                requirement_version: 0,
                feedback_round: 0,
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
        },
    )
}

test.describe("F3 Exports Display & Next-Step Guidance (6 tests)", () => {
    test("F3.1 running export displays stage label without misleading 0/1 row count and states none_readonly", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-running",
                        status: "running",
                        transfer_kind: "product_pool_excel",
                        title: "商品池导出",
                        stage: "generating",
                        stage_label: "正在生成导出文件",
                        business_effect_status: "none_readonly",
                        total_count: 1,
                        processed_count: 0,
                        target_route: "/master-data/sellable-items",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f3-exp-running")
        await expectCardContract(card, {
            id: "f3-exp-running",
            source: "background_job",
            family: "export",
            status: "running",
            effect: "none_readonly",
        })
        await expect(card).toContainText("正在生成导出文件")
        await expect(card).toContainText(/只读|不影响业务数据|不修改业务/)
        await expect(card).not.toContainText(/0\s*\/\s*1\s*行/)
        expect(mock.getTask("f3-exp-running")?.business_effect_status).toBe(
            "none_readonly",
        )
    })

    test("F3.2 completed export shows expiry time, triggers download and exposes target_route deep link", async ({
        page,
    }) => {
        const expiresAt = Math.floor(Date.now() / 1000) + 3 * 24 * 60 * 60
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-done",
                        status: "succeeded",
                        transfer_kind: "sales_orders",
                        title: "销售单导出",
                        file_name: "销售单导出.csv",
                        stage: "completed",
                        stage_label: "导出文件已就绪",
                        business_effect_status: "none_readonly",
                        can_download: true,
                        result_expires_at: expiresAt,
                        target_route: "/sales/orders",
                    }),
                ],
            }),
        )
        const csvText = "销售单号,客户,金额\nSO-2026-01,演示客户,1200.00\n"
        mock.setTransferResult("f3-exp-done", {
            file_name: "销售单导出.csv",
            content_type: "text/csv; charset=utf-8",
            content_base64: Buffer.from(csvText, "utf8").toString("base64"),
            metadata: { row_count: 1 },
        })

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f3-exp-done")
        await expectCardContract(card, {
            id: "f3-exp-done",
            source: "background_job",
            family: "export",
            status: "succeeded",
            effect: "none_readonly",
        })
        await expect(card).toContainText(/有效期|保留至|过期/)
        const downloadButton = card
            .getByRole("button", { name: /下载/ })
            .first()
        await expect(downloadButton).toBeVisible()
        await expect(
            card.locator('a[href="/sales/orders"]').or(
                card.getByRole("button", { name: /打开|前往|查看来源/ }),
            ),
        ).toBeVisible()

        const [download] = await Promise.all([
            page.waitForEvent("download"),
            downloadButton.click(),
        ])
        expect(download.suggestedFilename()).toBe("销售单导出.csv")
        expect(await readDownloadText(download)).toContain("SO-2026-01")
    })

    test("F3.3 expired export disables download and guides re-export", async ({
        page,
    }) => {
        const pastEpoch = Math.floor(Date.now() / 1000) - 60 * 60
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-expired",
                        status: "succeeded",
                        transfer_kind: "product_pool_excel",
                        title: "商品池导出",
                        file_name: "过期商品池.xlsx",
                        stage: "expired",
                        stage_label: "导出文件已过期",
                        business_effect_status: "none_readonly",
                        can_download: false,
                        result_expires_at: pastEpoch,
                        target_route: "/master-data/sellable-items",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f3-exp-expired")
        await expectCardContract(card, {
            id: "f3-exp-expired",
            source: "background_job",
            family: "export",
            status: "succeeded",
            effect: "none_readonly",
        })
        await expect(card).toContainText(/已过期|不可用|失效/)
        await expect(card).toContainText(/重新.*导出|返回/)

        const downloadControl = card.getByRole("button", { name: /下载/ })
        if ((await downloadControl.count()) > 0) {
            await expect(downloadControl.first()).toBeDisabled()
        }
    })

    test("F3.4 failed export shows clear failure reason and retry guidance", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-failed",
                        status: "failed",
                        transfer_kind: "profit_loss",
                        title: "实际盈亏导出",
                        stage: "failed",
                        stage_label: "导出生成失败",
                        business_effect_status: "none_readonly",
                        can_download: false,
                        error_summary: "导出数据量超限，请缩小筛选范围后重试",
                        target_route: "/analytics/profit-loss",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f3-exp-failed")
        await expectCardContract(card, {
            id: "f3-exp-failed",
            source: "background_job",
            family: "export",
            status: "failed",
            effect: "none_readonly",
        })
        await expect(card).toContainText(
            "导出数据量超限，请缩小筛选范围后重试",
        )
        await expect(card).toContainText(/重新.*导出|重试|缩小/)
        await expect(card.getByRole("button", { name: /下载/ })).toHaveCount(0)
    })

    test("F3.5 duplicate export prevention or warning when active export of same transfer_kind is running", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-active-pool",
                        status: "running",
                        transfer_kind: "product_pool_excel",
                        title: "商品池导出",
                        stage_label: "正在生成商品池 Excel",
                        target_route: "/master-data/sellable-items",
                    }),
                ],
            }),
        )
        await stubSellablePoolRoutes(mock)

        await page.goto("/master-data/sellable-items")
        const frame = workPage(page)
        const exportBtn = frame.locator(
            "#master-data-sellable-items-list-export",
        )
        await expect(exportBtn).toBeVisible({ timeout: UI_TIMEOUT })
        await exportBtn.click()
        const externalItem = frame.locator(
            "#master-data-sellable-items-export-external",
        )
        if (await externalItem.isVisible().catch(() => false)) {
            await externalItem.click()
        }

        const duplicatePosts = mock.requests.filter(
            (req) =>
                req.method === "POST" &&
                req.pathname === "/account/data-transfers" &&
                (req.body as { kind?: string } | undefined)?.kind ===
                    "product_pool_excel",
        )
        expect(duplicatePosts).toHaveLength(0)

        await openTasksPopover(page)
        const card = taskCard(page, "f3-exp-active-pool")
        await expect(card).toBeVisible()
        await expect(card).toContainText(/正在生成|进行中/)
    })

    test("F3.6 export triggered in one tab completes via SSE while in another tab and permits download", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f3-exp-cross-tab",
                        status: "running",
                        transfer_kind: "product_pool_excel",
                        title: "商品池导出",
                        file_name: "跨标签商品池.xlsx",
                        stage_label: "正在导出商品池",
                        can_download: false,
                        target_route: "/master-data/sellable-items",
                    }),
                ],
            }),
        )
        mock.setTransferResult("f3-exp-cross-tab", {
            file_name: "跨标签商品池.xlsx",
            content_type:
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            content_base64: Buffer.from("mock-xlsx-payload", "utf8").toString(
                "base64",
            ),
        })
        await mock.on("GET", /^\/admin\/sales-orders\/?$/, async (_r, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
            })
        })

        await page.goto("/master-data/sellable-items")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        // 用户切到另一个业务页签
        await page.goto("/sales/orders")
        await expect(
            page.locator("#workspace-topbar-tasks-trigger"),
        ).toBeVisible({ timeout: UI_TIMEOUT })

        mock.transitionTask(
            "f3-exp-cross-tab",
            {
                status: "succeeded",
                is_active: false,
                can_download: true,
                stage: "completed",
                stage_label: "导出文件已就绪",
                result_expires_at: Math.floor(Date.now() / 1000) + 24 * 60 * 60,
            },
            { pushSse: true, topics: ["jobs"] },
        )

        await openTasksPopover(page)
        const card = taskCard(page, "f3-exp-cross-tab")
        await expectCardContract(card, {
            id: "f3-exp-cross-tab",
            source: "background_job",
            family: "export",
            status: "succeeded",
            effect: "none_readonly",
        })
        const [download] = await Promise.all([
            page.waitForEvent("download"),
            card.getByRole("button", { name: /下载/ }).first().click(),
        ])
        expect(download.suggestedFilename()).toBe("跨标签商品池.xlsx")
    })
})

test.describe("F4 Preview Imports & ContractImport (7 tests)", () => {
    test("F4.1 inquiry_preview review_pending explicitly states business not yet applied and guides to confirm", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "f4-inq-prev",
                        status: "review_pending",
                        transfer_kind: "inquiry_preview",
                        title: "询价明细预览解析",
                        business_effect_status: "not_yet_applied",
                        stage: "ready_for_confirm",
                        stage_label: "预览已就绪，待核对确认",
                        target_route: "/sales/inquiries/inq-1",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f4-inq-prev")
        await expectCardContract(card, {
            id: "f4-inq-prev",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/尚未生效|未生效|未写入/)
        await expect(card).not.toContainText("已完成")
        await expect(card).toContainText(/去核对并确认|核对并确认|继续核对/)
    })

    test("F4.2 inquiry_creation_preview and supplier_quote_preview review_pending show unapplied state and next-step links", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "f4-inq-create",
                        transfer_kind: "inquiry_creation_preview",
                        title: "新建询价单文件预览",
                        status: "review_pending",
                        business_effect_status: "not_yet_applied",
                        target_route: "/sales/inquiries/new",
                    }),
                    makePreviewImportTask({
                        id: "f4-quote-prev",
                        transfer_kind: "supplier_quote_preview",
                        title: "供应商报价导入预览",
                        status: "review_pending",
                        business_effect_status: "not_yet_applied",
                        target_route:
                            "/procurement/inquiries/inq-9?task_id=task-9",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const createCard = taskCard(page, "f4-inq-create")
        await expectCardContract(createCard, {
            id: "f4-inq-create",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(createCard).toContainText(/尚未生效|未生效|未写入/)
        await expect(createCard).toContainText(/核对|确认/)

        const quoteCard = taskCard(page, "f4-quote-prev")
        await expectCardContract(quoteCard, {
            id: "f4-quote-prev",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(quoteCard).toContainText(/尚未生效|未生效|未登记/)
        await expect(quoteCard).toContainText(/核对|确认/)
    })

    test("F4.3 ContractImport progresses through OCR/AI stages to review_pending and post-confirm fully_applied", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeContractImportTask({
                        id: "f4-ctr-1",
                        source: "contract_import",
                        status: "running",
                        stage: "ocr",
                        stage_label: "正在执行 PDF OCR 识别",
                        business_effect_status: "not_yet_applied",
                        target_route: "/sales/contracts/import/f4-ctr-1",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        await openTasksPopover(page)

        const card = taskCard(page, "f4-ctr-1")
        await expectCardContract(card, {
            id: "f4-ctr-1",
            source: "contract_import",
            family: "preview_import",
            status: "running",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText("正在执行 PDF OCR 识别")

        mock.transitionTask(
            "f4-ctr-1",
            {
                stage: "ai_extract",
                stage_label: "正在 AI 提取合同关键条款",
            },
            { pushSse: true },
        )
        await expect(card).toContainText("正在 AI 提取合同关键条款", {
            timeout: UI_TIMEOUT,
        })

        mock.transitionTask(
            "f4-ctr-1",
            {
                status: "review_pending",
                is_active: false,
                stage: "preparing_review",
                stage_label: "识别完成，待核对确认",
                business_effect_status: "not_yet_applied",
                resume_state: "ready",
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f4-ctr-1",
            source: "contract_import",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/尚未生效|待.*核对确认/)

        mock.transitionTask(
            "f4-ctr-1",
            {
                status: "succeeded",
                is_active: false,
                needs_attention: false,
                stage: "confirmed",
                stage_label: "合同已确认归档生效",
                business_effect_status: "fully_applied",
                resume_state: "confirmed",
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f4-ctr-1",
            source: "contract_import",
            family: "preview_import",
            status: "succeeded",
            effect: "fully_applied",
        })
        await expect(card).toContainText(/已生效|已确认/)

        // 回归校验（Probe 3B）：/sales/contracts 已挂载且无 ?upload=1 时，
        // 从顶部任务盒点击“去核对并确认”须将 iframe 更新为 /sales/contracts?upload=1 并打开弹窗；
        // 关闭弹窗后清除 upload 参数，再次点击仍能重新打开。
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
        mock.upsertTask(
            makeContractImportTask({
                id: "f4-ctr-inplace",
                source: "contract_import",
                status: "review_pending",
                is_active: false,
                stage: "preparing_review",
                stage_label: "识别完成，待核对确认",
                business_effect_status: "not_yet_applied",
                target_route: "/sales/contracts",
            }),
        )

        await page.goto("/sales/contracts")
        const contractsFrame = workPage(page)
        await expect(
            contractsFrame.getByRole("heading", { name: /^合同$/ }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(contractsFrame.getByRole("dialog")).toHaveCount(0)

        const activeFramePath = () =>
            page
                .locator('iframe[data-workspace-active="true"]')
                .evaluate((el) => {
                    const loc = (el as HTMLIFrameElement).contentWindow?.location
                    return loc ? `${loc.pathname}${loc.search}` : ""
                })

        for (let attempt = 0; attempt < 2; attempt++) {
            await openTasksPopover(page)
            const inplaceCard = taskCard(page, "f4-ctr-inplace")
            await expect(inplaceCard).toBeVisible({ timeout: UI_TIMEOUT })
            await inplaceCard
                .getByRole("button", { name: /去核对并确认/ })
                .click()

            const uploadDialog = contractsFrame.getByRole("dialog", {
                name: /^导入合同/,
            })
            await expect(uploadDialog).toBeVisible({ timeout: UI_TIMEOUT })
            await expect
                .poll(activeFramePath, { timeout: UI_TIMEOUT })
                .toBe("/sales/contracts?upload=1")

            await contractsFrame.locator("#card-contracts-upload-cancel").click()
            await expect(uploadDialog).toBeHidden({ timeout: UI_TIMEOUT })
            await expect
                .poll(activeFramePath, { timeout: UI_TIMEOUT })
                .toBe("/sales/contracts")
        }

        // 回归校验（Probe 1B）：已带查询筛选条件挂载 /sales/contracts?q=abc&metric=effective 时，
        // 连续两轮从顶部任务盒点击“去核对并确认”须保留现有筛选条件并追加 upload=1；
        // 关闭弹窗后仅清除 upload=1，保留 q=abc&metric=effective 且不泄漏 includeDescendants=0。
        await page.goto("/sales/contracts?q=abc&metric=effective")
        const filteredFrame = workPage(page)
        await expect(
            filteredFrame.getByRole("heading", { name: /^合同$/ }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(filteredFrame.getByRole("dialog")).toHaveCount(0)

        for (let attempt = 0; attempt < 2; attempt++) {
            await openTasksPopover(page)
            const inplaceCard = taskCard(page, "f4-ctr-inplace")
            await expect(inplaceCard).toBeVisible({ timeout: UI_TIMEOUT })
            await inplaceCard
                .getByRole("button", { name: /去核对并确认/ })
                .click()

            const uploadDialog = filteredFrame.getByRole("dialog", {
                name: /^导入合同/,
            })
            await expect(uploadDialog).toBeVisible({ timeout: UI_TIMEOUT })
            await expect
                .poll(activeFramePath, { timeout: UI_TIMEOUT })
                .toBe("/sales/contracts?q=abc&metric=effective&upload=1")

            await filteredFrame.locator("#card-contracts-upload-cancel").click()
            await expect(uploadDialog).toBeHidden({ timeout: UI_TIMEOUT })
            await expect
                .poll(activeFramePath, { timeout: UI_TIMEOUT })
                .toBe("/sales/contracts?q=abc&metric=effective")
        }
    })

    test("F4.4 non-blocking dialog handoff lets user close dialog while preview runs and resume from topnav box", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context()),
        )
        await stubSalesInquiryDetailRoutes(mock, "inq-1")
        mock.setTransferResult("f4-handoff", {
            file_name: "inquiry_preview.json",
            content_type: "application/json; charset=utf-8",
            content_base64: Buffer.from(
                JSON.stringify({
                    expected_version: 1,
                    preview_id: "prev-f4-handoff",
                    input_fingerprint: "fp-f4-handoff",
                    data: { lines: [], note: "" },
                    errors: [],
                    merges: [],
                }),
                "utf8",
            ).toString("base64"),
        })
        await mock.on("POST", /^\/account\/data-transfers\/?$/, async (_r, ctx) => {
            const created = mock.upsertTask(
                makePreviewImportTask({
                    id: "f4-handoff",
                    status: "running",
                    transfer_kind: "inquiry_preview",
                    business_effect_status: "not_yet_applied",
                    stage: "parsing",
                    stage_label: "正在后台解析询价表格",
                    target_route: "/sales/inquiries/inq-1",
                    detail_meta: {
                        inquiry_id: "inq-1",
                        inquiry_no: "XJ-2026-001",
                    },
                }),
            )
            await ctx.fulfillJson({
                id: created.id,
                job_no: created.task_no,
                status: "running",
                processed_count: 0,
                total_count: 20,
                finished_at: null,
                result_file_asset_id: null,
            })
        })

        const xlsxBuffer = await buildXlsxBuffer(
            "商品需求",
            ["SKU编码", "商品名称", "规格", "单位", "需求数量", "销售价", "需求备注", "单位编码"],
            [["SKU-001", "西湖龙井礼盒", "250g/盒", "盒", "10", "198", "", "BOX"]],
        )

        await page.goto("/sales/inquiries/inq-1")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        const frame = workPage(page)
        const importOpen = frame.locator("#sales-inquiry-detail-import")
        await expect(importOpen).toBeVisible({ timeout: UI_TIMEOUT })
        await importOpen.click()

        const importDialog = frame.locator("#sales-inquiry-import-dialog")
        await expect(importDialog).toBeVisible({ timeout: UI_TIMEOUT })
        await frame.locator("#sales-inquiry-import-file-input").setInputFiles({
            name: "客户选品.xlsx",
            mimeType:
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })

        const submitBtn = frame.locator("#sales-inquiry-import-submit")
        await expect(submitBtn).toBeEnabled({ timeout: UI_TIMEOUT })
        await submitBtn.click()

        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname === "/account/data-transfers",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)

        // 预览任务仍在后台运行中时关闭弹窗，不阻塞用户继续操作
        const dismissBtn = frame.locator("#sales-inquiry-import-dismiss")
        await expect(dismissBtn).toBeVisible({ timeout: UI_TIMEOUT })
        await dismissBtn.click()
        await expect(importDialog).toBeHidden({ timeout: UI_TIMEOUT })

        await openTasksPopover(page)
        const card = taskCard(page, "f4-handoff")
        await expectCardContract(card, {
            id: "f4-handoff",
            source: "background_job",
            family: "preview_import",
            status: "running",
            effect: "not_yet_applied",
        })

        mock.transitionTask(
            "f4-handoff",
            {
                status: "review_pending",
                is_active: false,
                stage: "ready_for_confirm",
                stage_label: "预览已就绪，待核对确认",
                business_effect_status: "not_yet_applied",
                resume_state: "ready",
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f4-handoff",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/核对|确认/)
    })

    test("F4.5 validation issues and conflicts surfaced clearly before confirmation", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "f4-prev-issues",
                        transfer_kind: "inquiry_preview",
                        status: "review_pending",
                        business_effect_status: "not_yet_applied",
                        resume_state: "invalid",
                        error_summary:
                            "发现 3 项校验异常与 2 组配送地址冲突，请核对后再确认",
                        target_route: "/sales/inquiries/inq-1",
                        detail_meta: {
                            inquiry_id: "inq-1",
                            issue_count: 3,
                            merge_count: 2,
                        },
                    }),
                ],
            }),
        )
        mock.setTransferContext("f4-prev-issues", {
            kind: "inquiry_preview",
            context: { inquiry_id: "inq-1", inquiry_no: "XJ-2026-001" },
            can_cancel: false,
            can_recover: false,
            resume_state: "invalid",
            resume_reason: "存在 3 项物料编码未匹配及 2 组配送地址冲突",
            preview_expires_at: Math.floor(Date.now() / 1000) + 3600,
        })

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f4-prev-issues")
        await expectCardContract(card, {
            id: "f4-prev-issues",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/3 项|冲突|校验异常/)
        await expect(card).toContainText(/尚未生效|未生效|核对/)
    })

    test("F4.6 expired and stale previews block confirmation and guide re-upload", async ({
        page,
    }) => {
        const pastEpoch = Math.floor(Date.now() / 1000) - 2 * 60 * 60
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "f4-prev-expired",
                        status: "failed",
                        resume_state: "expired",
                        business_effect_status: "not_yet_applied",
                        stage: "expired",
                        stage_label: "预览已过期，无法确认",
                        error_summary: "预览结果已过期，请返回询价单重新上传",
                        result_expires_at: pastEpoch,
                    }),
                    makePreviewImportTask({
                        id: "f4-prev-stale",
                        status: "failed",
                        resume_state: "stale",
                        business_effect_status: "not_yet_applied",
                        stage: "stale",
                        stage_label: "业务版本已变更，预览已失效",
                        error_summary: "原询价单已被修改，当前预览已失效，请重新上传",
                    }),
                ],
            }),
        )
        mock.setTransferContext("f4-prev-expired", {
            kind: "inquiry_preview",
            context: { inquiry_id: "inq-1" },
            can_cancel: false,
            can_recover: false,
            resume_state: "expired",
            resume_reason: "预览已过期",
            preview_expires_at: Math.floor(Date.now() / 1000) - 3600,
        })
        mock.setTransferContext("f4-prev-stale", {
            kind: "inquiry_preview",
            context: { inquiry_id: "inq-1" },
            can_cancel: false,
            can_recover: false,
            resume_state: "stale",
            resume_reason: "业务已变化，预览已失效",
            preview_expires_at: null,
        })

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        for (const id of ["f4-prev-expired", "f4-prev-stale"]) {
            const card = taskCard(page, id)
            await expectCardContract(card, {
                id,
                source: "background_job",
                family: "preview_import",
                status: "failed",
                effect: "not_yet_applied",
            })
            await expect(card).toContainText(/过期|失效|重新上传/)
            await expect(
                card.getByRole("button", { name: /直接确认|确认写入/ }),
            ).toHaveCount(0)
        }
    })

    test("F4.7 duplicate preview upload warning when pending preview exists", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "f4-prev-dup",
                        status: "review_pending",
                        transfer_kind: "inquiry_preview",
                        business_effect_status: "not_yet_applied",
                        stage_label: "已有待确认预览，请勿重复上传",
                        error_summary:
                            "当前询价单存在未确认的预览任务，请先核对确认或作废后再上传",
                        target_route: "/sales/inquiries/inq-1",
                        detail_meta: { inquiry_id: "inq-1" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)
        await page.locator("#workspace-tasks-filter-attention").click()

        const card = taskCard(page, "f4-prev-dup")
        await expectCardContract(card, {
            id: "f4-prev-dup",
            source: "background_job",
            family: "preview_import",
            status: "review_pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/待确认|勿重复|先核对/)
    })
})

test.describe("F5 Batch Writes & AdoptionBatch (6 tests)", () => {
    test("F5.1 supply_batch in-progress stage clarity and non-blocking handoff", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f5-bat-run",
                        status: "running",
                        stage: "applying",
                        stage_label: "正在批量写入供货报价",
                        business_effect_status: "partially_applied",
                        processed_count: 4,
                        total_count: 10,
                        success_count: 4,
                        failed_count: 0,
                        unknown_count: 0,
                        can_recover: false,
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f5-bat-run")
        await expectCardContract(card, {
            id: "f5-bat-run",
            source: "background_job",
            family: "batch_write",
            status: "running",
            effect: "partially_applied",
        })
        await expect(card).toContainText("正在批量写入供货报价")
        await expect(card).toContainText(/4\s*\/\s*10/)
    })

    test("F5.2 supply_batch with failed_count and unknown_count warns against duplicate resubmit and guides to recoverDataTransfer", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f5-bat-unk",
                        status: "partially_succeeded",
                        success_count: 7,
                        failed_count: 1,
                        unknown_count: 2,
                        business_effect_status: "unknown_needs_reconcile",
                        can_recover: true,
                        error_summary:
                            "存在 2 行超时未确认结果，请核对提交结果，切勿重复提交。",
                    }),
                ],
            }),
        )
        mock.setTransferResult("f5-bat-unk", {
            file_name: "batch-result.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "r-1",
                            status: "succeeded",
                            result: { offering_id: "off-1", sku_name: "商品1" },
                        },
                        {
                            row_id: "r-2",
                            status: "failed",
                            error: "价格不合规",
                        },
                        {
                            row_id: "r-3",
                            status: "unknown",
                            message: "请求超时，结果待确认",
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f5-bat-unk")
        await expectCardContract(card, {
            id: "f5-bat-unk",
            source: "background_job",
            family: "batch_write",
            status: "partially_succeeded",
            effect: "unknown_needs_reconcile",
        })
        await expect(card).toContainText(/失败\s*1|未完成\s*1|1\s*行/)
        await expect(card).toContainText(/待确认\s*2|未确认\s*2|2\s*行/)
        await expect(card).toContainText(/勿重复提交|不要重复提交|切勿重复/)

        const recoverBtn = card
            .getByRole("button", { name: /核对提交结果|核对待确认结果/ })
            .first()
        await expect(recoverBtn).toBeVisible()
        await recoverBtn.click()
        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname ===
                                "/account/data-transfers/f5-bat-unk/recover",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)
    })

    test("F5.3 CatalogAdoptionBatch phases saving/reviewing/finalizing in-progress and partial-failure display", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeAdoptionBatchTask({
                        id: "f5-adp-1",
                        source: "catalog_adoption_batch",
                        status: "running",
                        stage: "saving",
                        stage_label: "正在保存采纳批次",
                        processed_count: 6,
                        total_count: 20,
                        success_count: 6,
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        await openTasksPopover(page)

        const card = taskCard(page, "f5-adp-1")
        await expectCardContract(card, {
            id: "f5-adp-1",
            source: "catalog_adoption_batch",
            family: "batch_write",
            status: "running",
            effect: "partially_applied",
        })
        await expect(card).toContainText("正在保存采纳批次")

        mock.transitionTask(
            "f5-adp-1",
            {
                stage: "reviewing",
                stage_label: "正在校验目录映射与合规性",
                processed_count: 14,
            },
            { pushSse: true },
        )
        await expect(card).toContainText("正在校验目录映射与合规性", {
            timeout: UI_TIMEOUT,
        })

        mock.transitionTask(
            "f5-adp-1",
            {
                stage: "finalizing",
                stage_label: "正在收尾写入供货关系",
                processed_count: 19,
            },
            { pushSse: true },
        )
        await expect(card).toContainText("正在收尾写入供货关系", {
            timeout: UI_TIMEOUT,
        })

        mock.transitionTask(
            "f5-adp-1",
            {
                status: "partially_succeeded",
                is_active: false,
                stage: "finalized",
                stage_label: "采纳批次部分完成",
                processed_count: 20,
                success_count: 17,
                failed_count: 3,
                business_effect_status: "partially_applied",
                target_route: "/supplier-api/connections/conn-1",
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f5-adp-1",
            source: "catalog_adoption_batch",
            family: "batch_write",
            status: "partially_succeeded",
            effect: "partially_applied",
        })
        await expect(card).toContainText(/17/)
        await expect(card).toContainText(/3/)
    })

    test("F5.4 active or unreconciled batch blocks duplicate resubmit action", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f5-bat-block",
                        status: "partially_succeeded",
                        unknown_count: 2,
                        failed_count: 1,
                        business_effect_status: "unknown_needs_reconcile",
                        can_recover: true,
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f5-bat-block")
        await expectCardContract(card, {
            id: "f5-bat-block",
            source: "background_job",
            family: "batch_write",
            status: "partially_succeeded",
            effect: "unknown_needs_reconcile",
        })
        await expect(
            card.getByRole("button", { name: /重新提交|再次批量提交/ }),
        ).toHaveCount(0)
        await expect(card).toContainText(/勿重复提交|不要重复提交|先核对/)
    })

    test("F5.5 partially_applied result breakdown exposes per-row links", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f5-bat-partial",
                        status: "partially_succeeded",
                        total_count: 3,
                        processed_count: 3,
                        success_count: 2,
                        failed_count: 1,
                        unknown_count: 0,
                        business_effect_status: "partially_applied",
                        can_recover: false,
                    }),
                ],
            }),
        )
        mock.setTransferResult("f5-bat-partial", {
            file_name: "supply-batch-partial.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "r1",
                            status: "succeeded",
                            result: {
                                offering_id: "off-101",
                                sku_name: "坚果礼盒A",
                                sku_no: "SKU-101",
                            },
                        },
                        {
                            row_id: "r2",
                            status: "succeeded",
                            result: {
                                offering_id: "off-102",
                                sku_name: "坚果礼盒B",
                                sku_no: "SKU-102",
                            },
                        },
                        {
                            row_id: "r3",
                            status: "failed",
                            error: "税率格式错误",
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        // 验证 /account/data-transfers 逐行拆分与单行链接一致性
        await page.goto("/account/data-transfers")
        const frame = workPage(page)
        const row = frame
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "BAT-f5-bat-partial" })
        await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT })
        await row.click()
        await expect(
            frame.locator("#background-jobs-batch-f5-bat-partial-details"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await frame
            .locator("#background-jobs-batch-f5-bat-partial-details")
            .click()
        const rowLink = frame.locator(
            "#background-jobs-batch-f5-bat-partial-row-r1-open",
        )
        await expect(rowLink).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(rowLink).toHaveAttribute(
            "href",
            "/procurement/supplier-offerings/off-101",
        )
    })

    test("F5.6 clean fully_applied batch confirmation shows zero pending recovery", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f5-bat-clean",
                        status: "succeeded",
                        total_count: 10,
                        processed_count: 10,
                        success_count: 10,
                        failed_count: 0,
                        unknown_count: 0,
                        business_effect_status: "fully_applied",
                        can_recover: false,
                        needs_attention: false,
                        stage: "completed",
                        stage_label: "批量写入全部完成",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f5-bat-clean")
        await expectCardContract(card, {
            id: "f5-bat-clean",
            source: "background_job",
            family: "batch_write",
            status: "succeeded",
            effect: "fully_applied",
        })
        await expect(
            card.getByRole("button", { name: /核对提交结果|核对待确认结果/ }),
        ).toHaveCount(0)

        await page.locator("#workspace-tasks-filter-attention").click()
        await expect(card).toHaveCount(0)
    })
})

test.describe("F6 Row Imports & Cancel Semantics (6 tests)", () => {
    test("F6.1 PRODUCT_IMPORT and CUSTOMER_IMPORT running progress shows processed/total and live partial-commit explanation", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-prod-run",
                        domain_job_type: "PRODUCT_IMPORT",
                        title: "商品档案批量导入",
                        status: "running",
                        processed_count: 42,
                        total_count: 100,
                        success_count: 40,
                        failed_count: 2,
                        business_effect_status: "partially_applied",
                    }),
                    makeRowImportTask({
                        id: "f6-cust-run",
                        domain_job_type: "CUSTOMER_IMPORT",
                        title: "客户档案批量导入",
                        status: "running",
                        processed_count: 15,
                        total_count: 50,
                        success_count: 15,
                        failed_count: 0,
                        business_effect_status: "partially_applied",
                        target_route: "/sales/customers",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const prodCard = taskCard(page, "f6-prod-run")
        await expectCardContract(prodCard, {
            id: "f6-prod-run",
            source: "background_job",
            family: "row_import",
            status: "running",
            effect: "partially_applied",
        })
        await expect(prodCard).toContainText(/42\s*\/\s*100/)
        await expect(prodCard).toContainText(/即时生效|已处理行.*生效|已写入/)

        const custCard = taskCard(page, "f6-cust-run")
        await expectCardContract(custCard, {
            id: "f6-cust-run",
            source: "background_job",
            family: "row_import",
            status: "running",
            effect: "partially_applied",
        })
        await expect(custCard).toContainText(/15\s*\/\s*50/)
    })

    test("F6.2 BRAND_IMPORT and SUPPLIER_IMPORT partially_succeeded surface breakdown upfront and default detail to failure bucket", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-brand-part",
                        domain_job_type: "BRAND_IMPORT",
                        title: "品牌批量导入",
                        status: "partially_succeeded",
                        total_count: 12,
                        processed_count: 12,
                        success_count: 8,
                        skipped_count: 1,
                        failed_count: 2,
                        unknown_count: 1,
                        business_effect_status: "partially_applied",
                        target_route: "/master-data/brands",
                    }),
                    makeRowImportTask({
                        id: "f6-sup-part",
                        domain_job_type: "SUPPLIER_IMPORT",
                        title: "供应商批量导入",
                        status: "partially_succeeded",
                        total_count: 10,
                        processed_count: 10,
                        success_count: 5,
                        skipped_count: 2,
                        failed_count: 3,
                        unknown_count: 0,
                        business_effect_status: "partially_applied",
                        target_route: "/master-data/suppliers",
                    }),
                ],
            }),
        )
        mock.setJobItems("f6-sup-part", [
            {
                id: "item-fail-1",
                background_job_id: "f6-sup-part",
                item_no: 1,
                object_type: "supplier_import_row",
                object_id: "失败供应商甲",
                worksheet_name: "Sheet1",
                source_row_no: 2,
                status: "failed",
                result_code: "INVALID_TAX",
                result_summary: "发票税点不合法",
                result_object_type: null,
                result_object_id: null,
            },
            {
                id: "item-ok-1",
                background_job_id: "f6-sup-part",
                item_no: 2,
                object_type: "supplier_import_row",
                object_id: "成功供应商乙",
                worksheet_name: "Sheet1",
                source_row_no: 3,
                status: "success",
                result_code: "CREATED",
                result_summary: "已写入供应商",
                result_object_type: "supplier",
                result_object_id: "sup-99",
            },
        ])

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const brandCard = taskCard(page, "f6-brand-part")
        await expectCardContract(brandCard, {
            id: "f6-brand-part",
            source: "background_job",
            family: "row_import",
            status: "partially_succeeded",
            effect: "partially_applied",
        })
        await expect(brandCard).toContainText(/2/)
        await expect(brandCard).toContainText(/1/)

        // 进入独立后台任务页校验默认优先定位到失败桶
        await page.goto("/governance/background-jobs")
        const frame = workPage(page)
        const supRow = frame
            .locator("#governance-background-jobs-table tbody tr")
            .filter({ hasText: "IMP-f6-sup-part" })
        await expect(supRow).toHaveCount(1, { timeout: UI_TIMEOUT })
        await supRow.click()
        await expect(frame.getByRole("dialog")).toContainText("发票税点不合法", {
            timeout: UI_TIMEOUT,
        })
    })

    test("F6.3 mid-flight owner-scoped cancel explains already-committed rows are NOT rolled back", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "op-non-admin",
                    account: "xiaoshou",
                    name: "操作员",
                    role_ids: ["role-sales"],
                    permissions: ["product:list", "product:create"],
                },
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-cancel-imp",
                        domain_job_type: "PRODUCT_IMPORT",
                        status: "running",
                        processed_count: 30,
                        total_count: 100,
                        success_count: 28,
                        failed_count: 2,
                        can_cancel: true,
                        business_effect_status: "partially_applied",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f6-cancel-imp")
        await expectCardContract(card, {
            id: "f6-cancel-imp",
            source: "background_job",
            family: "row_import",
            status: "running",
            effect: "partially_applied",
        })

        const cancelBtn = card.getByRole("button", { name: /取消/ }).first()
        await expect(cancelBtn).toBeVisible()
        await cancelBtn.click()

        // 如弹出二次确认框则确认
        const confirmCancel = page
            .getByRole("dialog")
            .getByRole("button", { name: /确认取消|确定|取消任务/ })
            .first()
        if (await confirmCancel.isVisible().catch(() => false)) {
            await confirmCancel.click()
        }

        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname ===
                                "/account/background-jobs/f6-cancel-imp/cancel",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)

        await expectCardContract(card, {
            id: "f6-cancel-imp",
            source: "background_job",
            family: "row_import",
            status: "cancelled",
            effect: "partially_applied",
        })
        await expect(card).toContainText(/不.*回滚|仍保持生效|已提交行.*生效/)
    })

    test("F6.4 failure workbook download available for original submitter (can_download === true)", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-dl-owner",
                        domain_job_type: "PRODUCT_IMPORT",
                        status: "partially_succeeded",
                        total_count: 5,
                        processed_count: 5,
                        success_count: 3,
                        failed_count: 2,
                        can_download: true,
                        business_effect_status: "partially_applied",
                    }),
                ],
            }),
        )
        mock.setJobItems("f6-dl-owner", [
            {
                id: "item-f1",
                background_job_id: "f6-dl-owner",
                item_no: 1,
                object_type: "product_import_row",
                object_id: "SKU-BAD-1",
                worksheet_name: "商品导入",
                source_row_no: 4,
                status: "failed",
                result_code: "INVALID_BRAND",
                result_summary: "品牌不存在",
                result_object_type: null,
                result_object_id: null,
            },
        ])

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f6-dl-owner")
        await expectCardContract(card, {
            id: "f6-dl-owner",
            source: "background_job",
            family: "row_import",
            status: "partially_succeeded",
            effect: "partially_applied",
        })
        const dlAction = card
            .getByRole("button", { name: /下载.*失败|下载.*明细|下载/ })
            .first()
        await expect(dlAction).toBeVisible()
        await expect(dlAction).toBeEnabled()
    })

    test("F6.5 non-owner viewer (can_download === false) sees clear restriction explanation", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-dl-other",
                        domain_job_type: "SUPPLIER_IMPORT",
                        status: "partially_succeeded",
                        total_count: 5,
                        processed_count: 5,
                        success_count: 3,
                        failed_count: 2,
                        can_download: false,
                        business_effect_status: "partially_applied",
                        detail_meta: {
                            owner_restricted_download: true,
                        },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f6-dl-other")
        await expectCardContract(card, {
            id: "f6-dl-other",
            source: "background_job",
            family: "row_import",
            status: "partially_succeeded",
            effect: "partially_applied",
        })
        const dlBtn = card.getByRole("button", { name: /下载/ })
        if ((await dlBtn.count()) > 0) {
            await expect(dlBtn.first()).toBeDisabled()
        }
        await expect(card).toContainText(/原提交人|发起人|不可下载|无权下载/)
    })

    test("F6.6 outcome_unknown row guidance warns against duplicate creation", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeRowImportTask({
                        id: "f6-unk-row",
                        domain_job_type: "SUPPLIER_IMPORT",
                        status: "partially_succeeded",
                        total_count: 4,
                        processed_count: 4,
                        success_count: 2,
                        failed_count: 0,
                        unknown_count: 2,
                        business_effect_status: "unknown_needs_reconcile",
                        error_summary:
                            "存在 2 行结果待核对，请先查看已有资料，避免重复创建。",
                    }),
                ],
            }),
        )
        mock.setJobItems("f6-unk-row", [
            {
                id: "item-unk-1",
                background_job_id: "f6-unk-row",
                item_no: 1,
                object_type: "supplier_import_row",
                object_id: "待核对供应商甲",
                worksheet_name: "Sheet1",
                source_row_no: 5,
                status: "failed",
                result_code: "outcome_unknown",
                result_summary: "响应超时，结果待核对",
                result_object_type: null,
                result_object_id: null,
            },
        ])

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f6-unk-row")
        await expectCardContract(card, {
            id: "f6-unk-row",
            source: "background_job",
            family: "row_import",
            status: "partially_succeeded",
            effect: "unknown_needs_reconcile",
        })
        await expect(card).toContainText(/待核对|2/)
        await expect(card).toContainText(/避免重复|勿重复|先查看/)
    })
})

test.describe("F7 Business Background Jobs Display & Guidance (7 tests)", () => {
    test("F7.1 SUPPLIER_HEALTH_CHECK running and completed inline summary with connection deep link", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "f7-hc-1",
                        domain_job_type: "SUPPLIER_HEALTH_CHECK",
                        title: "供应商连接器健康检查",
                        status: "running",
                        stage: "checking",
                        stage_label: "正在探测外部连接器",
                        business_effect_status: "none_readonly",
                        target_route: "/supplier-api/connections/conn-1",
                        detail_meta: { connection_id: "conn-1" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        await openTasksPopover(page)

        const card = taskCard(page, "f7-hc-1")
        await expectCardContract(card, {
            id: "f7-hc-1",
            source: "background_job",
            family: "business_task",
            status: "running",
            effect: "none_readonly",
        })
        await expect(card).toContainText("正在探测外部连接器")

        mock.transitionTask(
            "f7-hc-1",
            {
                status: "succeeded",
                is_active: false,
                stage: "completed",
                stage_label: "健康检查已完成（连接可用）",
                detail_meta: {
                    connection_id: "conn-1",
                    latency_ms: 118,
                    reachable: true,
                },
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f7-hc-1",
            source: "background_job",
            family: "business_task",
            status: "succeeded",
            effect: "none_readonly",
        })
        await expect(card).toContainText("健康检查已完成")
        await expect(
            card
                .locator('a[href="/supplier-api/connections/conn-1"]')
                .or(card.getByRole("button", { name: /查看连接|前往|打开/ })),
        ).toBeVisible()
    })

    test("F7.2 SUPPLIER_HEALTH_CHECK active re-trigger guard and status reflection", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "f7-hc-active",
                        domain_job_type: "SUPPLIER_HEALTH_CHECK",
                        status: "running",
                        stage_label: "正在探测外部连接器",
                        target_route: "/supplier-api/connections/conn-1",
                        detail_meta: { connection_id: "conn-1" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f7-hc-active")
        await expectCardContract(card, {
            id: "f7-hc-active",
            source: "background_job",
            family: "business_task",
            status: "running",
            effect: "none_readonly",
        })
        await expect(
            card.getByRole("button", { name: /重新检测|再次触发/ }),
        ).toHaveCount(0)
        expect(mock.listTasks()[0]?.is_active).toBe(true)
    })

    test("F7.3 SUPPLIER_CATALOG_SYNC running and completed synced/skipped/failed counts and catalog deep link", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "f7-sync-1",
                        domain_job_type: "SUPPLIER_CATALOG_SYNC",
                        title: "供应商商品目录同步",
                        status: "running",
                        stage: "syncing",
                        stage_label: "正在拉取供应商目录",
                        business_effect_status: "none_readonly",
                        target_route:
                            "/supplier-api/catalog?connectionId=conn-1",
                        detail_meta: { connection_id: "conn-1" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        await openTasksPopover(page)

        const card = taskCard(page, "f7-sync-1")
        await expectCardContract(card, {
            id: "f7-sync-1",
            source: "background_job",
            family: "business_task",
            status: "running",
            effect: "none_readonly",
        })

        mock.transitionTask(
            "f7-sync-1",
            {
                status: "partially_succeeded",
                is_active: false,
                stage: "completed",
                stage_label: "目录同步部分完成",
                business_effect_status: "partially_applied",
                total_count: 24,
                processed_count: 24,
                success_count: 18,
                skipped_count: 4,
                failed_count: 2,
            },
            { pushSse: true },
        )
        await expectCardContract(card, {
            id: "f7-sync-1",
            source: "background_job",
            family: "business_task",
            status: "partially_succeeded",
            effect: "partially_applied",
        })
        await expect(card).toContainText(/18/)
        await expect(card).toContainText(/4/)
        await expect(card).toContainText(/2/)
        await expect(
            card
                .locator(
                    'a[href="/supplier-api/catalog?connectionId=conn-1"]',
                )
                .or(card.getByRole("button", { name: /查看(?:同步)?目录|前往|打开/ })),
        ).toBeVisible()
    })

    test("F7.4 SUPPLIER_CATALOG_SYNC active sync guard prevents duplicate sync", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "f7-sync-active",
                        domain_job_type: "SUPPLIER_CATALOG_SYNC",
                        title: "供应商商品目录同步",
                        status: "running",
                        stage_label: "正在同步目录，请勿重复触发",
                        business_effect_status: "none_readonly",
                        target_route:
                            "/supplier-api/catalog?connectionId=conn-1",
                        detail_meta: { connection_id: "conn-1" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f7-sync-active")
        await expectCardContract(card, {
            id: "f7-sync-active",
            source: "background_job",
            family: "business_task",
            status: "running",
            effect: "none_readonly",
        })
        await expect(
            card.getByRole("button", { name: /重新同步|再次同步/ }),
        ).toHaveCount(0)
        expect(mock.getTask("f7-sync-active")?.is_active).toBe(true)
    })

    test("F7.5 LEGACY_IMPORT stage, readiness/apply guard and batch deep link", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "f7-leg-1",
                        domain_job_type: "LEGACY_IMPORT",
                        title: "历史期初导入",
                        status: "pending",
                        is_active: true,
                        stage: "ready_to_apply",
                        stage_label: "待正式写入（执行器暂未开放）",
                        business_effect_status: "not_yet_applied",
                        target_route: "/governance/imports/batch-1",
                        detail_meta: { batch_id: "batch-1" },
                    }),
                    makeBusinessTask({
                        id: "f7-leg-cancelled",
                        domain_job_type: "LEGACY_IMPORT",
                        title: "历史期初导入（已取消）",
                        status: "cancelled",
                        is_active: false,
                        stage: "cancelled",
                        stage_label: "已取消",
                        business_effect_status: "not_yet_applied",
                        target_route: "/governance/imports/batch-2",
                        detail_meta: { batch_id: "batch-2" },
                    }),
                    makeBusinessTask({
                        id: "f7-leg-failed",
                        domain_job_type: "LEGACY_IMPORT",
                        title: "历史期初导入（失败）",
                        status: "failed",
                        is_active: false,
                        stage: "failed",
                        stage_label: "失败",
                        business_effect_status: "not_yet_applied",
                        target_route: "/governance/imports/batch-3",
                        detail_meta: { batch_id: "batch-3" },
                    }),
                    makeBusinessTask({
                        id: "f7-leg-running",
                        domain_job_type: "LEGACY_IMPORT",
                        title: "历史期初导入（应用中）",
                        status: "running",
                        is_active: true,
                        stage: "applying",
                        stage_label: "期初应用中",
                        total_count: 10,
                        processed_count: 0,
                        success_count: 0,
                        business_effect_status: "not_yet_applied",
                        target_route: "/governance/imports/batch-4",
                        detail_meta: { batch_id: "batch-4" },
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f7-leg-1")
        await expectCardContract(card, {
            id: "f7-leg-1",
            source: "background_job",
            family: "business_task",
            status: "pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(/暂未开放|尚未写入|待.*写入/)
        await expect(card).toContainText("当前仍处于准备/预检阶段，暂未写入台账。")
        await expect(
            card
                .locator('a[href="/governance/imports/batch-1"]')
                .or(card.getByRole("button", { name: /查看(?:导入)?批次|打开|前往/ })),
        ).toBeVisible()

        const cancelledCard = taskCard(page, "f7-leg-cancelled")
        await expectCardContract(cancelledCard, {
            id: "f7-leg-cancelled",
            source: "background_job",
            family: "business_task",
            status: "cancelled",
            effect: "not_yet_applied",
        })
        await expect(cancelledCard).toContainText("已取消")
        await expect(cancelledCard).toContainText("尚未写入台账")
        await expect(cancelledCard).toContainText("任务已取消，本次未写入正式台账。")
        await expect(cancelledCard).not.toContainText("待写入台账")
        await expect(cancelledCard).not.toContainText("准备/预检阶段")

        const failedCard = taskCard(page, "f7-leg-failed")
        await expectCardContract(failedCard, {
            id: "f7-leg-failed",
            source: "background_job",
            family: "business_task",
            status: "failed",
            effect: "not_yet_applied",
        })
        await expect(failedCard).toContainText("期初导入失败")
        await expect(failedCard).toContainText("尚未写入台账")
        await expect(failedCard).toContainText(
            "期初导入处理失败，本次未写入正式台账，请进入批次详情排查后重新准备。",
        )
        await expect(failedCard).not.toContainText("待写入台账")
        await expect(failedCard).not.toContainText("准备/预检阶段")

        const runningCard = taskCard(page, "f7-leg-running")
        await expectCardContract(runningCard, {
            id: "f7-leg-running",
            source: "background_job",
            family: "business_task",
            status: "running",
            effect: "not_yet_applied",
        })
        await expect(runningCard).toContainText("期初应用中")
        await expect(runningCard).toContainText("尚未写入台账")
        await expect(runningCard).not.toContainText("待写入台账")
        await expect(runningCard).not.toContainText("准备/预检阶段")
    })

    test("F7.6 SalesSelectionPrepareTask live stages QUEUED/SNAPSHOT/SEARCH/IMAGES/WRITE and target_route", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeSelectionPrepareTask({
                        id: "f7-sel-1",
                        source: "sales_selection_prepare",
                        status: "pending",
                        stage: "QUEUED",
                        stage_label: "排队等待生成选品册",
                        business_effect_status: "not_yet_applied",
                        target_route: "/sales/selection/f7-sel-1",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        await openTasksPopover(page)

        const card = taskCard(page, "f7-sel-1")
        await expectCardContract(card, {
            id: "f7-sel-1",
            source: "sales_selection_prepare",
            family: "business_task",
            status: "pending",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText("排队等待生成选品册")

        const stages: Array<[string, string]> = [
            ["SNAPSHOT", "正在锁定商品快照"],
            ["SEARCH", "正在建立搜索索引"],
            ["IMAGES", "正在处理商品图片"],
        ]
        for (const [stage, stageLabel] of stages) {
            mock.transitionTask(
                "f7-sel-1",
                {
                    status: "running",
                    stage,
                    stage_label: stageLabel,
                },
                { pushSse: true, topics: ["selection", "jobs"] },
            )
            await expect(card).toContainText(stageLabel, {
                timeout: UI_TIMEOUT,
            })
        }

        mock.transitionTask(
            "f7-sel-1",
            {
                status: "succeeded",
                is_active: false,
                stage: "WRITE",
                stage_label: "选品册已生成就绪",
                business_effect_status: "fully_applied",
            },
            { pushSse: true, topics: ["selection", "jobs"] },
        )
        await expectCardContract(card, {
            id: "f7-sel-1",
            source: "sales_selection_prepare",
            family: "business_task",
            status: "succeeded",
            effect: "fully_applied",
        })
        await expect(
            card
                .locator('a[href="/sales/selection/f7-sel-1"]')
                .or(card.getByRole("button", { name: /打开选品册|前往|查看选品册/ })),
        ).toBeVisible()
    })

    test("F7.7 SalesSelectionPrepareTask failure state shows clear reprepare guidance", async ({
        page,
    }) => {
        registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeSelectionPrepareTask({
                        id: "f7-sel-fail",
                        source: "sales_selection_prepare",
                        status: "failed",
                        stage: "IMAGES",
                        stage_label: "选品册图片处理失败",
                        business_effect_status: "not_yet_applied",
                        error_summary: "部分商品图片拉取超时，请重新准备选品册",
                        target_route: "/sales/selection/f7-sel-fail",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "f7-sel-fail")
        await expectCardContract(card, {
            id: "f7-sel-fail",
            source: "sales_selection_prepare",
            family: "business_task",
            status: "failed",
            effect: "not_yet_applied",
        })
        await expect(card).toContainText(
            "部分商品图片拉取超时，请重新准备选品册",
        )
        await expect(card).toContainText(/重新准备|重试|打开选品册/)
    })
})

/**
 * [浏览器模拟覆盖] F8 独立页面与门户兼容、Tier 3 正交组合矩阵与 Tier 4 真实业务场景模拟（21 条）。
 * 使用 `e2e/helpers/task-center-mock.ts` 与 `e2e/helpers/nav-delivery.ts` 校验路由、
 * SSE、跨 iframe 贝塞尔轨迹、移动端布局与防错引导；不计入真实数据库或后端权限验收。
 */
import { createRequire } from "node:module"
import type { CellValue } from "../../erp-client/node_modules/exceljs"

import {
    assertBezierTrajectory,
    centerOfLocator,
    recordNavDeliveryFlight,
} from "../helpers/nav-delivery"
import {
    expect,
    test,
    type Download,
    type Locator,
    type Page,
} from "../helpers/test"
import {
    createTaskCenterMock,
    makeBatchWriteTask,
    makeBusinessTask,
    makeContractImportTask,
    makeExportTask,
    makePreviewImportTask,
    makeRowImportTask,
    makeSelectionPrepareTask,
    type TaskCenterMock,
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

async function expectNoHorizontalOverflow(target: Locator): Promise<void> {
    const metrics = await target.evaluate((el) => ({
        scrollWidth: el.scrollWidth,
        clientWidth: el.clientWidth,
    }))
    expect(metrics.scrollWidth).toBeLessThanOrEqual(metrics.clientWidth + 1)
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

async function stubSellablePool(mock: TaskCenterMock): Promise<void> {
    await mock.on("GET", /^\/account\/regions$/, async (_r, ctx) => {
        await ctx.fulfillJson([])
    })
    await mock.on("GET", /^\/admin\/sellable-skus\/?$/, async (_r, ctx) => {
        await ctx.fulfillJson({
            items: [
                {
                    id: "sku-pool-1",
                    sku_id: "sku-pool-1",
                    sku_version: 1,
                    sku_revision_id: "sku-rev-pool-1",
                    sku_revision_no: 1,
                    sku_no: "SKU-POOL-001",
                    product_id: "prod-pool-1",
                    product_no: "SPU-POOL-001",
                    product_kind: "GOODS",
                    name: "可售礼盒甲",
                    specification_attributes: [],
                    specification: "500g",
                    specification_signature: "500g",
                    barcode: null,
                    base_unit_id: "uom-box",
                    base_unit_code: "BOX",
                    base_unit_name: "盒",
                    brand_name: "测试品牌",
                    category_name: "零食礼盒",
                    sales_visible_price_gross: "58.00",
                    bulk_price_gross: "48.00",
                    bulk_min_quantity: "10",
                    market_price: "79.00",
                    supplier_codes: ["SUP-001"],
                    main_image_asset_id: null,
                    effective_from: "2026-01-01",
                    effective_to: null,
                    supplier_count: 1,
                    delivery_freight_extra: false,
                    eligibility_as_of: "2026-01-01",
                    version: 1,
                },
            ],
            total: 1,
            page: 1,
            page_size: 20,
        })
    })
    for (const prefix of [
        /^\/admin\/product-brands\/?$/,
        /^\/admin\/product-categories\/?$/,
        /^\/admin\/suppliers\/?$/,
    ]) {
        await mock.on("GET", prefix, async (_r, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
            })
        })
    }
}

test.describe("F8 Standalone Pages & Portal Batch (8 tests)", () => {
    test("F8.1 /governance/background-jobs (admin) remains accessible and matches topnav task box", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f8-exp-1",
                        status: "succeeded",
                        title: "销售单导出",
                        can_download: true,
                    }),
                    makeRowImportTask({
                        id: "f8-imp-1",
                        domain_job_type: "PRODUCT_IMPORT",
                        status: "partially_succeeded",
                        total_count: 10,
                        processed_count: 10,
                        success_count: 8,
                        failed_count: 2,
                        business_effect_status: "partially_applied",
                    }),
                    makeRowImportTask({
                        id: "f8-sup-1",
                        domain_job_type: "SUPPLIER_IMPORT",
                        title: "供应商导入",
                        status: "partially_succeeded",
                        total_count: 3,
                        processed_count: 3,
                        success_count: 1,
                        skipped_count: 1,
                        failed_count: 1,
                        business_effect_status: "partially_applied",
                    }),
                    makeBusinessTask({
                        id: "f8-biz-1",
                        domain_job_type: "SUPPLIER_HEALTH_CHECK",
                        status: "succeeded",
                    }),
                ],
            }),
        )
        mock.setJobItems("f8-sup-1", [
            {
                id: "f8-sup-item-1",
                background_job_id: "f8-sup-1",
                item_no: 1,
                object_type: "supplier_import_row",
                object_id: "优质供应商甲",
                worksheet_name: "供应商导入",
                source_row_no: 2,
                status: "success",
                result_code: null,
                result_summary: "已创建供应商",
                result_object_type: "supplier",
                result_object_id: "sup-created-1",
            },
            {
                id: "f8-sup-item-2",
                background_job_id: "f8-sup-1",
                item_no: 2,
                object_type: "supplier_import_row",
                object_id: "重复供应商乙",
                worksheet_name: "供应商导入",
                source_row_no: 3,
                status: "skipped",
                result_code: "DUPLICATE_SUPPLIER",
                result_summary: "供应商已存在，跳过",
                result_object_type: null,
                result_object_id: null,
            },
            {
                id: "f8-sup-item-3",
                background_job_id: "f8-sup-1",
                item_no: 3,
                object_type: "supplier_import_row",
                object_id: "异常供应商丙",
                worksheet_name: "供应商导入",
                source_row_no: 4,
                status: "failed",
                result_code: "VALIDATION_ERROR",
                result_summary: "缺少结算方式",
                result_object_type: null,
                result_object_id: null,
            },
        ])

        await page.goto("/governance/background-jobs")
        const frame = workPage(page)
        const table = frame.locator("#governance-background-jobs-table")
        await expect(table).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(table.locator("tbody tr")).toHaveCount(4, {
            timeout: UI_TIMEOUT,
        })

        // 打开详情抽屉验证独立页展示正常
        await table.locator("tbody tr").filter({ hasText: "EXP-f8-exp-1" }).click()
        await expect(frame.getByRole("dialog")).toContainText("EXP-f8-exp-1", {
            timeout: UI_TIMEOUT,
        })
        await frame.locator("#governance-background-jobs-preview-close").click()

        // 验证存在 failed_count > 0 的供应商导入在独立页仍可查看已写入/已跳过/失败全部逐项结果
        await table.locator("tbody tr").filter({ hasText: "IMP-f8-sup-1" }).click()
        const supSheet = frame.getByRole("dialog")
        await expect(
            supSheet.getByRole("heading", { name: "逐项结果" }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(supSheet.locator("li")).toHaveCount(3, {
            timeout: UI_TIMEOUT,
        })
        await expect(supSheet).toContainText("已写入")
        await expect(supSheet).toContainText("已跳过")
        await expect(supSheet).toContainText("执行失败")
        await frame.locator("#governance-background-jobs-preview-close").click()

        // 同时验证顶部任务盒子展示同一批任务
        await openTasksPopover(page)
        await expect(taskCard(page, "f8-exp-1")).toBeVisible()
        await expect(taskCard(page, "f8-imp-1")).toBeVisible()
        await expect(taskCard(page, "f8-sup-1")).toBeVisible()
        await expect(taskCard(page, "f8-biz-1")).toBeVisible()
    })

    test("F8.2 /account/data-transfers accessible via #workspace-topbar-my-transfers and #workspace-topbar-file-tasks and updates live on SSE jobs refresh", async ({
        page,
    }) => {
        // 先验证非管理员通过 #workspace-topbar-file-tasks 进入并接收 SSE 刷新
        const nonAdminMock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "sales-op-1",
                    account: "xiaoshou",
                    name: "销售专员",
                    role_ids: ["role-sales"],
                    permissions: ["customer:list", "sales_order:list"],
                },
                initialTasks: [
                    makeExportTask({
                        id: "f8-my-dt-1",
                        status: "running",
                        title: "销售单导出",
                        stage_label: "正在生成文件",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        const fileTasksEntry = page.locator("#workspace-topbar-file-tasks")
        await expect(fileTasksEntry).toBeVisible({ timeout: UI_TIMEOUT })
        await fileTasksEntry.click()
        await expect(page).toHaveURL(/\/account\/data-transfers/, {
            timeout: UI_TIMEOUT,
        })

        const frame = workPage(page)
        const row = frame
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "EXP-f8-my-dt-1" })
        await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT })
        await expect(row).toContainText(/执行中|等待/)

        await expect
            .poll(() => nonAdminMock.sseConnectionCount(), {
                timeout: UI_TIMEOUT,
            })
            .toBeGreaterThanOrEqual(1)

        nonAdminMock.transitionTask(
            "f8-my-dt-1",
            {
                status: "succeeded",
                is_active: false,
                can_download: true,
                stage_label: "导出文件已就绪",
            },
            { pushSse: true, topics: ["jobs"] },
        )

        await expect(row).toContainText("执行完成", { timeout: UI_TIMEOUT })

        // 再验证管理员账号菜单中的 #workspace-topbar-my-transfers 入口
        await page.locator("#workspace-topbar-account-trigger").click()
        const myTransfersMenu = page.locator("#workspace-topbar-my-transfers")
        await expect(myTransfersMenu).toBeVisible({ timeout: UI_TIMEOUT })
        await myTransfersMenu.click()
        await expect(page).toHaveURL(/\/account\/data-transfers/)
    })

    test("F8.3 /supplier-portal/tasks accessible via [data-workspace-nav=supplier-portal-tasks] with live polling and detail consistency", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                session: "supplier-portal",
                portalProfile: {
                    account_id: "portal-m-1",
                    account: "sup_maintainer",
                    name: "供应商经办人",
                    supplier_id: "sup-1",
                    supplier_name: "华南优选供应链",
                    role: "maintainer",
                },
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f8-portal-t1",
                        transfer_kind: "portal_batch",
                        title: "门户批量更新可供",
                        status: "running",
                        failed_count: 0,
                        unknown_count: 0,
                        business_effect_status: "partially_applied",
                        can_recover: false,
                    }),
                ],
            }),
        )
        await mock.on(
            "GET",
            /^\/supplier-portal\/offerings\/?$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                })
            },
        )
        mock.setTransferResult("f8-portal-t1", {
            file_name: "portal-batch-res.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "p1",
                            status: "succeeded",
                            result: { offering_id: "off-p1", sku_name: "礼盒1" },
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        // PortalShell 直接渲染在 page 上（无 iframe）
        await page.goto("/supplier-portal/offerings")
        const navTasks = page.locator(
            '[data-workspace-nav="supplier-portal-tasks"]',
        )
        await expect(navTasks).toBeVisible({ timeout: UI_TIMEOUT })
        await navTasks.click()
        await expect(page).toHaveURL(/\/supplier-portal\/tasks/, {
            timeout: UI_TIMEOUT,
        })

        const row = page
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "BAT-f8-portal-t1" })
        await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT })

        mock.transitionTask(
            "f8-portal-t1",
            {
                status: "succeeded",
                is_active: false,
                business_effect_status: "fully_applied",
                needs_attention: false,
            },
            { pushSse: false },
        )

        // MyTransfersPage 5s 轮询应自动更新终态并允许打开详情抽屉
        await expect(row).toContainText("执行完成", { timeout: UI_TIMEOUT })
        await row.click()
        await expect(page.getByRole("dialog")).toContainText("已完成 1 行", {
            timeout: UI_TIMEOUT,
        })
    })

    test("F8.4 portal_batch in PortalShell: unknown anti-resubmit warning, recovery flow and read_only portal guard", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                session: "supplier-portal",
                portalProfile: {
                    role: "maintainer",
                },
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f8-portal-unk",
                        transfer_kind: "portal_batch",
                        title: "门户批量调价",
                        status: "partially_succeeded",
                        success_count: 3,
                        failed_count: 1,
                        unknown_count: 1,
                        business_effect_status: "unknown_needs_reconcile",
                        can_recover: true,
                    }),
                ],
            }),
        )
        mock.setTransferContext("f8-portal-unk", {
            kind: "portal_batch",
            context: { mode: "availability" },
            can_cancel: false,
            can_recover: true,
            resume_state: "ready",
            resume_reason: "存在待确认行，请勿重复提交",
            preview_expires_at: null,
        })
        mock.setTransferResult("f8-portal-unk", {
            file_name: "portal-unk.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "r1",
                            status: "succeeded",
                            result: { offering_id: "off-1", sku_name: "商品甲" },
                        },
                        {
                            row_id: "r2",
                            status: "failed",
                            error: "库存不可为负",
                        },
                        {
                            row_id: "r3",
                            status: "unknown",
                            message: "超时待确认",
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        await page.goto("/supplier-portal/tasks")
        const row = page
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "BAT-f8-portal-unk" })
        await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT })
        await row.click()

        const dialog = page.getByRole("dialog")
        await expect(dialog).toContainText("不会重复提交本批业务", {
            timeout: UI_TIMEOUT,
        })
        const recoverBtn = page.locator(
            "#background-jobs-batch-f8-portal-unk-recover",
        )
        await expect(recoverBtn).toBeVisible({ timeout: UI_TIMEOUT })
        await recoverBtn.click()
        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname ===
                                "/supplier-portal/data-transfers/f8-portal-unk/recover",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)

        // 验证 read_only 门户账号守卫：隐藏批量写入口并展示只读提示
        mock.setPortalProfile({ role: "read_only" })
        await mock.on(
            "GET",
            /^\/supplier-portal\/offerings\/?$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                })
            },
        )
        await page.goto("/supplier-portal/offerings")
        await expect(
            page.getByText(/当前账号可查看资料；提交申请和更新可供请联系/),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            page.locator("#supplier-portal-batch-availability"),
        ).toHaveCount(0)
        await expect(page.locator("#supplier-portal-batch-terms")).toHaveCount(
            0,
        )
    })

    test("F8.5 cross-check #workspace-tasks-open-background-jobs and #workspace-tasks-open-my-transfers inside #workspace-tasks-popover", async ({
        page,
    }) => {
        // 1) Admin: 两个独立入口均可见
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "admin-1",
                    permissions: ["*:*"],
                    role_ids: ["role-sysadmin"],
                },
            }),
        )

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            page.locator("#workspace-tasks-open-my-transfers"),
        ).toBeVisible({ timeout: UI_TIMEOUT })

        await page.locator("#workspace-tasks-open-background-jobs").click()
        await expect(page).toHaveURL(/\/governance\/background-jobs/, {
            timeout: UI_TIMEOUT,
        })

        // 2) Non-admin (无 background_job:list): 仅保留 #workspace-tasks-open-my-transfers
        mock.setProfile({
            userid: "sales-2",
            account: "xiaoshou2",
            role_ids: ["role-sales"],
            permissions: ["customer:list", "sales_order:list"],
        })
        await page.goto("/workspace/tasks")
        await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-my-transfers"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)

        await page.locator("#workspace-tasks-open-my-transfers").click()
        await expect(page).toHaveURL(/\/account\/data-transfers/, {
            timeout: UI_TIMEOUT,
        })
    })

    test("F8.6 /account/data-transfers expired export & preview-pending action parity with topnav box", async ({
        page,
    }) => {
        const now = Math.floor(Date.now() / 1000)
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeExportTask({
                        id: "f8-dt-expired",
                        status: "succeeded",
                        transfer_kind: "sales_orders",
                        title: "销售单导出",
                        file_name: "过期销售单.csv",
                        stage: "expired",
                        stage_label: "导出文件已过期",
                        can_download: false,
                        result_expires_at: now - 3600,
                        target_route: "/sales/orders",
                    }),
                    makePreviewImportTask({
                        id: "f8-dt-preview",
                        status: "review_pending",
                        transfer_kind: "inquiry_preview",
                        title: "询价明细预览解析",
                        business_effect_status: "not_yet_applied",
                        resume_state: "ready",
                        result_expires_at: now + 3600,
                        target_route: "/sales/inquiries/inq-1",
                        detail_meta: {
                            inquiry_id: "inq-1",
                            inquiry_no: "XJ-2026-001",
                        },
                    }),
                ],
            }),
        )
        mock.setTransferContext("f8-dt-preview", {
            kind: "inquiry_preview",
            context: { inquiry_id: "inq-1", inquiry_no: "XJ-2026-001" },
            can_cancel: false,
            can_recover: false,
            resume_state: "ready",
            resume_reason: null,
            preview_expires_at: now + 3600,
        })
        mock.setTransferResult("f8-dt-preview", {
            file_name: "f8-dt-preview.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    expected_version: 1,
                    preview_id: "prev-f8-dt",
                    input_fingerprint: "fp-f8-dt",
                    data: { lines: [], note: "" },
                    errors: [],
                    merges: [],
                }),
                "utf8",
            ).toString("base64"),
        })

        await page.goto("/account/data-transfers")
        const frame = workPage(page)

        // 1) 过期导出：独立页禁用下载并提示返回重新导出
        const expiredRow = frame
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "EXP-f8-dt-expired" })
        await expect(expiredRow).toHaveCount(1, { timeout: UI_TIMEOUT })
        await expiredRow.click()
        const dialog = frame.getByRole("dialog")
        await expect(dialog).toContainText(/已过期|重新导出/, {
            timeout: UI_TIMEOUT,
        })
        await expect(
            frame.locator("#background-jobs-export-f8-dt-expired-download"),
        ).toHaveCount(0)
        await frame.locator("#my-transfer-preview-footer-close").click()

        // 2) 待确认预览：独立页展示核对说明与继续核对/打开业务入口
        const previewRow = frame
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "PRV-f8-dt-preview" })
        await expect(previewRow).toHaveCount(1, { timeout: UI_TIMEOUT })
        await previewRow.click()
        await expect(dialog).toContainText("预览已生成，可继续核对", {
            timeout: UI_TIMEOUT,
        })
        await expect(
            frame.locator("#transfer-preview-f8-dt-preview-resume"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            frame.locator("#transfer-preview-f8-dt-preview-open-business"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await frame.locator("#my-transfer-preview-footer-close").click()

        // 3) 顶部任务盒子与独立页语义保持一致
        await openTasksPopover(page)
        const expCard = taskCard(page, "f8-dt-expired")
        await expect(expCard).toContainText(/已过期|失效/)
        const prevCard = taskCard(page, "f8-dt-preview")
        await expect(prevCard).toHaveAttribute(
            "data-business-effect",
            "not_yet_applied",
        )
        await expect(prevCard).toContainText(/尚未生效|未生效/)
    })

    test("F8.7 /governance/background-jobs enforces background_job:list 403 boundary while /account/data-transfers remains accessible", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "sales-no-bg-list",
                    account: "xiaoshou_nobg",
                    name: "无全局任务权限销售",
                    role_ids: ["role-sales"],
                    permissions: ["customer:list", "sales_order:list"],
                },
                initialTasks: [
                    makeExportTask({
                        id: "f8-perm-exp",
                        status: "succeeded",
                        title: "销售单导出",
                        can_download: true,
                    }),
                ],
            }),
        )

        await page.goto("/governance/background-jobs")
        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "GET" &&
                            r.pathname === "/admin/background-jobs",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)

        const frame = workPage(page)
        await expect(
            frame.locator("#governance-background-jobs-table tbody tr"),
        ).toHaveCount(0)
        const failureState = frame.locator('[data-slot="business-failure-state"]')
        await expect(failureState).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            failureState.locator("#governance-background-jobs-retry"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(failureState).toContainText(/缺少|权限|无法|失败/)

        // 无 background_job:list 的用户仍可访问个人文件任务页与顶部任务盒子
        await page.goto("/account/data-transfers")
        await expect(
            frame
                .locator("#my-transfers-table tbody tr")
                .filter({ hasText: "EXP-f8-perm-exp" }),
        ).toHaveCount(1, { timeout: UI_TIMEOUT })

        await openTasksPopover(page)
        await expect(taskCard(page, "f8-perm-exp")).toBeVisible({
            timeout: UI_TIMEOUT,
        })
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)
    })

    test("F8.8 /supplier-portal/tasks failed & cancelled detail guidance plus read_only portal restriction", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                session: "supplier-portal",
                portalProfile: {
                    account_id: "portal-m-8",
                    account: "sup_maintainer_8",
                    name: "门户经办人",
                    supplier_id: "sup-8",
                    supplier_name: "华东优选供应链",
                    role: "maintainer",
                },
                initialTasks: [
                    makeBatchWriteTask({
                        id: "f8-portal-fail",
                        transfer_kind: "portal_batch",
                        title: "门户批量改价",
                        status: "failed",
                        success_count: 0,
                        failed_count: 2,
                        unknown_count: 0,
                        can_recover: false,
                        business_effect_status: "not_yet_applied",
                        error_summary: "供货价不能高于市场参考价",
                    }),
                    makeExportTask({
                        id: "f8-portal-cancel",
                        transfer_kind: "supplier_orders",
                        title: "供应商订单导出",
                        status: "cancelled",
                        can_download: false,
                        can_cancel: false,
                        business_effect_status: "none_readonly",
                    }),
                ],
            }),
        )
        await mock.on(
            "GET",
            /^\/supplier-portal\/offerings\/?$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                })
            },
        )

        await page.goto("/supplier-portal/tasks")
        const failRow = page
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "BAT-f8-portal-fail" })
        await expect(failRow).toHaveCount(1, { timeout: UI_TIMEOUT })
        await failRow.click()
        const dialog = page.getByRole("dialog")
        await expect(dialog).toContainText("供货价不能高于市场参考价", {
            timeout: UI_TIMEOUT,
        })
        await expect(dialog).toContainText("执行失败")
        await page.locator("#my-transfer-preview-footer-close").click()

        const cancelRow = page
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "EXP-f8-portal-cancel" })
        await expect(cancelRow).toHaveCount(1, { timeout: UI_TIMEOUT })
        await cancelRow.click()
        await expect(dialog).toContainText("导出已取消", {
            timeout: UI_TIMEOUT,
        })
        await expect(
            page.locator("#background-jobs-export-f8-portal-cancel-download"),
        ).toHaveCount(0)
        await page.locator("#my-transfer-preview-footer-close").click()

        // read_only 角色仍可查看历史任务，但不可发起批量修改
        mock.setPortalProfile({ role: "read_only" })
        await page.goto("/supplier-portal/tasks")
        await expect(
            page.locator("#my-transfers-table tbody tr"),
        ).toHaveCount(2, { timeout: UI_TIMEOUT })

        await page.goto("/supplier-portal/offerings")
        await expect(
            page.getByText(/当前账号可查看资料；提交申请和更新可供请联系/),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(
            page.locator("#supplier-portal-batch-availability"),
        ).toHaveCount(0)
    })
})

test.describe("Tier 3 Pairwise Combinatorial Matrix (8 tests)", () => {
    test("Matrix 1: export × non-admin × 1440x900 × normal-motion × sse-connected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 1440, height: 900 })
        await page.emulateMedia({ reducedMotion: "no-preference" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "m1-sales",
                    account: "xiaoshou",
                    role_ids: ["role-sales"],
                    permissions: ["sellable_sku:list", "customer:list"],
                },
            }),
        )
        await stubSellablePool(mock)
        mock.setTransferResult("dt-m1", {
            file_name: "m1-pool.xlsx",
            content_type:
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            content_base64: Buffer.from("m1-xlsx").toString("base64"),
        })
        await mock.on("POST", /^\/account\/data-transfers\/?$/, async (_r, ctx) => {
            const task = mock.upsertTask(
                makeExportTask({
                    id: "dt-m1",
                    status: "running",
                    transfer_kind: "product_pool_excel",
                    file_name: "m1-pool.xlsx",
                    can_download: false,
                }),
            )
            await ctx.fulfillJson({
                id: task.id,
                job_no: task.task_no,
                status: "running",
                processed_count: 0,
                total_count: 1,
                finished_at: null,
                result_file_asset_id: null,
            })
        })

        await page.goto("/master-data/sellable-items")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        const frame = workPage(page)
        const triggerBtn = frame.locator(
            "#master-data-sellable-items-list-export",
        )
        await expect(triggerBtn).toBeVisible({ timeout: UI_TIMEOUT })
        await triggerBtn.click()
        const extMenu = frame.locator(
            "#master-data-sellable-items-export-external",
        )
        await expect(extMenu).toBeVisible({ timeout: UI_TIMEOUT })
        const expectedOrigin = await centerOfLocator(extMenu)
        const expectedTarget = await centerOfLocator(
            page.locator("#workspace-topbar-tasks-trigger"),
        )
        const flight = await recordNavDeliveryFlight(page, () => extMenu.click())
        assertBezierTrajectory(flight, { expectedOrigin, expectedTarget })
        expect(flight.pulseSeen).toBe(true)

        mock.transitionTask(
            "dt-m1",
            {
                status: "succeeded",
                is_active: false,
                can_download: true,
                stage_label: "导出文件已就绪",
                result_expires_at:
                    Math.floor(Date.now() / 1000) + 7 * 24 * 60 * 60,
            },
            { pushSse: true },
        )
        await openTasksPopover(page)
        const card = taskCard(page, "dt-m1")
        await expect(card).toHaveAttribute("data-task-status", "succeeded", {
            timeout: UI_TIMEOUT,
        })
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "none_readonly",
        )
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)
        expect(
            mock.requests.filter((r) =>
                r.pathname.startsWith("/admin/background-jobs"),
            ),
        ).toHaveLength(0)
    })

    test("Matrix 2: preview_import (inquiry_preview) × admin × 390x844 × reduced-motion × sse-disconnected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 390, height: 844 })
        await page.emulateMedia({ reducedMotion: "reduce" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "m2-prev",
                        status: "running",
                        is_active: true,
                        stage: "parsing",
                        stage_label: "正在解析询价明细",
                        business_effect_status: "not_yet_applied",
                    }),
                ],
            }),
        )
        mock.setSseErrorMode(true)

        await page.goto("/workspace/tasks")
        const popover = await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        const card = taskCard(page, "m2-prev")
        await expect(card).toHaveAttribute("data-task-status", "running", {
            timeout: UI_TIMEOUT,
        })

        // SSE 断开下由受控轮询从 running 收敛到 review_pending
        mock.transitionTask(
            "m2-prev",
            {
                status: "review_pending",
                is_active: false,
                stage: "ready_for_confirm",
                stage_label: "预览已就绪，待核对确认",
                business_effect_status: "not_yet_applied",
                resume_state: "ready",
            },
            { pushSse: false },
        )
        await expect(card).toHaveAttribute(
            "data-task-status",
            "review_pending",
            { timeout: UI_TIMEOUT },
        )
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "not_yet_applied",
        )
        await expect(card).toContainText(/尚未生效|未生效/)
        await expect(
            card.getByRole("button", { name: "核对并确认" }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expectNoHorizontalOverflow(popover)
        await expectNoHorizontalOverflow(page.locator("html"))
    })

    test("Matrix 3: batch_write (supply_batch) × non-admin × 390x844 × normal-motion × sse-connected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 390, height: 844 })
        await page.emulateMedia({ reducedMotion: "no-preference" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "m3-proc",
                    account: "caigou",
                    role_ids: ["role-procurement"],
                    permissions: ["supplier_offering:list"],
                },
                initialTasks: [
                    makeBatchWriteTask({
                        id: "m3-batch",
                        status: "running",
                        is_active: true,
                        processed_count: 1,
                        total_count: 5,
                        success_count: 1,
                        failed_count: 0,
                        unknown_count: 0,
                        business_effect_status: "not_yet_applied",
                        can_recover: false,
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)
        const popover = await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)
        const card = taskCard(page, "m3-batch")
        await expect(card).toHaveAttribute("data-task-status", "running", {
            timeout: UI_TIMEOUT,
        })

        mock.transitionTask(
            "m3-batch",
            {
                status: "partially_succeeded",
                is_active: false,
                processed_count: 5,
                total_count: 5,
                success_count: 2,
                failed_count: 1,
                unknown_count: 2,
                business_effect_status: "unknown_needs_reconcile",
                can_recover: true,
            },
            { pushSse: true },
        )
        await expect(card).toHaveAttribute(
            "data-task-status",
            "partially_succeeded",
            { timeout: 1500 },
        )
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "unknown_needs_reconcile",
        )
        await expect(card).toContainText(/勿重复提交|不要重复提交/)
        await expect(
            card.getByRole("button", { name: "核对提交结果" }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expectNoHorizontalOverflow(popover)
        await expectNoHorizontalOverflow(page.locator("html"))
    })

    test("Matrix 4: row_import (PRODUCT_IMPORT) × admin × 1440x900 × reduced-motion × sse-connected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 1440, height: 900 })
        await page.emulateMedia({ reducedMotion: "reduce" })

        const now = Math.floor(Date.now() / 1000)
        const mock = registerMock(await createTaskCenterMock(page.context()))
        await mock.on("GET", /^\/account\/regions$/, async (_r, ctx) => {
            await ctx.fulfillJson([])
        })
        await mock.on("GET", /^\/admin\/products$/, async (_r, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 100,
            })
        })
        for (const prefix of [
            /^\/admin\/product-categories$/,
            /^\/admin\/product-brands$/,
            /^\/admin\/suppliers$/,
            /^\/admin\/unit-of-measures$/,
        ]) {
            await mock.on("GET", prefix, async (_r, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 100,
                })
            })
        }
        await mock.on(
            "GET",
            /^\/admin\/(?:business-people|procurement-people)(?:\/selected)?$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    items: [],
                    total: 0,
                    page: 1,
                    page_size: 20,
                    scope_version: "mock-people-v1",
                    policy_version: 1,
                    organization_version: 1,
                    as_of: new Date().toISOString(),
                    empty_reason: null,
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    upload_id: "up-m4",
                    object_key: "imports/up-m4.xlsx",
                    part_size: 5 * 1024 * 1024,
                    total_parts: 1,
                    part_url_ttl_secs: 300,
                })
            },
        )
        await mock.on(
            "GET",
            /^\/admin\/products\/import-uploads\/up-m4\/parts\/1$/,
            async (_r, ctx) => {
                await ctx.fulfillJson({
                    url: `${mock.apiOrigin}/mock-presigned-put/up-m4/1`,
                    expires_in_secs: 300,
                })
            },
        )
        await mock.on(
            "PUT",
            /^\/mock-presigned-put\/up-m4\/1$/,
            async (route) => {
                await route.fulfill({
                    status: 200,
                    headers: {
                        "access-control-allow-origin": "*",
                        "access-control-expose-headers": "etag",
                        etag: '"mock-etag-m4"',
                    },
                    body: "",
                })
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/products\/import-uploads\/up-m4\/complete$/,
            async (_r, ctx) => {
                const job = mock.upsertTask(
                    makeRowImportTask({
                        id: "m4-row-imp",
                        status: "running",
                        processed_count: 25,
                        total_count: 100,
                        success_count: 24,
                        failed_count: 1,
                        can_cancel: true,
                        business_effect_status: "partially_applied",
                    }),
                )
                await ctx.fulfillJson({
                    id: job.id,
                    job_no: job.task_no,
                    status: job.status,
                    file_name: job.file_name,
                    total_count: job.total_count,
                    processed_count: job.processed_count,
                    success_count: job.success_count,
                    skipped_count: 0,
                    failed_count: job.failed_count,
                    started_at: job.started_at ?? now,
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
            [["SPU-M4-1", "矩阵导入商品", "测试品牌", "测试分类"]],
        )

        await page.goto("/master-data/products")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        const frame = workPage(page)
        const triggerBtn = frame.locator("#master-data-products-list-import")
        await expect(triggerBtn).toBeVisible({ timeout: UI_TIMEOUT })
        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(
            page.locator("#workspace-topbar-tasks-trigger"),
        )

        await triggerBtn.click()
        await frame.locator("#product-import-file").setInputFiles({
            name: "商品导入.xlsx",
            mimeType:
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            buffer: xlsxBuffer,
        })
        const flight = await recordNavDeliveryFlight(page, () =>
            frame.locator("#product-import-submit").click(),
        )
        assertBezierTrajectory(flight, {
            expectedOrigin,
            expectedTarget,
            expectReducedMotion: true,
        })

        await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toBeVisible({ timeout: UI_TIMEOUT })

        const card = taskCard(page, "m4-row-imp")
        await expect(card).toContainText(/25\s*\/\s*100/, {
            timeout: UI_TIMEOUT,
        })
        await expect(card).toContainText("逐行即时生效")
        await expect(card.getByRole("button", { name: "取消任务" })).toBeVisible({
            timeout: UI_TIMEOUT,
        })

        mock.transitionTask(
            "m4-row-imp",
            {
                processed_count: 60,
                success_count: 58,
                failed_count: 2,
            },
            { pushSse: true },
        )
        await expect(card).toContainText(/60\s*\/\s*100/, {
            timeout: 1500,
        })
    })

    test("Matrix 5: business_task (SUPPLIER_CATALOG_SYNC) × admin × 390x844 × normal-motion × sse-disconnected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 390, height: 844 })
        await page.emulateMedia({ reducedMotion: "no-preference" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBusinessTask({
                        id: "m5-sync",
                        domain_job_type: "SUPPLIER_CATALOG_SYNC",
                        title: "供应商商品目录同步",
                        status: "running",
                        stage_label: "正在同步目录",
                        target_route: "/supplier-api/catalog?connectionId=c1",
                    }),
                ],
            }),
        )
        mock.setSseErrorMode(true)

        await page.goto("/workspace/tasks")
        const popover = await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        const card = taskCard(page, "m5-sync")
        await expect(card).toHaveAttribute("data-task-status", "running")

        // SSE 断开下由受控轮询完成状态收敛
        mock.transitionTask(
            "m5-sync",
            {
                status: "succeeded",
                is_active: false,
                stage_label: "目录同步已完成",
                business_effect_status: "fully_applied",
                success_count: 30,
            },
            { pushSse: false },
        )
        await expect(card).toHaveAttribute("data-task-status", "succeeded", {
            timeout: UI_TIMEOUT,
        })
        await expect(card).toContainText("30")
        await expect(
            card.getByRole("button", { name: "查看同步目录" }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expectNoHorizontalOverflow(popover)
        await expectNoHorizontalOverflow(page.locator("html"))
    })

    test("Matrix 6: preview_import (ContractImport Tier B) × non-admin × 1440x900 × normal-motion × sse-disconnected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 1440, height: 900 })
        await page.emulateMedia({ reducedMotion: "no-preference" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "m6-sales",
                    account: "xiaoshou",
                    role_ids: ["role-sales"],
                    permissions: ["contract:list", "contract:create"],
                },
                initialTasks: [
                    makeContractImportTask({
                        id: "m6-ctr",
                        source: "contract_import",
                        status: "running",
                        stage: "ocr",
                        stage_label: "正在识别合同文本",
                    }),
                ],
            }),
        )
        mock.setSseErrorMode(true)

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)
        const card = taskCard(page, "m6-ctr")
        await expect(card).toHaveAttribute("data-task-source", "contract_import")

        mock.transitionTask(
            "m6-ctr",
            {
                status: "review_pending",
                is_active: false,
                stage: "preparing_review",
                stage_label: "待人工核对确认",
                business_effect_status: "not_yet_applied",
            },
            { pushSse: false },
        )
        await expect(card).toHaveAttribute(
            "data-task-status",
            "review_pending",
            { timeout: UI_TIMEOUT },
        )
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "not_yet_applied",
        )
        await expect(card).toContainText(/尚未生效|待.*核对确认/)
        await expect(
            card.getByRole("button", { name: "去核对并确认" }),
        ).toBeVisible({ timeout: UI_TIMEOUT })
    })

    test("Matrix 7: batch_write (portal_batch) × portal(maintainer) × 390x844 × reduced-motion × polling", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 390, height: 844 })
        await page.emulateMedia({ reducedMotion: "reduce" })

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                session: "supplier-portal",
                initialTasks: [
                    makeBatchWriteTask({
                        id: "m7-portal",
                        transfer_kind: "portal_batch",
                        status: "running",
                        is_active: true,
                        processed_count: 0,
                        total_count: 3,
                        success_count: 0,
                        failed_count: 0,
                        unknown_count: 0,
                        business_effect_status: "not_yet_applied",
                        can_recover: false,
                    }),
                ],
            }),
        )
        mock.setTransferContext("m7-portal", {
            kind: "portal_batch",
            context: { mode: "availability" },
            can_cancel: false,
            can_recover: true,
            resume_state: "ready",
            resume_reason: null,
            preview_expires_at: null,
        })
        mock.setTransferResult("m7-portal", {
            file_name: "m7.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "u1",
                            status: "unknown",
                            message: "结果待确认",
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        await page.goto("/supplier-portal/tasks")
        const row = page
            .locator("#my-transfers-table tbody tr")
            .filter({ hasText: "BAT-m7-portal" })
        await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT })

        mock.transitionTask(
            "m7-portal",
            {
                status: "partially_succeeded",
                is_active: false,
                processed_count: 3,
                total_count: 3,
                success_count: 2,
                unknown_count: 1,
                business_effect_status: "unknown_needs_reconcile",
                can_recover: true,
            },
            { pushSse: false },
        )
        await expect(row).toContainText(/部分成功/, { timeout: UI_TIMEOUT })
        await row.click()

        const dialog = page.getByRole("dialog")
        await expect(dialog).toContainText("不会重复提交本批业务", {
            timeout: UI_TIMEOUT,
        })
        await expect(
            page.locator("#background-jobs-batch-m7-portal-recover"),
        ).toBeVisible({ timeout: UI_TIMEOUT })
        await expectNoHorizontalOverflow(page.locator("html"))
    })

    test("Matrix 8: business_task (SalesSelectionPrepareTask Tier B) × non-admin × 1440x900 × reduced-motion × sse-connected", async ({
        page,
    }) => {
        await page.setViewportSize({ width: 1440, height: 900 })
        await page.emulateMedia({ reducedMotion: "reduce" })

        const now = Math.floor(Date.now() / 1000)
        const bookDetail = {
            id: "m8-sel",
            book_no: "XB-M8-1",
            customer_id: "cust-m8",
            customer_name: "矩阵选品客户",
            form: "SINGLE_SKU",
            selection_form: "SINGLE_SKU",
            submit_mode: "BY_QUANTITY",
            source_kind: "FILTER",
            pool_filter: { q: "礼盒" },
            status: "PENDING_PUBLISH",
            access_password_set: true,
            display_count: 1,
            removed_count: 0,
            missing_image_count: 0,
            items: [],
            tiers: [],
            version: 1,
            created_at: now,
        }

        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "m8-sales",
                    account: "xiaoshou",
                    role_ids: ["role-sales"],
                    permissions: [
                        "sales_selection_booklet:list",
                        "sales_selection_booklet:get",
                        "sales_selection_booklet:prepare",
                    ],
                },
            }),
        )
        await mock.on(
            "GET",
            /^\/admin\/sales-selection-books\/m8-sel$/,
            async (_r, ctx) => {
                await ctx.fulfillJson(bookDetail)
            },
        )
        await mock.on(
            "POST",
            /^\/admin\/sales-selection-books\/m8-sel\/prepare$/,
            async (_r, ctx) => {
                mock.upsertTask(
                    makeSelectionPrepareTask({
                        id: "m8-sel",
                        source: "sales_selection_prepare",
                        status: "running",
                        stage: "SEARCH",
                        stage_label: "正在建立选品索引",
                        target_route: "/sales/selection/m8-sel",
                    }),
                )
                await ctx.fulfillJson({
                    ...bookDetail,
                    status: "PREPARING",
                    version: 2,
                })
            },
        )

        await page.goto("/sales/selection/m8-sel")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        const frame = workPage(page)
        const reprepareBtn = frame.locator("#sales-selection-detail-reprepare")
        await expect(reprepareBtn).toBeVisible({ timeout: UI_TIMEOUT })
        await reprepareBtn.click()

        const submitReprepare = frame.locator("#selection-reprepare-submit")
        await expect(submitReprepare).toBeVisible({ timeout: UI_TIMEOUT })
        const expectedOrigin = await centerOfLocator(submitReprepare)
        const expectedTarget = await centerOfLocator(
            page.locator("#workspace-topbar-tasks-trigger"),
        )
        const flight = await recordNavDeliveryFlight(page, () =>
            submitReprepare.click(),
        )
        assertBezierTrajectory(flight, {
            expectedOrigin,
            expectedTarget,
            originTolerancePx: 40,
            expectReducedMotion: true,
        })

        await openTasksPopover(page)
        await expect(
            page.locator("#workspace-tasks-open-background-jobs"),
        ).toHaveCount(0)

        const card = taskCard(page, "m8-sel")
        await expect(card).toHaveAttribute(
            "data-task-source",
            "sales_selection_prepare",
        )
        mock.transitionTask(
            "m8-sel",
            {
                status: "succeeded",
                is_active: false,
                stage: "WRITE",
                stage_label: "选品册已生成",
                business_effect_status: "fully_applied",
            },
            { pushSse: true, topics: ["selection"] },
        )
        await expect(card).toHaveAttribute("data-task-status", "succeeded", {
            timeout: 1500,
        })
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "fully_applied",
        )
    })
})

test.describe("Tier 4 Real-World Application Scenarios (5 tests)", () => {
    test("Scenario 1: Non-admin triggers product_pool_excel export -> Bezier star lands on topnav -> switches tab -> SSE completes -> downloads", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "s1-sales",
                    account: "xiaoshou",
                    name: "周晓彤",
                    role_ids: ["role-sales"],
                    permissions: ["sellable_sku:list", "sales_order:list"],
                },
            }),
        )
        await stubSellablePool(mock)
        await mock.on("GET", /^\/admin\/sales-orders\/?$/, async (_r, ctx) => {
            await ctx.fulfillJson({
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
            })
        })
        mock.setTransferResult("scn-1-exp", {
            file_name: "商品池外部导出.xlsx",
            content_type:
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            content_base64: Buffer.from("excel-bytes-ok").toString("base64"),
        })
        await mock.on("POST", /^\/account\/data-transfers\/?$/, async (_r, ctx) => {
            const task = mock.upsertTask(
                makeExportTask({
                    id: "scn-1-exp",
                    status: "running",
                    transfer_kind: "product_pool_excel",
                    file_name: "商品池外部导出.xlsx",
                    stage_label: "正在生成商品池 Excel",
                    can_download: false,
                    target_route: "/master-data/sellable-items",
                }),
            )
            await ctx.fulfillJson({
                id: task.id,
                job_no: task.task_no,
                status: "running",
                processed_count: 0,
                total_count: 1,
                finished_at: null,
                result_file_asset_id: null,
            })
        })

        await page.goto("/master-data/sellable-items")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        const frame = workPage(page)
        await frame.locator("#master-data-sellable-items-list-export").click()
        const exportExternal = frame.locator(
            "#master-data-sellable-items-export-external",
        )
        await expect(exportExternal).toBeVisible({ timeout: UI_TIMEOUT })
        const origin = await centerOfLocator(exportExternal)
        const target = await centerOfLocator(
            page.locator("#workspace-topbar-tasks-trigger"),
        )
        const flight = await recordNavDeliveryFlight(page, () =>
            exportExternal.click(),
        )
        assertBezierTrajectory(flight, {
            expectedOrigin: origin,
            expectedTarget: target,
        })

        // 切到销售单页签，然后通过 SSE 推进导出完成
        await page.goto("/sales/orders")
        mock.transitionTask(
            "scn-1-exp",
            {
                status: "succeeded",
                is_active: false,
                can_download: true,
                stage_label: "导出文件已就绪",
                result_expires_at:
                    Math.floor(Date.now() / 1000) + 7 * 24 * 60 * 60,
            },
            { pushSse: true },
        )

        await openTasksPopover(page)
        const card = taskCard(page, "scn-1-exp")
        await expect(card).toHaveAttribute("data-task-status", "succeeded", {
            timeout: UI_TIMEOUT,
        })
        const [download] = await Promise.all([
            page.waitForEvent("download"),
            card.getByRole("button", { name: /下载/ }).first().click(),
        ])
        expect(download.suggestedFilename()).toBe("商品池外部导出.xlsx")
        expect(await readDownloadText(download)).toBe("excel-bytes-ok")
    })

    test("Scenario 2: Sales user uploads inquiry_preview -> closes dialog -> resumes review_pending ('业务尚未生效 -> 去核对并确认') from topnav without duplicate import", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makePreviewImportTask({
                        id: "scn-2-prev",
                        status: "running",
                        transfer_kind: "inquiry_preview",
                        stage: "parsing",
                        stage_label: "正在解析询价明细",
                        business_effect_status: "not_yet_applied",
                        target_route: "/sales/inquiries/inq-scn-2",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        mock.transitionTask(
            "scn-2-prev",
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

        await openTasksPopover(page)
        const card = taskCard(page, "scn-2-prev")
        await expect(card).toHaveAttribute(
            "data-task-status",
            "review_pending",
            { timeout: UI_TIMEOUT },
        )
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "not_yet_applied",
        )
        await expect(card).toContainText(/尚未生效|未生效/)
        await expect(card).toContainText(/去核对并确认|核对并确认|继续核对/)

        // 确认未重复触发 POST /account/data-transfers
        expect(
            mock.requests.filter(
                (r) =>
                    r.method === "POST" &&
                    r.pathname === "/account/data-transfers",
            ),
        ).toHaveLength(0)
    })

    test("Scenario 3: Supplier offering supply_batch hits partial failure + unknown rows -> attention badge -> duplicate resubmit blocked -> reconcile via recovery", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeBatchWriteTask({
                        id: "scn-3-batch",
                        status: "partially_succeeded",
                        success_count: 8,
                        failed_count: 1,
                        unknown_count: 2,
                        business_effect_status: "unknown_needs_reconcile",
                        can_recover: true,
                    }),
                ],
            }),
        )
        mock.setTransferResult("scn-3-batch", {
            file_name: "scn-3.json",
            content_type: "application/json",
            content_base64: Buffer.from(
                JSON.stringify({
                    rows: [
                        {
                            row_id: "r1",
                            status: "succeeded",
                            result: { offering_id: "off-1" },
                        },
                        {
                            row_id: "r2",
                            status: "failed",
                            error: "起订量错误",
                        },
                        {
                            row_id: "r3",
                            status: "unknown",
                            message: "网络中断待核对",
                        },
                    ],
                }),
                "utf8",
            ).toString("base64"),
        })

        await page.goto("/workspace/tasks")
        const badge = page.locator("#workspace-topbar-tasks-badge")
        await expect(badge).toBeVisible({ timeout: UI_TIMEOUT })
        await expect(badge).toContainText("1")

        await openTasksPopover(page)
        const card = taskCard(page, "scn-3-batch")
        await expect(card).toContainText(/勿重复提交|不要重复提交/)
        await expect(
            card.getByRole("button", { name: /重新提交|再次批量提交/ }),
        ).toHaveCount(0)

        await card
            .getByRole("button", { name: /核对提交结果|核对待确认结果/ })
            .first()
            .click()
        await expect
            .poll(
                () =>
                    mock.requests.some(
                        (r) =>
                            r.method === "POST" &&
                            r.pathname ===
                                "/account/data-transfers/scn-3-batch/recover",
                    ),
                { timeout: UI_TIMEOUT },
            )
            .toBe(true)
    })

    test("Scenario 4: Master-data operator starts PRODUCT_IMPORT -> cancels mid-flight from topnav box -> verifies non-rollback partial-commit and failure items", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                profile: {
                    userid: "scn4-op",
                    account: "yunying",
                    role_ids: ["role-operations"],
                    permissions: ["product:list", "product:create"],
                },
                initialTasks: [
                    makeRowImportTask({
                        id: "scn-4-imp",
                        domain_job_type: "PRODUCT_IMPORT",
                        status: "running",
                        total_count: 50,
                        processed_count: 20,
                        success_count: 18,
                        failed_count: 2,
                        can_cancel: true,
                        business_effect_status: "partially_applied",
                    }),
                ],
            }),
        )
        mock.setJobItems("scn-4-imp", [
            {
                id: "item-bad-1",
                background_job_id: "scn-4-imp",
                item_no: 1,
                object_type: "product_import_row",
                object_id: "SKU-ERR-01",
                worksheet_name: "商品导入",
                source_row_no: 6,
                status: "failed",
                result_code: "INVALID_CATEGORY",
                result_summary: "产品类别不存在",
                result_object_type: null,
                result_object_id: null,
            },
        ])

        await page.goto("/workspace/tasks")
        await openTasksPopover(page)

        const card = taskCard(page, "scn-4-imp")
        await card.getByRole("button", { name: /取消/ }).first().click()
        const confirmBtn = page
            .getByRole("dialog")
            .getByRole("button", { name: /确认取消|确定|取消任务/ })
            .first()
        if (await confirmBtn.isVisible().catch(() => false)) {
            await confirmBtn.click()
        }

        await expect(card).toHaveAttribute("data-task-status", "cancelled", {
            timeout: UI_TIMEOUT,
        })
        await expect(card).toHaveAttribute(
            "data-business-effect",
            "partially_applied",
        )
        await expect(card).toContainText(/不.*回滚|仍保持生效|已提交行.*生效/)
    })

    test("Scenario 5: Concurrent Tier A + Tier B workspace tracks 4 tasks simultaneously with filters & live SSE transitions", async ({
        page,
    }) => {
        const mock = registerMock(
            await createTaskCenterMock(page.context(), {
                initialTasks: [
                    makeContractImportTask({
                        id: "scn5-ctr",
                        source: "contract_import",
                        status: "running",
                        stage: "ocr",
                        stage_label: "正在 OCR 识别合同",
                    }),
                    makeBusinessTask({
                        id: "scn5-sync",
                        domain_job_type: "SUPPLIER_CATALOG_SYNC",
                        title: "供应商商品目录同步",
                        status: "running",
                        stage_label: "正在同步目录",
                    }),
                    makeBusinessTask({
                        id: "scn5-hc",
                        domain_job_type: "SUPPLIER_HEALTH_CHECK",
                        title: "供应商连接器健康检查",
                        status: "succeeded",
                        stage_label: "连接健康",
                    }),
                    makeSelectionPrepareTask({
                        id: "scn5-sel",
                        source: "sales_selection_prepare",
                        status: "running",
                        stage: "IMAGES",
                        stage_label: "正在处理选品图片",
                    }),
                ],
            }),
        )

        await page.goto("/workspace/tasks")
        await expect
            .poll(() => mock.sseConnectionCount(), { timeout: UI_TIMEOUT })
            .toBeGreaterThanOrEqual(1)

        await openTasksPopover(page)
        await page.locator("#workspace-tasks-filter-all").click()
        for (const id of ["scn5-ctr", "scn5-sync", "scn5-hc", "scn5-sel"]) {
            await expect(taskCard(page, id)).toBeVisible({
                timeout: UI_TIMEOUT,
            })
        }

        // 筛选进行中：应只见 3 个运行中任务，不见已完成的 scn5-hc
        await page.locator("#workspace-tasks-filter-active").click()
        await expect(taskCard(page, "scn5-ctr")).toBeVisible()
        await expect(taskCard(page, "scn5-sync")).toBeVisible()
        await expect(taskCard(page, "scn5-sel")).toBeVisible()
        await expect(taskCard(page, "scn5-hc")).toHaveCount(0)

        // 通过 SSE 把合同 OCR 推进至 review_pending，把选品准备推进至 succeeded
        mock.transitionTask(
            "scn5-ctr",
            {
                status: "review_pending",
                is_active: false,
                stage: "preparing_review",
                stage_label: "识别完成，待核对确认",
                business_effect_status: "not_yet_applied",
            },
            { pushSse: true, topics: ["jobs"] },
        )
        mock.transitionTask(
            "scn5-sel",
            {
                status: "succeeded",
                is_active: false,
                stage: "WRITE",
                stage_label: "选品册已生成",
                business_effect_status: "fully_applied",
            },
            { pushSse: true, topics: ["selection", "jobs"] },
        )

        // 切至待处理筛选：合同待确认应可见，已完成的选品准备不可见
        await page.locator("#workspace-tasks-filter-attention").click()
        await expect(taskCard(page, "scn5-ctr")).toHaveAttribute(
            "data-task-status",
            "review_pending",
            { timeout: UI_TIMEOUT },
        )
        await expect(taskCard(page, "scn5-sel")).toHaveCount(0)
    })
})

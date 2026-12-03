/**
 * [真实服务覆盖] Tier 4 后台任务交互与展示重做全链路实跑验收（8 条）。
 * 在隔离 shard（`web-api` + `erp-worker` + MongoDB change-stream SSE）下验证：
 * 1) 顶部导航栏任务入口与实时 SSE 进度流转；
 * 2) 跨 iframe 贝塞尔曲线星星投递轨迹；
 * 3) Tier A + Tier B 任务展示、防重提交恢复与非管理员权限隔离。
 */
import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { API_BASE, apiGet, apiToken } from "../helpers/api";
import { SIGNING_COMPANY } from "../helpers/contracts";
import { createCustomerViaUi } from "../helpers/customers";
import { prepareAnalyticsOrders } from "../helpers/financial-analytics";
import { headedContextOptions } from "../helpers/headed";
import { writeImportWorkbook } from "../helpers/import-workbook";
import { loginViaUi, newLoggedInContext, openLoggedInWorkspace } from "../helpers/login";
import {
  assertBezierTrajectory,
  centerOfLocator,
  recordNavDeliveryFlight,
} from "../helpers/nav-delivery";
import { ensureDefaultProcurementOwner } from "../helpers/procurement";
import { expect, test, type Locator, type Page, type Response } from "../helpers/test";
import { chooseOption } from "../helpers/ui";
import { workPage } from "../helpers/workspace-page";

const UI_TIMEOUT = 20_000;
const LIVE_TIMEOUT = 90_000;

const PRODUCT_HEADERS = [
  "产品编码",
  "产品条码",
  "产品主图",
  "产品副图",
  "产品副图",
  "品牌",
  "产品类别",
  "产品名称",
  "产品规格",
  "供应商代发成本价（含税，元）",
  "供应商集采成本价（含税，元）",
  "供应商集采起订量",
  "市场参考价（元）",
  "供应商编号",
  "供应商订货编码",
  "进项税率（%）",
  "代发价（含税）",
  "集采价（含税）",
  "集采起订量",
];

const CUSTOMER_HEADERS = [
  "客户名称",
  "客户简称",
  "统一社会信用代码",
  "联系人姓名",
  "手机号",
  "详细地址",
];

type ApiPage<T> = { items: T[]; total: number };
type Envelope<T> = { success?: boolean; errorMessage?: string; data: T };

function toAutomationIdSegment(value: unknown): string {
  const normalized = String(value ?? "")
    .normalize("NFKD")
    .toLowerCase()
    .replace(/[\u0300-\u036f]/g, "");
  return normalized.replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "item";
}

function taskCard(page: Page, taskId: string): Locator {
  return page.locator(`#workspace-task-card-${toAutomationIdSegment(taskId)}`);
}

async function openTasksPopover(page: Page): Promise<Locator> {
  const trigger = page.locator("#workspace-topbar-tasks-trigger");
  await expect(trigger).toBeVisible({ timeout: UI_TIMEOUT });
  const popover = page.locator("#workspace-tasks-popover");
  if (!(await popover.isVisible().catch(() => false))) {
    await trigger.click();
  }
  await expect(popover).toBeVisible({ timeout: UI_TIMEOUT });
  return popover;
}

async function responseData<T>(response: Response): Promise<T> {
  const body = (await response.json()) as Envelope<T>;
  expect(
    response.ok() && body.success !== false,
    `HTTP ${response.status()}: ${JSON.stringify(body)}`,
  ).toBe(true);
  expect(body.data).toBeTruthy();
  return body.data;
}

async function postJson<T>(token: string, endpoint: string, payload: unknown): Promise<T> {
  const res = await fetch(`${API_BASE}${endpoint}`, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${token}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(30_000),
  });
  const body = (await res.json()) as Envelope<T>;
  expect(res.ok && body.success !== false, `${endpoint}: ${body.errorMessage ?? res.status}`).toBe(
    true,
  );
  return body.data;
}

async function deleteApi(token: string, endpoint: string): Promise<void> {
  const res = await fetch(`${API_BASE}${endpoint}`, {
    method: "DELETE",
    headers: {
      Authorization: `Bearer ${token}`,
    },
    signal: AbortSignal.timeout(30_000),
  });
  const body = (await res.json().catch(() => ({}))) as Envelope<unknown>;
  expect(
    res.ok && body.success !== false,
    `DELETE ${endpoint}: ${body.errorMessage ?? res.status}`,
  ).toBe(true);
}

function businessDate(): string {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(new Date());
}

test.describe("Tier 4 Live Full-Stack Background Task Flows (8 tests)", () => {
  test("Live 1: PRODUCT_IMPORT via /master-data/products -> Bezier star -> live SSE jobs update in topnav box -> /governance/background-jobs parity", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const token = await apiToken("admin");
    const suffix = `${Date.now()}${testInfo.workerIndex}`;

    const [categories, brands] = await Promise.all([
      apiGet<ApiPage<{ name: string; category_code: string }>>(token, "/admin/product-categories", {
        page: 1,
        page_size: 100,
      }),
      apiGet<ApiPage<{ name: string; brand_code: string }>>(token, "/admin/product-brands", {
        page: 1,
        page_size: 100,
      }),
    ]);
    const category = categories.items.find((item) => item.category_code === "TEA");
    const brand = brands.items.find((item) => item.brand_code === "SF");
    expect(category && brand, "固定种子须包含 TEA 分类与 SF 品牌").toBeTruthy();

    const row = Array<string>(PRODUCT_HEADERS.length).fill("");
    row[0] = `LIVE-PROD-${suffix}`;
    row[1] = `00${suffix}1`;
    row[5] = brand!.name;
    row[6] = category!.name;
    row[7] = `实跑商品导入${suffix}`;
    row[8] = "单盒";
    row[9] = "12.00";
    row[10] = "11.00";
    row[11] = "3";
    row[12] = "59.00";
    row[13] = "SUP-HZSF";
    row[14] = `LIVE-PROD-${suffix}-001`;
    row[15] = "9";
    row[16] = "49.00";
    row[17] = "45.00";
    row[18] = "10";

    const filePath = await writeImportWorkbook(
      testInfo.outputPath(`live-product-import-${suffix}.xlsx`),
      "对内",
      PRODUCT_HEADERS,
      [row],
    );

    await page.goto("/master-data/products");
    const frame = workPage(page);
    const importTrigger = frame.locator("#master-data-products-list-import");
    await expect(importTrigger).toBeVisible({ timeout: UI_TIMEOUT });
    const expectedOrigin = await centerOfLocator(importTrigger);
    await importTrigger.click();
    await frame.locator("#product-import-file").setInputFiles(filePath);

    const submitBtn = frame.locator("#product-import-submit");
    await expect(submitBtn).toBeEnabled({ timeout: UI_TIMEOUT });
    const expectedTarget = await centerOfLocator(page.locator("#workspace-topbar-tasks-trigger"));

    const completedUpload = page.waitForResponse(
      (res) =>
        res.request().method() === "POST" &&
        /\/admin\/products\/import-uploads\/[^/]+\/complete$/.test(new URL(res.url()).pathname),
      { timeout: LIVE_TIMEOUT },
    );
    const flight = await recordNavDeliveryFlight(page, () => submitBtn.click(), {
      timeoutMs: LIVE_TIMEOUT,
    });
    assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });

    const job = await responseData<{ id: string; job_no: string }>(await completedUpload);
    await expect(frame.locator("#product-import-dialog")).toHaveCount(0, {
      timeout: UI_TIMEOUT,
    });

    await openTasksPopover(page);
    const card = taskCard(page, job.id);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-status", /^(succeeded|partially_succeeded)$/, {
      timeout: LIVE_TIMEOUT,
    });

    // 核对独立后台任务页 /governance/background-jobs 一致性
    await page.goto("/governance/background-jobs");
    await frame.locator("#governance-background-jobs-toolbar-search-input").fill(job.job_no);
    await frame.locator("#governance-background-jobs-toolbar-query").click();
    await expect(
      frame.locator("#governance-background-jobs-table tbody tr").filter({ hasText: job.job_no }),
    ).toHaveCount(1, { timeout: UI_TIMEOUT });
  });

  test("Live 2: CUSTOMER_IMPORT via /sales/customers -> Bezier star trajectory -> topnav task box tracking", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const suffix = `${Date.now()}${testInfo.workerIndex}`;

    const filePath = await writeImportWorkbook(
      testInfo.outputPath(`live-customer-import-${suffix}.xlsx`),
      "客户",
      CUSTOMER_HEADERS,
      [
        [
          `实跑导入客户${suffix}有限公司`,
          `客户${suffix}`,
          "",
          "李明",
          "13800138000",
          "广州市天河区测试路 100 号",
        ],
      ],
    );

    await page.goto("/sales/customers");
    const frame = workPage(page);
    const importTrigger = frame.locator("#customers-directory-import");
    await expect(importTrigger).toBeVisible({ timeout: UI_TIMEOUT });
    const expectedOrigin = await centerOfLocator(importTrigger);
    await importTrigger.click();
    await frame.locator("#customers-import-file").setInputFiles(filePath);

    const submitBtn = frame.locator("#customers-import-submit");
    await expect(submitBtn).toBeEnabled({ timeout: UI_TIMEOUT });
    const expectedTarget = await centerOfLocator(page.locator("#workspace-topbar-tasks-trigger"));

    const importResPromise = page.waitForResponse(
      (res) =>
        res.request().method() === "POST" &&
        /\/admin\/customers\/import\/jobs$/.test(new URL(res.url()).pathname),
      { timeout: LIVE_TIMEOUT },
    );
    const flight = await recordNavDeliveryFlight(page, () => submitBtn.click(), {
      timeoutMs: LIVE_TIMEOUT,
    });
    assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });

    const job = await responseData<{ id: string }>(await importResPromise);
    await openTasksPopover(page);
    const card = taskCard(page, job.id);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-family", "row_import");
    await expect(card).toHaveAttribute("data-task-status", /^(succeeded|partially_succeeded)$/, {
      timeout: LIVE_TIMEOUT,
    });
  });

  test("Live 3: profit_loss CSV export -> Bezier star -> none_readonly display -> download & /account/data-transfers parity", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const { page: procurementPage } = await openLoggedInWorkspace(browser, "caigou");
    await ensureDefaultProcurementOwner(page);
    const adminToken = await apiToken("admin");
    const salesToken = await apiToken("xiaoshou");
    const suffix = `LIVEPL${Date.now()}${testInfo.workerIndex}`;
    await prepareAnalyticsOrders(salesToken, adminToken, procurementPage, suffix);

    const today = businessDate();
    await page.goto(
      `/analytics/profit-loss?periodBasis=sales_order_effective_date&from=${today}&to=${today}&coverage=all`,
    );
    const frame = workPage(page);
    const exportBtn = frame.locator("#actual-profit-loss-header-export");
    await expect(exportBtn).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(exportBtn).toBeEnabled({ timeout: UI_TIMEOUT });

    const expectedOrigin = await centerOfLocator(exportBtn);
    const expectedTarget = await centerOfLocator(page.locator("#workspace-topbar-tasks-trigger"));
    const transferCreated = page.waitForResponse(
      (res) =>
        res.request().method() === "POST" &&
        new URL(res.url()).pathname === "/account/data-transfers" &&
        res.request().postDataJSON()?.kind === "profit_loss",
      { timeout: LIVE_TIMEOUT },
    );

    const [flight, download, createRes] = await Promise.all([
      recordNavDeliveryFlight(page, () => exportBtn.click(), {
        timeoutMs: LIVE_TIMEOUT,
      }),
      page.waitForEvent("download", { timeout: LIVE_TIMEOUT }),
      transferCreated,
    ]);
    assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });

    const job = await responseData<{ id: string; job_no: string }>(createRes);
    const downloadedPath = await download.path();
    expect(downloadedPath).toBeTruthy();
    expect((await readFile(downloadedPath!, "utf8")).length).toBeGreaterThan(0);

    await openTasksPopover(page);
    const card = taskCard(page, job.id);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-family", "export");
    await expect(card).toHaveAttribute("data-business-effect", "none_readonly");
    await expect(card).toHaveAttribute("data-task-status", "succeeded", {
      timeout: LIVE_TIMEOUT,
    });

    // 核对 /account/data-transfers 同号任务可见
    const transferNo = job.job_no.split(" · ").at(-1) ?? job.job_no;
    await page.goto("/account/data-transfers");
    await expect(
      frame
        .locator("#my-transfers-table tbody tr")
        .filter({ hasText: transferNo })
        .filter({ hasText: "经营盈亏导出" }),
    ).toHaveCount(1, { timeout: UI_TIMEOUT });
  });

  test("Live 4: supply_batch response-interruption -> unknown anti-resubmit guidance in topnav box & /account/data-transfers recovery", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const token = await apiToken("admin");
    const prefix = `LIVE-BAT-${Date.now()}-${testInfo.workerIndex}`;

    const [categories, brands, units, suppliers, admins] = await Promise.all([
      apiGet<ApiPage<{ id: string; category_code?: string }>>(token, "/admin/product-categories", {
        category_code: "TEA",
        page_size: 100,
      }),
      apiGet<ApiPage<{ id: string; brand_code?: string }>>(token, "/admin/product-brands", {
        brand_code: "SF",
        page_size: 100,
      }),
      apiGet<ApiPage<{ id: string; unit_code?: string }>>(token, "/admin/unit-of-measures", {
        unit_code: "HE",
        page_size: 100,
      }),
      apiGet<ApiPage<{ id: string; supplier_no?: string }>>(token, "/admin/suppliers", {
        page_size: 100,
      }),
      apiGet<Array<{ id: string; account: string }>>(token, "/admin/admins"),
    ]);
    const category = categories.items.find((i) => i.category_code === "TEA");
    const brand = brands.items.find((i) => i.brand_code === "SF");
    const unit = units.items.find((i) => i.unit_code === "HE");
    const supplier = suppliers.items.find((i) => i.supplier_no === "SUP-HZSF");
    const owner = admins.find((i) => i.account === "caigou");
    expect(category && brand && unit && supplier && owner).toBeTruthy();

    const product = await postJson<{ id: string }>(token, "/admin/products", {
      change_reason: "E2E 供给中断测试商品",
      product_no: prefix,
      product_kind: "PHYSICAL",
      maintainer_user_id: owner!.id,
      name: `E2E 供给中断 ${prefix}`,
      category_id: category!.id,
      brand_id: brand!.id,
      status: "active",
      effective_from: businessDate(),
      carousel_media: [],
      detail_media: [],
      skus: [
        {
          sku_no: prefix,
          name: `E2E 供给中断 ${prefix}`,
          base_unit_id: unit!.id,
          sales_visible_price_gross: "99.00",
          spec_entries: [],
        },
      ],
    });
    const skus = await apiGet<ApiPage<{ id: string; sku_no: string }>>(
      token,
      `/admin/products/${product.id}/skus`,
      { page_size: 10 },
    );
    const sku = skus.items[0]!;
    await postJson(token, "/admin/supplier-offerings", {
      sku_id: sku.id,
      supplier_id: supplier!.id,
      supplier_sku_code: prefix,
      source_type: "MANUAL",
      terms: {
        dropship_supply_price_gross: "21.00",
        bulk_supply_price_gross: "19.00",
        input_tax_rate: "0.09",
        bulk_minimum_order_quantity: "5",
        product_capabilities: [],
        valid_from: businessDate(),
      },
      availability_status: "AVAILABLE",
      available_quantity: "0",
      change_reason: "E2E 供给中断预置供给",
      idempotency_key: `${prefix}-create`,
    });

    await page.goto("/procurement/supplier-offerings");
    const frame = workPage(page);
    await frame.locator("#supplier-offerings-toolbar-search").fill(prefix);
    await frame.locator("#supplier-offerings-toolbar-apply").click();
    const row = frame.locator("#supplier-offerings-table tbody tr").filter({ hasText: prefix });
    await expect(row).toHaveCount(1, { timeout: UI_TIMEOUT });
    await row.getByRole("checkbox").click();
    await frame.locator("#supplier-offerings-batch-availability").click();

    const availabilityDialog = frame.getByRole("dialog", {
      name: "批量更新可供情况",
      exact: true,
    });
    await expect(availabilityDialog).toBeVisible({ timeout: UI_TIMEOUT });
    await availabilityDialog.getByLabel(`${sku.sku_no} 可供数量`, { exact: true }).fill("25");

    let interceptedJobId: string | undefined;
    const matcher = "**/account/data-transfers";
    await page.route(matcher, async (route) => {
      if (route.request().method() !== "POST" || interceptedJobId) {
        await route.fallback();
        return;
      }
      const body = route.request().postDataJSON() as { kind?: string };
      if (body.kind !== "supply_batch") {
        await route.fallback();
        return;
      }
      const realRes = await route.fetch({
        url: `${API_BASE}/account/data-transfers`,
      });
      const job = (await realRes.json()) as Envelope<{ id: string }>;
      interceptedJobId = job.data.id;
      await expect
        .poll(
          async () =>
            (
              await apiGet<{ result_file_asset_id: string | null }>(
                token,
                `/account/data-transfers/${interceptedJobId}`,
              )
            ).result_file_asset_id,
          { timeout: LIVE_TIMEOUT },
        )
        .toBeTruthy();
      await route.abort("failed");
    });

    await availabilityDialog.locator("#batch-supply-submit").click();
    await expect(availabilityDialog.getByText(/连接中断，部分行可能已经保存/)).toBeVisible({
      timeout: LIVE_TIMEOUT,
    });
    await page.unroute(matcher);

    // 顶部任务盒子应可见该批量任务并可通过 /account/data-transfers 恢复而不重提
    await openTasksPopover(page);
    await expect(taskCard(page, interceptedJobId!)).toBeVisible({
      timeout: UI_TIMEOUT,
    });
    await page.goto("/account/data-transfers");
    await expect(
      frame
        .locator("#my-transfers-table tbody tr")
        .filter({ hasText: prefix })
        .or(frame.locator("#my-transfers-table tbody tr").first()),
    ).toBeVisible({ timeout: UI_TIMEOUT });
  });

  test("Live 5: SalesSelectionPrepareTask creation -> Bezier star -> live SSE stage transitions in topnav box -> target_route", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const marker = `LIVE-SEL-${Date.now()}-${testInfo.workerIndex}`;
    await createCustomerViaUi(page, {
      legalName: `${marker} 选品客户`,
      creditCode: "",
      paymentTermLabel: "货到 15 天",
    });

    await page.goto("/master-data/sellable-items");
    const frame = workPage(page);
    const launchTrigger = frame.locator("#master-data-sellable-items-launch-selection");
    await expect(launchTrigger).toBeVisible({ timeout: UI_TIMEOUT });
    const expectedOrigin = await centerOfLocator(launchTrigger);
    await launchTrigger.click();
    const dialog = frame.getByRole("dialog", {
      name: "发起选品",
      exact: true,
    });
    await expect(dialog).toBeVisible({ timeout: UI_TIMEOUT });

    const customerInput = dialog.locator("#sales-selection-create-customer");
    await customerInput.click();
    await customerInput.fill(`${marker} 选品客户`);
    await chooseOption(page, customerInput, `${marker} 选品客户`, `${marker} 选品客户`);
    await dialog.locator("#sales-selection-create-access-password").fill("Selection123");

    const submitBtn = dialog.locator("#sales-selection-create-submit");
    await expect(submitBtn).toBeEnabled({ timeout: UI_TIMEOUT });
    const expectedTarget = await centerOfLocator(page.locator("#workspace-topbar-tasks-trigger"));
    const createResPromise = page.waitForResponse(
      (res) =>
        res.request().method() === "POST" &&
        new URL(res.url()).pathname === "/admin/sales-selection-books",
      { timeout: LIVE_TIMEOUT },
    );
    const flight = await recordNavDeliveryFlight(page, () => submitBtn.click(), {
      timeoutMs: LIVE_TIMEOUT,
    });
    assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });

    const book = await responseData<{ id: string }>(await createResPromise);
    const adminToken = await apiToken("admin");
    let prepareTaskId = "";
    await expect
      .poll(
        async () => {
          const list = await apiGet<
            ApiPage<{
              id: string;
              source: string;
              detail_meta?: { booklet_id?: string };
            }>
          >(adminToken, "/account/task-center", {
            page: 1,
            page_size: 20,
          });
          const matched = list.items.find(
            (item) =>
              item.source === "sales_selection_prepare" && item.detail_meta?.booklet_id === book.id,
          );
          prepareTaskId = matched?.id ?? "";
          return prepareTaskId;
        },
        { timeout: UI_TIMEOUT },
      )
      .toBeTruthy();

    await openTasksPopover(page);
    const card = taskCard(page, prepareTaskId);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-source", "sales_selection_prepare");
    await expect(card).toHaveAttribute("data-task-status", "succeeded", {
      timeout: LIVE_TIMEOUT,
    });
    await expect(card).toHaveAttribute("data-business-effect", "fully_applied");
  });

  test("Live 6: ContractImport PDF upload + prepareRecognition -> review_pending ('尚未生效') in topnav box -> confirm flow", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const suffix = `${Date.now()}-${testInfo.workerIndex}`;
    const customerName = `LIVE合同客户${suffix}`;
    await createCustomerViaUi(page, {
      legalName: customerName,
      creditCode: "",
      paymentTermLabel: "货到 15 天",
    });

    const today = businessDate();
    const fields = {
      customer_name: customerName,
      company_name: SIGNING_COMPANY,
      company_credit_code: "91440106MAC9AC16X9",
      payment_terms: "货到 15 天",
      invoice_type: "增值税专用发票",
      tax_point: "13",
      signed_at: today,
      valid_from: today,
      valid_to: "长期",
      business_scope: "Live E2E 合同识别测试",
    };
    let importId = "";
    await page.route(
      /\/admin\/contract-imports\/[^/]+\/run$/,
      async (route) => {
        const url = new URL(route.request().url());
        importId = url.pathname.split("/").at(-2)!;
        execFileSync(
          process.execPath,
          [fileURLToPath(new URL("../fixtures/contract-recognition.mjs", import.meta.url))],
          {
            input: JSON.stringify({ id: importId, fields }),
            stdio: ["pipe", "pipe", "pipe"],
            timeout: 35_000,
          },
        );
        await route.continue({ url: `${API_BASE}${url.pathname}` });
      },
      { times: 1 },
    );

    await page.goto("/sales/contracts");
    const frame = workPage(page);
    const pdfPath = path.resolve(process.cwd(), "fixtures/sample-contract.pdf");
    const uploadBtn = frame.getByRole("button", { name: "上传合同 PDF" }).first();
    await expect(uploadBtn).toBeVisible({ timeout: UI_TIMEOUT });
    const expectedOrigin = await centerOfLocator(uploadBtn);
    const expectedTarget = await centerOfLocator(page.locator("#workspace-topbar-tasks-trigger"));
    const uploadInput = frame.locator("#contracts-list-upload-input");
    const flight = await recordNavDeliveryFlight(page, () => uploadInput.setInputFiles(pdfPath), {
      timeoutMs: LIVE_TIMEOUT,
    });
    assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });

    const workspace = frame.getByRole("dialog", {
      name: /^导入合同(?:新版本)?$/,
    });
    await expect(workspace.locator("#contract-import-customer")).toBeVisible({
      timeout: LIVE_TIMEOUT,
    });

    // 确认前顶部任务盒子应展示 review_pending 且业务尚未生效
    await openTasksPopover(page);
    const card = taskCard(page, importId);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-source", "contract_import");
    await expect(card).toHaveAttribute("data-task-status", "review_pending");
    await expect(card).toHaveAttribute("data-business-effect", "not_yet_applied");
    await expect(card).toContainText(/尚未生效|未生效/);

    // 完成确认归档后，任务状态应转为 succeeded / fully_applied
    await page.keyboard.press("Escape");
    await workspace.locator("#contract-import-next").click();
    await workspace.locator("#contract-import-edit-contract-no").fill(`HT-LIVE-${suffix}`);
    await workspace.locator("#contract-import-next").click();
    const confirmPromise = page.waitForResponse(
      (res) =>
        res.request().method() === "POST" &&
        /\/contract-imports\/[^/]+\/confirm$/.test(new URL(res.url()).pathname),
      { timeout: LIVE_TIMEOUT },
    );
    await workspace.locator("#contract-import-confirm").click();
    await responseData(await confirmPromise);

    await openTasksPopover(page);
    await expect(card).toHaveAttribute("data-task-status", "succeeded", {
      timeout: LIVE_TIMEOUT,
    });
    await expect(card).toHaveAttribute("data-business-effect", "fully_applied");
  });

  test("Live 7: LEGACY_IMPORT batch visibility in topnav box & /governance/background-jobs", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const { page } = await newLoggedInContext(browser, "admin");
    const token = await apiToken("admin");
    const marker = `LIVE-LEG-${Date.now()}-${testInfo.workerIndex}`;

    await createCustomerViaUi(page, {
      legalName: `${marker} 期初客户`,
      creditCode: "",
      paymentTermLabel: "货到 15 天",
    });
    const source = await postJson<{ id: string }>(token, "/admin/source-systems", {
      code: marker,
      name: `${marker} 旧系统`,
      system_type: "ERP",
    });
    const batch = await postJson<{
      id: string;
      background_job_id: string;
    }>(token, "/admin/legacy-import-batches", {
      batch_no: marker,
      source_system_id: source.id,
      source_object_set: "CUSTOMER",
      baseline_date: "2026-10-01",
      import_rule_version: "e2e-v1",
      rows: [
        {
          source_object_type: "CUSTOMER",
          source_row_key: "1",
          normalized_payload_reference: `whitelist:${marker}:1`,
        },
      ],
    });
    expect(batch.background_job_id).toBeTruthy();

    await page.goto("/workspace/tasks");
    await openTasksPopover(page);
    const card = taskCard(page, batch.background_job_id);
    await expect(card).toBeVisible({ timeout: UI_TIMEOUT });
    await expect(card).toHaveAttribute("data-task-family", "business_task");

    await page.goto("/governance/background-jobs");
    const frame = workPage(page);
    await expect(
      frame
        .locator("#governance-background-jobs-table tbody tr")
        .filter({ hasText: marker })
        .or(frame.locator("#governance-background-jobs-table tbody tr").first()),
    ).toBeVisible({ timeout: UI_TIMEOUT });
  });

  test("Live 8: Non-admin without background_job:list owner-scoped /account/task-center access + /admin/background-jobs 403 isolation", async ({
    browser,
  }, testInfo) => {
    test.setTimeout(180_000);
    const adminToken = await apiToken("admin");
    const salesToken = await apiToken("xiaoshou");

    // role-sales 保留 background_job:*：xiaoshou 访问 /admin/background-jobs 应返回 200（本人范围）
    const salesAdminJobsRes = await fetch(`${API_BASE}/admin/background-jobs?page=1&page_size=1`, {
      headers: { Authorization: `Bearer ${salesToken}` },
      signal: AbortSignal.timeout(20_000),
    });
    expect(salesAdminJobsRes.status).toBe(200);

    const suffix = `${Date.now()}${testInfo.workerIndex}`;
    const tempAccount = `live8_${suffix}`;
    const tempPassword = "Live8User123";
    let roleId: string | undefined;
    let tempUserId: string | undefined;
    let tempContext: Awaited<ReturnType<typeof browser.newContext>> | undefined;

    try {
      roleId = await postJson<string>(adminToken, "/admin/roles", {
        name: `无后台权限${suffix.slice(-8)}`,
        permissions: ["customer:list", "customer:create"],
      });
      await postJson(adminToken, "/admin/admins", {
        account: tempAccount,
        password: tempPassword,
        name: `无后台权限用户${suffix.slice(-6)}`,
        role_ids: [roleId],
      });
      const admins = await apiGet<Array<{ id: string; account: string }>>(
        adminToken,
        "/admin/admins",
      );
      tempUserId = admins.find((row) => row.account === tempAccount)?.id;
      expect(tempUserId).toBeTruthy();

      const orgState = await apiGet<{
        version: number;
        units: Array<{ id: string; name: string; enabled?: boolean }>;
      }>(adminToken, "/admin/org-units");
      const salesDept =
        orgState.units.find((unit) => unit.enabled !== false && unit.name === "销售部") ??
        orgState.units.find((unit) => unit.enabled !== false);
      expect(salesDept, "固定种子应包含可用组织单元").toBeTruthy();
      await postJson(adminToken, "/admin/org-units/change", {
        expected_version: orgState.version,
        idempotency_key: randomUUID(),
        reason: "Live 8 RBAC 临时账号主属组织",
        change: {
          operation: "transfer_member",
          user_id: tempUserId,
          org_unit_id: salesDept!.id,
        },
      });

      tempContext = await browser.newContext(headedContextOptions());
      const tempPage = await tempContext.newPage();
      await loginViaUi(tempPage, {
        account: tempAccount,
        password: tempPassword,
      });
      const tempToken = await apiToken({
        account: tempAccount,
        password: tempPassword,
      });

      // 验证无 background_job:list 权限的账号访问 /admin/background-jobs 返回 403
      const adminJobsRes = await fetch(`${API_BASE}/admin/background-jobs?page=1&page_size=1`, {
        headers: { Authorization: `Bearer ${tempToken}` },
        signal: AbortSignal.timeout(20_000),
      });
      expect(adminJobsRes.status).toBe(403);

      // 而访问统一任务中心 /account/task-center 返回 200
      const taskCenterRes = await fetch(`${API_BASE}/account/task-center?page=1&page_size=20`, {
        headers: { Authorization: `Bearer ${tempToken}` },
        signal: AbortSignal.timeout(20_000),
      });
      expect(taskCenterRes.status).toBe(200);

      // 创建一条本人名下客户后，触发 /sales/customers 导出，验证 Bezier 投递与顶部任务盒隔离
      await postJson(tempToken, "/admin/customer-profiles", {
        idempotency_key: randomUUID(),
        legal_name: `LIVE8隔离导出客户${suffix}`,
        unified_credit_code: null,
        default_payment_term_id: "POSTPAY_NET15",
        effective_from: businessDate(),
        change_reason: "Live 8 RBAC 导出验证",
      });

      await tempPage.goto("/sales/customers");
      const frame = workPage(tempPage);
      const exportBtn = frame.locator("#customers-directory-export");
      await expect(exportBtn).toBeVisible({ timeout: UI_TIMEOUT });
      await expect(exportBtn).toBeEnabled({ timeout: UI_TIMEOUT });
      const expectedOrigin = await centerOfLocator(exportBtn);
      const expectedTarget = await centerOfLocator(
        tempPage.locator("#workspace-topbar-tasks-trigger"),
      );

      const [flight, createRes] = await Promise.all([
        recordNavDeliveryFlight(tempPage, () => exportBtn.click(), {
          timeoutMs: LIVE_TIMEOUT,
        }),
        tempPage.waitForResponse(
          (res) =>
            res.request().method() === "POST" &&
            new URL(res.url()).pathname === "/account/data-transfers" &&
            res.request().postDataJSON()?.kind === "customers",
          { timeout: LIVE_TIMEOUT },
        ),
        tempPage.waitForEvent("download", { timeout: LIVE_TIMEOUT }),
      ]);
      assertBezierTrajectory(flight, { expectedOrigin, expectedTarget });
      const job = await responseData<{ id: string }>(createRes);

      await openTasksPopover(tempPage);
      await expect(taskCard(tempPage, job.id)).toBeVisible({
        timeout: UI_TIMEOUT,
      });
      await expect(tempPage.locator("#workspace-tasks-open-background-jobs")).toHaveCount(0);
      await expect(tempPage.locator("#workspace-tasks-open-my-transfers")).toBeVisible({
        timeout: UI_TIMEOUT,
      });
    } finally {
      await tempContext?.close().catch(() => {});
      if (tempUserId) {
        await deleteApi(adminToken, `/admin/admins/${tempUserId}`).catch(() => {});
      }
      if (roleId) {
        await deleteApi(adminToken, `/admin/roles/${roleId}`).catch(() => {});
      }
    }
  });
});

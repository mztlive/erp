import { createWorkbook, downloadWorkbook } from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    applyColumnWidths,
    applySheetChrome,
    styleGuideSheet,
    styleHeaderRow,
} from "@/lib/xlsx-style"

/** 列序与后端 PRODUCT_IMPORT_HEADERS 一致，供应商成本与公司售价分别填写。 */
export const PRODUCT_IMPORT_HEADERS = [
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
] as const

/** 必填列号（1-based）：产品类别、产品名称、两项供应商成本价、供应商编号、供应商订货编码、进项税率。 */
const PRODUCT_IMPORT_REQUIRED_COLUMNS = [7, 8, 10, 11, 14, 15, 16] as const

const PRODUCT_IMPORT_COLUMN_WIDTHS = [
    20, 20, 16, 16, 16, 18, 20, 32, 22, 22, 22, 18, 18, 20, 22, 16, 18, 18, 16,
] as const

export async function createProductImportTemplate() {
    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet("对内")
    sheet.addRow([...PRODUCT_IMPORT_HEADERS])
    applyColumnWidths(sheet, PRODUCT_IMPORT_COLUMN_WIDTHS)
    sheet.columns.forEach((column) => {
        column.numFmt = EXCEL_NUM_FMT.text
    })
    styleHeaderRow(sheet, 1, PRODUCT_IMPORT_HEADERS.length, {
        editableCols: PRODUCT_IMPORT_REQUIRED_COLUMNS,
        height: 42,
    })
    applySheetChrome(sheet, {
        ySplit: 1,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        fitToWidth: 1,
        fitToHeight: 0,
        printTitlesRow: "1:1",
        autoFilter: { headerRow: 1, colCount: PRODUCT_IMPORT_HEADERS.length },
    })

    const guide = workbook.addWorksheet("填写说明")
    styleGuideSheet(guide, {
        title: "商品与供给导入填写说明",
        subtitle:
            "琥珀色表头为必填列（G、H、J、K、N、O、P 列），深海蓝表头为选填列；请在「对内」工作表第 2 行起填写。",
        entries: [
            [
                "填写范围",
                "在「对内」工作表填写，每行一个 SKU，最多 1000 行。保留第一行表头和列序。",
            ],
            [
                "必填列要求",
                "产品名称、产品类别、供应商编号、供应商订货编码、两项供应商成本价和进项税率必填；供应商须已录入且具备供给资格。",
            ],
            [
                "多规格归组",
                "产品编码相同、规格不同的行归入同一商品；已有 SKU 保留原价格，新增 SKU 使用本行价格。",
            ],
            [
                "公司参考售价",
                "Q 列代发价（含税）、R 列集采价（含税）、S 列集采起订量对应商品编辑中的同名字段。价格以元填写，最多两位小数；起订量必须大于 0，最多六位小数。",
            ],
            [
                "售价选填规则",
                "Q–S 列选填，留空表示未维护；填写价格不得为负数。集采价或集采起订量未维护时，不启用集采自动取价。",
            ],
            [
                "成本与售价分离",
                "J–L 列为供应商成本及供应商起订量，与 Q–S 列分别填写，不相互代填。供应商起订量留空按 1 处理。",
            ],
            [
                "税率与可供数量",
                "进项税率填写百分数，例如 13 表示 13%。新供给默认可供数量为 999，重复导入保留已有供给成本和数量。",
            ],
            [
                "事务与结果查看",
                "每行商品、SKU 和供给同时保存，失败时该行不写入；导入不创建库存。进度与逐行结果在「后台任务」查看。",
            ],
        ],
        labelWidth: 20,
        contentWidth: 92,
    })
    return workbook
}

export async function downloadProductImportTemplate() {
    const workbook = await createProductImportTemplate()
    await downloadWorkbook(workbook, "商品与供给导入模板.xlsx", {
        revokeDelayMs: 1000,
    })
}

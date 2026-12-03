"use client"

import * as React from "react"
import {
    ChevronDownIcon,
    ChevronUpIcon,
    CopyIcon,
    SearchIcon,
    XIcon,
} from "lucide-react"
import {
    MoneyValue,
    OptionCombobox,
    RateValue,
    detailWorkspaceStyles,
} from "@/components/business"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { multiplyFixed } from "@/lib/fixed-decimal"
import type { InternalQuote, QuoteTerms } from "../lib/internal-quotes"

export type ImportedQuote = {
    source: string
    sku_id: string
    product: string
    supplier: string
    status: "新增" | "新版本" | "已导入"
    previous?: InternalQuote
    quote: {
        quote_id: string
        revision_no: number
        line_id: string
        supplier_id: string
        supplier_offering_id: string
        terms: QuoteTerms
        internal_note: string
    }
}

export type SupplierQuoteImportPreview = {
    rows: ImportedQuote[]
    issues: string[]
    skipped: number
}

type StatusFilter = "all" | ImportedQuote["status"]

function statusTone(status: ImportedQuote["status"]) {
    switch (status) {
        case "新增":
            return "info" as const
        case "新版本":
            return "warning" as const
        default:
            return "neutral" as const
    }
}

/** 上传预览与后台任务恢复共用的报价核对内容。 */
export function SupplierQuotePreviewPanel({
    preview,
    idPrefix = "quote-import-preview",
}: {
    preview: SupplierQuoteImportPreview
    idPrefix?: string
}) {
    const [statusFilter, setStatusFilter] = React.useState<StatusFilter>("all")
    const [supplierFilter, setSupplierFilter] = React.useState("__all__")
    const [keyword, setKeyword] = React.useState("")
    const [issuesExpanded, setIssuesExpanded] = React.useState(
        () => preview.rows.length === 0 || preview.issues.length <= 5,
    )

    const counts = React.useMemo(() => {
        let added = 0
        let revised = 0
        let imported = 0
        for (const row of preview.rows) {
            if (row.status === "新增") added += 1
            else if (row.status === "新版本") revised += 1
            else imported += 1
        }
        return {
            total: preview.rows.length,
            added,
            revised,
            imported,
        }
    }, [preview.rows])

    const suppliers = React.useMemo(
        () =>
            [...new Set(preview.rows.map((row) => row.supplier))].sort((a, b) =>
                a.localeCompare(b, "zh-CN"),
            ),
        [preview.rows],
    )

    const normalizedKeyword = keyword.trim().toLowerCase()
    const filteredRows = React.useMemo(() => {
        return preview.rows.filter((row) => {
            if (statusFilter !== "all" && row.status !== statusFilter) {
                return false
            }
            if (
                supplierFilter !== "__all__" &&
                row.supplier !== supplierFilter
            ) {
                return false
            }
            if (normalizedKeyword) {
                const haystack = [
                    row.product,
                    row.supplier,
                    row.source,
                    row.quote.internal_note,
                ]
                    .join(" ")
                    .toLowerCase()
                if (!haystack.includes(normalizedKeyword)) return false
            }
            return true
        })
    }, [preview.rows, statusFilter, supplierFilter, normalizedKeyword])

    const copyIssues = async () => {
        if (!preview.issues.length) return
        try {
            await navigator.clipboard.writeText(preview.issues.join("\n"))
            toast.add({
                title: `已复制 ${preview.issues.length} 条异常清单`,
                type: "success",
            })
        } catch {
            toast.add({
                title: "无法访问剪贴板，请手动复制",
                type: "warning",
            })
        }
    }

    return (
        <div className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2 text-body-compact">
                <p>
                    读取 <span className="num font-medium">{counts.total}</span>{" "}
                    条回复（新增 <span className="num">{counts.added}</span> ·
                    新版本 <span className="num">{counts.revised}</span> ·
                    已导入 <span className="num">{counts.imported}</span>
                    ），未报价 <span className="num">
                        {preview.skipped}
                    </span>{" "}
                    行。
                </p>
            </div>

            {preview.issues.length > 0 && (
                <Alert variant="destructive">
                    <AlertDescription className="space-y-2">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="font-medium">
                                共发现{" "}
                                <span className="num">
                                    {preview.issues.length}
                                </span>{" "}
                                条异常
                            </span>
                            <div className="flex items-center gap-1.5">
                                <Button
                                    id={`${idPrefix}-copy-issues`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    onClick={() => void copyIssues()}
                                >
                                    <CopyIcon aria-hidden="true" />
                                    一键复制错误清单
                                </Button>
                                <Button
                                    id={`${idPrefix}-toggle-issues`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() =>
                                        setIssuesExpanded((value) => !value)
                                    }
                                >
                                    {issuesExpanded ? (
                                        <>
                                            <ChevronUpIcon aria-hidden="true" />
                                            收起
                                        </>
                                    ) : (
                                        <>
                                            <ChevronDownIcon aria-hidden="true" />
                                            展开（{preview.issues.length}）
                                        </>
                                    )}
                                </Button>
                            </div>
                        </div>
                        {issuesExpanded && (
                            <ul className="max-h-40 list-disc space-y-1 overflow-y-auto pl-4 text-xs">
                                {preview.issues.map((issue) => (
                                    <li key={issue}>{issue}</li>
                                ))}
                            </ul>
                        )}
                    </AlertDescription>
                </Alert>
            )}

            {preview.rows.length > 0 && (
                <>
                    <div className="flex flex-wrap items-center gap-2">
                        <div
                            role="group"
                            aria-label="按导入状态筛选"
                            className={detailWorkspaceStyles.subTabs}
                        >
                            {(
                                [
                                    {
                                        id: "all",
                                        label: "全部",
                                        count: counts.total,
                                    },
                                    {
                                        id: "新增",
                                        label: "新增",
                                        count: counts.added,
                                    },
                                    {
                                        id: "新版本",
                                        label: "新版本",
                                        count: counts.revised,
                                    },
                                    {
                                        id: "已导入",
                                        label: "已导入",
                                        count: counts.imported,
                                    },
                                ] as const
                            ).map((tab) => {
                                const active = statusFilter === tab.id
                                return (
                                    <button
                                        key={tab.id}
                                        id={`${idPrefix}-status-${tab.id === "all" ? "all" : tab.id}`}
                                        type="button"
                                        aria-pressed={active}
                                        data-active={
                                            active ? "true" : undefined
                                        }
                                        className={detailWorkspaceStyles.subTab}
                                        onClick={() => setStatusFilter(tab.id)}
                                    >
                                        <span>{tab.label}</span>
                                        <span className="num text-xs text-muted-foreground">
                                            {tab.count}
                                        </span>
                                    </button>
                                )
                            })}
                        </div>

                        {suppliers.length > 1 && (
                            <OptionCombobox
                                id={`${idPrefix}-supplier-filter`}
                                size="sm"
                                allowClear={false}
                                aria-label="按供应商筛选"
                                inputClassName="w-44"
                                value={supplierFilter}
                                options={[
                                    { value: "__all__", label: "全部供应商" },
                                    ...suppliers.map((item) => ({
                                        value: item,
                                        label: item,
                                    })),
                                ]}
                                onValueChange={(next) =>
                                    setSupplierFilter(next ?? "__all__")
                                }
                            />
                        )}

                        <div className="relative min-w-40 flex-1 sm:max-w-64">
                            <SearchIcon
                                aria-hidden="true"
                                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                id={`${idPrefix}-keyword-search`}
                                size="sm"
                                type="search"
                                value={keyword}
                                aria-label="搜索商品、供应商或备注"
                                placeholder="搜索商品 / 供应商 / 来源"
                                className="pr-7 pl-8 [&::-webkit-search-cancel-button]:hidden"
                                onChange={(event) =>
                                    setKeyword(event.target.value)
                                }
                            />
                            {keyword && (
                                <Button
                                    id={`${idPrefix}-keyword-clear`}
                                    type="button"
                                    variant="ghost"
                                    size="icon-xs"
                                    aria-label="清空搜索"
                                    className="absolute top-1/2 right-1 -translate-y-1/2"
                                    onClick={() => setKeyword("")}
                                >
                                    <XIcon aria-hidden="true" />
                                </Button>
                            )}
                        </div>
                    </div>

                    <div className="max-h-[45dvh] overflow-auto rounded-lg border">
                        <Table data-density="compact" className="min-w-[780px]">
                            <TableHeader className="sticky top-0 z-10 bg-surface-sunken">
                                <TableRow>
                                    <TableHead>商品</TableHead>
                                    <TableHead>供应商</TableHead>
                                    <TableHead className="w-24">状态</TableHead>
                                    <TableHead className="text-right">
                                        含税单价
                                    </TableHead>
                                    <TableHead className="text-right">
                                        税率
                                    </TableHead>
                                    <TableHead className="text-right">
                                        可供数量
                                    </TableHead>
                                    <TableHead className="text-right">
                                        运费
                                    </TableHead>
                                    <TableHead>交期</TableHead>
                                    <TableHead>备注 / 来源</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {filteredRows.length === 0 ? (
                                    <TableRow>
                                        <TableCell
                                            colSpan={9}
                                            className="py-8 text-center text-xs text-muted-foreground"
                                        >
                                            当前筛选条件下没有匹配的报价记录
                                        </TableCell>
                                    </TableRow>
                                ) : (
                                    filteredRows.map((row) => (
                                        <TableRow
                                            key={`${row.quote.supplier_id}:${row.quote.line_id}`}
                                            id={`${idPrefix}-${toAutomationIdSegment(row.quote.supplier_id)}-${toAutomationIdSegment(row.quote.line_id)}`}
                                        >
                                            <TableCell className="max-w-48 whitespace-normal font-medium">
                                                <p className="line-clamp-2 wrap-anywhere">
                                                    {row.product}
                                                </p>
                                            </TableCell>
                                            <TableCell className="max-w-40 whitespace-normal">
                                                <p className="truncate">
                                                    {row.supplier}
                                                </p>
                                            </TableCell>
                                            <TableCell>
                                                <StatusBadge
                                                    tone={statusTone(
                                                        row.status,
                                                    )}
                                                    label={row.status}
                                                />
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {row.quote.terms.unavailable ? (
                                                    <span className="text-xs text-muted-foreground">
                                                        无法供货
                                                    </span>
                                                ) : (
                                                    <MoneyValue
                                                        value={
                                                            row.quote.terms
                                                                .unit_cost_gross
                                                        }
                                                        display="exact"
                                                        showHint={false}
                                                    />
                                                )}
                                            </TableCell>
                                            <TableCell className="num text-right">
                                                {row.quote.terms.unavailable ? (
                                                    <span className="text-muted-foreground">
                                                        —
                                                    </span>
                                                ) : (
                                                    <RateValue
                                                        value={multiplyFixed(
                                                            row.quote.terms
                                                                .input_tax_rate,
                                                            "100",
                                                            {
                                                                leftMaxScale: 6,
                                                                rightMaxScale: 0,
                                                                outputScale: 4,
                                                            },
                                                        )}
                                                        precision={2}
                                                    />
                                                )}
                                            </TableCell>
                                            <TableCell className="num text-right">
                                                {row.quote.terms.unavailable
                                                    ? "0"
                                                    : row.quote.terms
                                                          .available_quantity}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                {row.quote.terms.unavailable ? (
                                                    <span className="text-muted-foreground">
                                                        —
                                                    </span>
                                                ) : (
                                                    <MoneyValue
                                                        value={
                                                            row.quote.terms
                                                                .freight_gross!
                                                        }
                                                        display="exact"
                                                        showHint={false}
                                                    />
                                                )}
                                            </TableCell>
                                            <TableCell className="num text-xs">
                                                {row.quote.terms.unavailable
                                                    ? "—"
                                                    : row.quote.terms
                                                          .expected_delivery_date}
                                            </TableCell>
                                            <TableCell className="max-w-60 space-y-0.5 whitespace-normal text-xs">
                                                {row.quote.internal_note && (
                                                    <p className="wrap-anywhere">
                                                        {
                                                            row.quote
                                                                .internal_note
                                                        }
                                                    </p>
                                                )}
                                                {row.previous &&
                                                    row.status === "新版本" && (
                                                        <p className="text-muted-foreground wrap-anywhere">
                                                            原：
                                                            {row.previous.terms
                                                                .unavailable
                                                                ? "无法供货"
                                                                : `¥${row.previous.terms.unit_cost_gross} / ${multiplyFixed(row.previous.terms.input_tax_rate, "100", { leftMaxScale: 6, rightMaxScale: 0, outputScale: 4 })}% / 可供 ${row.previous.terms.available_quantity}`}
                                                        </p>
                                                    )}
                                                <p className="text-tiny text-muted-foreground">
                                                    {row.source}
                                                </p>
                                            </TableCell>
                                        </TableRow>
                                    ))
                                )}
                            </TableBody>
                        </Table>
                    </div>
                </>
            )}
        </div>
    )
}

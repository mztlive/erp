"use client"

import * as React from "react"
import { SearchIcon, XIcon } from "lucide-react"
import { QuantityValue } from "@/components/business"
import { TableToolbar } from "@/components/business/table-toolbar"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type { SupplierQuoteSource } from "../lib/supplier-quote-export"

export function SupplierQuoteSelection({
    source,
    lineIds,
    supplierIds,
    disabled,
    onLinesChange,
    onSuppliersChange,
}: {
    source: SupplierQuoteSource
    lineIds: string[]
    supplierIds: string[]
    disabled: boolean
    onLinesChange: (ids: string[]) => void
    onSuppliersChange: (ids: string[]) => void
}) {
    const [lineQuery, setLineQuery] = React.useState("")
    const [supplierQuery, setSupplierQuery] = React.useState("")
    const [onlyInvalidLines, setOnlyInvalidLines] = React.useState(false)

    const supplierCountByLine = React.useMemo(() => {
        const counts = new Map<string, number>()
        for (const group of source.groups) {
            for (const line of group.lines) {
                counts.set(line.lineId, (counts.get(line.lineId) ?? 0) + 1)
            }
        }
        return counts
    }, [source.groups])

    const invalidLineIds = React.useMemo(
        () =>
            new Set(
                source.lines
                    .filter(
                        (line) =>
                            Boolean(line.issue) ||
                            (supplierCountByLine.get(line.lineId) ?? 0) === 0,
                    )
                    .map((line) => line.lineId),
            ),
        [source.lines, supplierCountByLine],
    )

    const selectedInvalidCount = lineIds.filter((id) =>
        invalidLineIds.has(id),
    ).length

    const normalizedLineQuery = lineQuery.trim().toLowerCase()
    const visibleLines = React.useMemo(() => {
        return source.lines.filter((line) => {
            if (onlyInvalidLines && !invalidLineIds.has(line.lineId)) {
                return false
            }
            if (normalizedLineQuery) {
                const haystack = [line.name, line.skuCode, line.specification]
                    .join(" ")
                    .toLowerCase()
                if (!haystack.includes(normalizedLineQuery)) return false
            }
            return true
        })
    }, [source.lines, onlyInvalidLines, invalidLineIds, normalizedLineQuery])

    const groups = React.useMemo(
        () =>
            source.groups
                .map((group) => ({
                    ...group,
                    lines: group.lines.filter((line) =>
                        lineIds.includes(line.lineId),
                    ),
                }))
                .filter((group) => group.lines.length),
        [source.groups, lineIds],
    )

    const normalizedSupplierQuery = supplierQuery.trim().toLowerCase()
    const visibleGroups = React.useMemo(() => {
        if (!normalizedSupplierQuery) return groups
        return groups.filter((group) =>
            [group.supplierName, group.supplierNo]
                .join(" ")
                .toLowerCase()
                .includes(normalizedSupplierQuery),
        )
    }, [groups, normalizedSupplierQuery])

    const toggle = (ids: string[], id: string, checked: boolean) =>
        checked
            ? [...new Set([...ids, id])]
            : ids.filter((value) => value !== id)

    const lineFilterActive = onlyInvalidLines || Boolean(normalizedLineQuery)

    return (
        <div className="grid min-h-0 items-start gap-4 lg:grid-cols-2">
            <section
                className="min-w-0 overflow-hidden rounded-lg border bg-card"
                aria-label="询价商品选择"
            >
                <TableToolbar
                    className="border-b bg-muted/30 px-3 py-2"
                    actions={
                        <>
                            <Button
                                id="supplier-quote-lines-all"
                                type="button"
                                size="sm"
                                variant="ghost"
                                disabled={disabled || visibleLines.length === 0}
                                className="px-2"
                                onClick={() =>
                                    onLinesChange([
                                        ...new Set([
                                            ...lineIds,
                                            ...visibleLines.map(
                                                (line) => line.lineId,
                                            ),
                                        ]),
                                    ])
                                }
                            >
                                {lineFilterActive ? "全选当前" : "全选"}
                            </Button>
                            <Button
                                id="supplier-quote-lines-clear"
                                type="button"
                                size="sm"
                                variant="ghost"
                                disabled={disabled}
                                className="px-2 text-muted-foreground"
                                onClick={() => {
                                    if (!lineFilterActive) {
                                        onLinesChange([])
                                        return
                                    }
                                    const visibleSet = new Set(
                                        visibleLines.map((line) => line.lineId),
                                    )
                                    onLinesChange(
                                        lineIds.filter(
                                            (id) => !visibleSet.has(id),
                                        ),
                                    )
                                }}
                            >
                                {lineFilterActive ? "取消当前" : "清空"}
                            </Button>
                        </>
                    }
                >
                    <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
                        <span className="font-medium">询价商品</span>
                        <span className="num text-xs text-muted-foreground">
                            已选 {lineIds.length} / {source.lines.length}
                        </span>
                    </div>
                </TableToolbar>

                <div className="space-y-2 border-b bg-surface-sunken/40 px-3 py-2">
                    <div className="relative">
                        <SearchIcon
                            aria-hidden="true"
                            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        />
                        <Input
                            id="supplier-quote-lines-search"
                            size="sm"
                            type="search"
                            value={lineQuery}
                            disabled={disabled}
                            aria-label="搜索询价商品名称、SKU 或规格"
                            placeholder="搜索品名 / SKU / 规格"
                            className="pr-7 pl-8 [&::-webkit-search-cancel-button]:hidden"
                            onChange={(event) =>
                                setLineQuery(event.target.value)
                            }
                        />
                        {lineQuery && (
                            <Button
                                id="supplier-quote-lines-search-clear"
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="清空商品搜索"
                                className="absolute top-1/2 right-1 -translate-y-1/2"
                                onClick={() => setLineQuery("")}
                            >
                                <XIcon aria-hidden="true" />
                            </Button>
                        )}
                    </div>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                            <Switch
                                id="supplier-quote-lines-only-invalid"
                                size="sm"
                                checked={onlyInvalidLines}
                                disabled={disabled}
                                onCheckedChange={setOnlyInvalidLines}
                            />
                            <Label
                                htmlFor="supplier-quote-lines-only-invalid"
                                className="cursor-pointer text-xs font-normal text-muted-foreground"
                            >
                                仅看异常项（
                                <span className="num">
                                    {invalidLineIds.size}
                                </span>
                                ）
                            </Label>
                        </div>
                        {invalidLineIds.size > 0 && (
                            <Button
                                id="supplier-quote-lines-uncheck-invalid"
                                type="button"
                                size="xs"
                                variant="ghost"
                                className="text-destructive hover:bg-destructive-soft/60 hover:text-destructive"
                                disabled={
                                    disabled || selectedInvalidCount === 0
                                }
                                onClick={() =>
                                    onLinesChange(
                                        lineIds.filter(
                                            (id) => !invalidLineIds.has(id),
                                        ),
                                    )
                                }
                            >
                                一键取消异常商品（
                                <span className="num">
                                    {selectedInvalidCount}
                                </span>
                                ）
                            </Button>
                        )}
                    </div>
                </div>

                <div className="max-h-80 divide-y overflow-y-auto">
                    {visibleLines.length === 0 && (
                        <p className="p-4 text-center text-xs text-muted-foreground">
                            当前筛选条件下没有匹配的商品
                        </p>
                    )}
                    {visibleLines.map((line) => {
                        const id = `supplier-quote-line-${toAutomationIdSegment(line.lineId)}`
                        const count = supplierCountByLine.get(line.lineId) ?? 0
                        return (
                            <div
                                key={line.lineId}
                                className="flex items-start gap-3 px-3 py-2.5 transition-colors hover:bg-muted/30"
                            >
                                <Checkbox
                                    id={id}
                                    checked={lineIds.includes(line.lineId)}
                                    disabled={disabled}
                                    className="mt-0.5 shrink-0"
                                    onCheckedChange={(checked) =>
                                        onLinesChange(
                                            toggle(
                                                lineIds,
                                                line.lineId,
                                                Boolean(checked),
                                            ),
                                        )
                                    }
                                />
                                <div className="min-w-0 space-y-1">
                                    <Label
                                        htmlFor={id}
                                        className="block wrap-anywhere"
                                    >
                                        {line.name}
                                    </Label>
                                    <p className="text-xs text-muted-foreground">
                                        {line.specification || line.skuCode} ·{" "}
                                        <QuantityValue
                                            value={line.quantity}
                                            unit={line.unit}
                                        />{" "}
                                        · {count} 家供应商
                                    </p>
                                    {(line.issue || !count) && (
                                        <p className="text-xs text-destructive">
                                            {line.issue ||
                                                "未找到供给关系，请补齐或取消勾选"}
                                        </p>
                                    )}
                                </div>
                            </div>
                        )
                    })}
                </div>
            </section>

            <section
                className="min-w-0 overflow-hidden rounded-lg border bg-card"
                aria-label="报价供应商选择"
            >
                <TableToolbar
                    className="border-b bg-muted/30 px-3 py-2"
                    actions={
                        <>
                            <Button
                                id="supplier-quote-suppliers-all"
                                type="button"
                                size="sm"
                                variant="ghost"
                                disabled={
                                    disabled || visibleGroups.length === 0
                                }
                                className="px-2"
                                onClick={() =>
                                    onSuppliersChange([
                                        ...new Set([
                                            ...supplierIds,
                                            ...visibleGroups.map(
                                                (group) => group.supplierId,
                                            ),
                                        ]),
                                    ])
                                }
                            >
                                {normalizedSupplierQuery ? "全选当前" : "全选"}
                            </Button>
                            <Button
                                id="supplier-quote-suppliers-clear"
                                type="button"
                                size="sm"
                                variant="ghost"
                                disabled={disabled}
                                className="px-2 text-muted-foreground"
                                onClick={() => {
                                    if (!normalizedSupplierQuery) {
                                        onSuppliersChange([])
                                        return
                                    }
                                    const visibleSet = new Set(
                                        visibleGroups.map(
                                            (group) => group.supplierId,
                                        ),
                                    )
                                    onSuppliersChange(
                                        supplierIds.filter(
                                            (id) => !visibleSet.has(id),
                                        ),
                                    )
                                }}
                            >
                                {normalizedSupplierQuery ? "取消当前" : "清空"}
                            </Button>
                        </>
                    }
                >
                    <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
                        <span className="font-medium">供应商</span>
                        <span className="num text-xs text-muted-foreground">
                            已选{" "}
                            {
                                groups.filter((group) =>
                                    supplierIds.includes(group.supplierId),
                                ).length
                            }{" "}
                            / {groups.length}
                        </span>
                    </div>
                </TableToolbar>

                <div className="border-b bg-surface-sunken/40 px-3 py-2">
                    <div className="relative">
                        <SearchIcon
                            aria-hidden="true"
                            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        />
                        <Input
                            id="supplier-quote-suppliers-search"
                            size="sm"
                            type="search"
                            value={supplierQuery}
                            disabled={disabled}
                            aria-label="搜索供应商名称或编号"
                            placeholder="搜索供应商名称 / 编号"
                            className="pr-7 pl-8 [&::-webkit-search-cancel-button]:hidden"
                            onChange={(event) =>
                                setSupplierQuery(event.target.value)
                            }
                        />
                        {supplierQuery && (
                            <Button
                                id="supplier-quote-suppliers-search-clear"
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="清空供应商搜索"
                                className="absolute top-1/2 right-1 -translate-y-1/2"
                                onClick={() => setSupplierQuery("")}
                            >
                                <XIcon aria-hidden="true" />
                            </Button>
                        )}
                    </div>
                </div>

                <div className="max-h-80 divide-y overflow-y-auto">
                    {!groups.length ? (
                        <p className="p-3 text-xs text-muted-foreground">
                            请先选择有供给关系的商品。
                        </p>
                    ) : visibleGroups.length === 0 ? (
                        <p className="p-4 text-center text-xs text-muted-foreground">
                            未找到匹配的供应商
                        </p>
                    ) : null}
                    {visibleGroups.map((group) => {
                        const id = `supplier-quote-supplier-${toAutomationIdSegment(group.supplierId)}`
                        const hasSuspended = group.lines.some((line) =>
                            line.statuses.some((status) => status !== "ACTIVE"),
                        )
                        return (
                            <div
                                key={group.supplierId}
                                className="flex items-start gap-3 px-3 py-2.5 transition-colors hover:bg-muted/30"
                            >
                                <Checkbox
                                    id={id}
                                    checked={supplierIds.includes(
                                        group.supplierId,
                                    )}
                                    disabled={disabled}
                                    className="mt-0.5 shrink-0"
                                    onCheckedChange={(checked) =>
                                        onSuppliersChange(
                                            toggle(
                                                supplierIds,
                                                group.supplierId,
                                                Boolean(checked),
                                            ),
                                        )
                                    }
                                />
                                <div className="min-w-0 space-y-1">
                                    <Label
                                        htmlFor={id}
                                        className="block wrap-anywhere"
                                    >
                                        {group.supplierName}
                                    </Label>
                                    <p className="text-xs text-muted-foreground">
                                        {group.supplierNo
                                            ? `${group.supplierNo} · `
                                            : ""}
                                        {group.lines.length} 条商品需求
                                    </p>
                                    {hasSuspended && (
                                        <p className="text-xs text-muted-foreground">
                                            含暂停或停止的供给关系，请核对本次是否询价。
                                        </p>
                                    )}
                                </div>
                            </div>
                        )
                    })}
                </div>
            </section>
        </div>
    )
}

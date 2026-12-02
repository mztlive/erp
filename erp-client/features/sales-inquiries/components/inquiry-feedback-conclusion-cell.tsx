"use client"

import * as React from "react"
import { CheckIcon, ChevronDownIcon } from "lucide-react"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { StatusBadge } from "@/components/ui/status-badge"
import { cn } from "@/lib/utils"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryConclusion,
    type InquiryFeedbackLine,
    type InquiryLine,
} from "../types"

const CONCLUSION_OPTIONS: readonly {
    value: InquiryConclusion
    shortLabel: string
    fullLabel: string
    description: string
    idSuffix: string
    dotClass: string
    triggerClass: string
}[] = [
    {
        value: "available",
        shortLabel: "可供",
        fullLabel: "全量可供",
        description: "按需求全量供应",
        idSuffix: "available",
        dotClass: "bg-success",
        triggerClass:
            "border border-transparent bg-transparent text-foreground hover:border-border/70 hover:bg-muted/65",
    },
    {
        value: "partially_available",
        shortLabel: "部分",
        fullLabel: "部分可供",
        description: "填写实际可供数量与缺货原因",
        idSuffix: "partially-available",
        dotClass: "bg-warning",
        triggerClass:
            "border border-warning-border/75 bg-warning-soft text-warning-soft-foreground hover:bg-warning-soft/85",
    },
    {
        value: "unavailable",
        shortLabel: "不供",
        fullLabel: "不供应",
        description: "填写不可供原因，单价将暂存",
        idSuffix: "unavailable",
        dotClass: "bg-muted-foreground/70",
        triggerClass:
            "border border-border/75 bg-muted/80 text-muted-foreground hover:bg-muted",
    },
    {
        value: "pending",
        shortLabel: "待定",
        fullLabel: "暂定待回复",
        description: "稍后再确认供给结论",
        idSuffix: "pending",
        dotClass: "bg-muted-foreground/45",
        triggerClass:
            "border border-dashed border-border text-muted-foreground hover:bg-muted/65",
    },
]

function conclusionTone(conclusion: InquiryConclusion) {
    switch (conclusion) {
        case "available":
            return "success" as const
        case "partially_available":
            return "warning" as const
        case "unavailable":
            return "neutral" as const
        default:
            return "info" as const
    }
}

/**
 * 采购反馈「供给结论」单元格：
 * - 编辑态采用轻量语义下拉胶囊（可供保持安静中性，仅部分/不供/待定突出提示），避免整列色块砖墙；
 * - 常规数量调整直接由「可供数量」输入框自动推导结论，下拉菜单服务显式切换与重置待定；
 * - 只读态展示统一语义 StatusBadge。
 */
export function InquiryFeedbackConclusionCell({
    readOnly,
    compact = false,
    prefix,
    value,
    line,
    disabled,
    conclusionError,
    onChangeConclusion,
}: {
    readOnly: boolean
    compact?: boolean
    prefix: string
    value: InquiryFeedbackLine
    line: InquiryLine
    disabled: boolean
    conclusionError?: string
    onChangeConclusion: (conclusion: InquiryConclusion) => void
}) {
    if (readOnly) {
        return (
            <div className="flex min-h-control-sm items-center">
                <StatusBadge
                    label={INQUIRY_CONCLUSION_LABEL[value.conclusion]}
                    tone={conclusionTone(value.conclusion)}
                />
            </div>
        )
    }

    const currentOption =
        CONCLUSION_OPTIONS.find(
            (option) => option.value === value.conclusion,
        ) ?? CONCLUSION_OPTIONS[3]

    return (
        <div className="space-y-1">
            <DropdownMenu>
                <DropdownMenuTrigger
                    id={`${prefix}-conclusion`}
                    disabled={disabled}
                    aria-label={`${line.product_name}供给结论：${currentOption.fullLabel}`}
                    aria-invalid={Boolean(conclusionError) || undefined}
                    aria-describedby={
                        conclusionError
                            ? `${prefix}-conclusion-error`
                            : undefined
                    }
                    className={cn(
                        "inline-flex w-full cursor-pointer items-center justify-between gap-1 rounded-md px-2 text-xs font-medium transition-colors outline-none select-none",
                        compact ? "h-7" : "h-control-sm",
                        currentOption.triggerClass,
                        conclusionError &&
                            "border-destructive/65 bg-destructive-soft/50 text-destructive",
                        "focus-visible:ring-2 focus-visible:ring-primary/50",
                        "disabled:pointer-events-none disabled:opacity-55",
                    )}
                >
                    <span className="inline-flex min-w-0 items-center gap-1.5">
                        <span
                            aria-hidden="true"
                            className={cn(
                                "size-1.5 shrink-0 rounded-full",
                                currentOption.dotClass,
                            )}
                        />
                        <span className="truncate">
                            {currentOption.shortLabel}
                        </span>
                    </span>
                    <ChevronDownIcon
                        aria-hidden="true"
                        className="size-3 shrink-0 text-muted-foreground/75"
                    />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" className="w-52 p-1">
                    {CONCLUSION_OPTIONS.map((option) => {
                        const active = value.conclusion === option.value
                        return (
                            <DropdownMenuItem
                                key={option.value}
                                id={`${prefix}-conclusion-${option.idSuffix}`}
                                className="items-start justify-between gap-2 py-1.5"
                                onClick={() => {
                                    if (!active)
                                        onChangeConclusion(option.value)
                                }}
                            >
                                <div className="flex min-w-0 items-start gap-2">
                                    <span
                                        aria-hidden="true"
                                        className={cn(
                                            "mt-1.5 size-1.5 shrink-0 rounded-full",
                                            option.dotClass,
                                        )}
                                    />
                                    <div className="min-w-0">
                                        <p className="text-body-compact font-medium">
                                            {option.fullLabel}
                                        </p>
                                        <p className="text-tiny text-muted-foreground">
                                            {option.description}
                                        </p>
                                    </div>
                                </div>
                                {active ? (
                                    <CheckIcon
                                        aria-hidden="true"
                                        className="mt-0.5 size-3.5 shrink-0 text-primary"
                                    />
                                ) : null}
                            </DropdownMenuItem>
                        )
                    })}
                </DropdownMenuContent>
            </DropdownMenu>
            {conclusionError ? (
                <p
                    id={`${prefix}-conclusion-error`}
                    className="text-xs text-destructive"
                >
                    {conclusionError}
                </p>
            ) : null}
        </div>
    )
}

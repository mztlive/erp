"use client"

import { type ComponentProps, useState } from "react"
import { MapPinIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type { ArrangementScope } from "../api"
import type { ArrangementLineMeta } from "../lib/arrangement-model"
import {
    ArrangementWorkspaceSheet,
    type ArrangementWorkspaceView,
} from "./arrangement-workspace-sheet"

type Props = {
    scope: ArrangementScope
    objectId: string
    disabled?: boolean
    label?: string
    variant?: ComponentProps<typeof Button>["variant"]
    className?: string
    hasUnsavedChanges?: boolean
    onSaved?: () => void | Promise<void>
    idPrefix?: string
    unitLabels?: Readonly<Record<string, string>>
    lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
    initialView?: ArrangementWorkspaceView
    initialLineId?: string | null
}

/** 受控的收货安排编辑工作台抽屉；打开时读取最新范围，取消不改变原安排。 */
export function ArrangementDialog({
    scope,
    objectId,
    open,
    onOpenChange,
    hasUnsavedChanges,
    onSaved,
    idPrefix,
    unitLabels,
    lineMeta,
    initialView = "product",
    initialLineId = null,
}: {
    scope: ArrangementScope
    objectId: string
    open: boolean
    onOpenChange: (open: boolean) => void
    hasUnsavedChanges?: boolean
    onSaved?: () => void | Promise<void>
    idPrefix?: string
    unitLabels?: Readonly<Record<string, string>>
    lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
    initialView?: ArrangementWorkspaceView
    initialLineId?: string | null
}) {
    return (
        <ArrangementWorkspaceSheet
            scope={scope}
            objectId={objectId}
            open={open}
            onOpenChange={onOpenChange}
            hasUnsavedChanges={hasUnsavedChanges}
            onSaved={onSaved}
            idPrefix={idPrefix}
            unitLabels={unitLabels}
            lineMeta={lineMeta}
            initialView={initialView}
            initialLineId={initialLineId}
        />
    )
}

/** 销售详情与履约任务共用操作；打开时读取最新范围，取消不改变原安排。 */
export function ArrangementButton({
    scope,
    objectId,
    disabled,
    label = "收货安排",
    variant = "outline",
    className,
    hasUnsavedChanges,
    onSaved,
    idPrefix,
    unitLabels,
    lineMeta,
    initialView = "product",
    initialLineId = null,
}: Props) {
    const [open, setOpen] = useState(false)
    const prefix =
        idPrefix ??
        `delivery-arrangement-${scope}-${toAutomationIdSegment(objectId)}`
    return (
        <>
            <Button
                id={`${prefix}-open`}
                type="button"
                variant={variant}
                size="sm"
                className={className}
                disabled={disabled}
                onClick={() => setOpen(true)}
            >
                <MapPinIcon data-icon="inline-start" aria-hidden="true" />
                {label}
            </Button>
            <ArrangementDialog
                scope={scope}
                objectId={objectId}
                open={open}
                onOpenChange={setOpen}
                hasUnsavedChanges={hasUnsavedChanges}
                onSaved={onSaved}
                idPrefix={prefix}
                unitLabels={unitLabels}
                lineMeta={lineMeta}
                initialView={initialView}
                initialLineId={initialLineId}
            />
        </>
    )
}

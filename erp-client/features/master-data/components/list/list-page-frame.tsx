"use client"

import * as React from "react"

import {
    ListWorkspacePage,
    type ListWorkspacePageAction,
    type ListWorkSurfaceProps,
} from "@/components/business/list-workspace"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { masterDataListPermission } from "@/features/master-data/lib/data"
import type { MasterDataResource } from "@/features/master-data/types"
import { hasPermission } from "@/lib/permissions"

export function ListPageFrame({
    eyebrow = "基础资料",
    title,
    resource,
    description,
    views,
    alerts,
    actions,
    resultsLabel,
    resultsHeadingRef,
    loading,
    surface,
    children,
}: {
    eyebrow?: string
    title: string
    resource: MasterDataResource
    description?: React.ReactNode
    views?: React.ReactNode
    alerts?: React.ReactNode
    actions: readonly ListWorkspacePageAction[]
    resultsLabel: string
    resultsHeadingRef: React.RefObject<HTMLHeadingElement | null>
    loading: boolean
    surface?: ListWorkSurfaceProps
    children?: React.ReactNode
}) {
    const account = useAccountProfileQuery()
    const canExport =
        account.isSuccess &&
        hasPermission(
            account.data.permissions,
            masterDataListPermission[resource],
        )
    const visibleActions = canExport
        ? actions
        : actions.filter((action) => action.actionKey !== "export")

    return (
        <ListWorkspacePage
            eyebrow={eyebrow}
            title={title}
            description={description}
            views={views}
            actions={visibleActions}
            alerts={alerts}
            resultsLabel={resultsLabel}
            resultsHeadingRef={resultsHeadingRef}
            loading={loading}
            surface={surface}
        >
            {children}
        </ListWorkspacePage>
    )
}

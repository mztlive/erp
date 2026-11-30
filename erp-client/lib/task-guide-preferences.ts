"use client"

import { useCallback, useMemo, useSyncExternalStore } from "react"

export type TaskGuideTourKey =
    | "approval-standard"
    | "approval-high-risk"
    | "approval-rework"
    | "action-task"
    | "investigation-task"
    | "informational-task"

export type TaskGuidePreferences = Readonly<{
    enabled: boolean
    seenTours: Readonly<Record<string, true>>
}>

const GUIDE_PREF_CHANGE_EVENT = "erp-workspace-guide-preferences-change"

function normalizeUserKey(userId?: string): string {
    const trimmed = userId?.trim()
    return trimmed ? trimmed : "default"
}

function enabledStorageKey(userId?: string): string {
    return `erp.workspace.guide.enabled.${normalizeUserKey(userId)}`
}

function seenStorageKey(userId?: string): string {
    return `erp.workspace.guide.seen.${normalizeUserKey(userId)}`
}

function readRawSnapshot(userId?: string): string {
    if (typeof window === "undefined") return "1|[]"
    try {
        const enabledRaw = window.localStorage.getItem(
            enabledStorageKey(userId),
        )
        const enabledFlag = enabledRaw === "0" ? "0" : "1"
        const seenRaw =
            window.localStorage.getItem(seenStorageKey(userId)) ?? "[]"
        return `${enabledFlag}|${seenRaw}`
    } catch {
        return "1|[]"
    }
}

function parseRawSnapshot(snapshot: string): TaskGuidePreferences {
    const sep = snapshot.indexOf("|")
    const enabledFlag = sep >= 0 ? snapshot.slice(0, sep) : "1"
    const seenRaw = sep >= 0 ? snapshot.slice(sep + 1) : "[]"
    const seenTours: Record<string, true> = {}

    try {
        const parsed: unknown = JSON.parse(seenRaw)
        if (Array.isArray(parsed)) {
            for (const entry of parsed) {
                if (typeof entry === "string" && entry.trim()) {
                    seenTours[entry] = true
                }
            }
        }
    } catch {
        // 损坏的本地缓存回退为空已读集合
    }

    return {
        enabled: enabledFlag !== "0",
        seenTours,
    }
}

function notifyPreferenceChange(): void {
    if (typeof window === "undefined") return
    window.dispatchEvent(new Event(GUIDE_PREF_CHANGE_EVENT))
}

/** 设置是否启用工作台任务点击引导与新手漫游。 */
export function setTaskGuideEnabled(
    userId: string | undefined,
    enabled: boolean,
): void {
    if (typeof window === "undefined") return
    try {
        window.localStorage.setItem(
            enabledStorageKey(userId),
            enabled ? "1" : "0",
        )
    } catch {
        // 隐私模式下忽略本地存储写入失败
    }
    notifyPreferenceChange()
}

/** 标记指定任务原型的首次分步漫游已浏览。 */
export function markTaskGuideTourSeen(
    userId: string | undefined,
    tourKey: TaskGuideTourKey,
): void {
    if (typeof window === "undefined") return
    try {
        const key = seenStorageKey(userId)
        const current = parseRawSnapshot(readRawSnapshot(userId)).seenTours
        if (current[tourKey]) return
        const nextList = [...Object.keys(current), tourKey]
        window.localStorage.setItem(key, JSON.stringify(nextList))
    } catch {
        // 隐私模式下忽略本地存储写入失败
    }
    notifyPreferenceChange()
}

/** 重置当前用户已读的任务原型漫游记录。 */
export function resetTaskGuideSeenTours(userId?: string): void {
    if (typeof window === "undefined") return
    try {
        window.localStorage.removeItem(seenStorageKey(userId))
    } catch {
        // 隐私模式下忽略本地存储写入失败
    }
    notifyPreferenceChange()
}

/** 读取并跨页签同步当前用户的任务页引导偏好。 */
export function useTaskGuidePreferences(userId?: string): TaskGuidePreferences {
    const enabledKey = enabledStorageKey(userId)
    const seenKey = seenStorageKey(userId)

    const subscribe = useCallback(
        (listener: () => void) => {
            if (typeof window === "undefined") return () => {}
            const onStorage = (event: StorageEvent) => {
                if (
                    event.key === null ||
                    event.key === enabledKey ||
                    event.key === seenKey
                ) {
                    listener()
                }
            }
            window.addEventListener(GUIDE_PREF_CHANGE_EVENT, listener)
            window.addEventListener("storage", onStorage)
            return () => {
                window.removeEventListener(GUIDE_PREF_CHANGE_EVENT, listener)
                window.removeEventListener("storage", onStorage)
            }
        },
        [enabledKey, seenKey],
    )

    const getSnapshot = useCallback(() => readRawSnapshot(userId), [userId])
    const raw = useSyncExternalStore(subscribe, getSnapshot, () => "1|[]")

    return useMemo(() => parseRawSnapshot(raw), [raw])
}

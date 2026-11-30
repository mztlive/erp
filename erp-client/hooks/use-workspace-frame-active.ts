"use client"

import { useCallback, useSyncExternalStore } from "react"

import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"

function getSnapshot(): boolean {
    if (typeof document === "undefined") return false
    return isWorkspaceFrameActive() && document.visibilityState === "visible"
}

function getServerSnapshot(): boolean {
    return false
}

/**
 * 监听当前工作台页面是否处于活跃且可见的页签帧：
 * - 多 Tab iframe 后台隐藏时不触发引导动画；
 * - 独立顶层页面在浏览器标签可见时为 true。
 */
export function useWorkspaceFrameActive(): boolean {
    const subscribe = useCallback((listener: () => void) => {
        if (typeof document === "undefined") return () => {}

        document.addEventListener("visibilitychange", listener)

        let observer: MutationObserver | null = null
        try {
            const frame = window.frameElement
            if (frame && typeof MutationObserver !== "undefined") {
                observer = new MutationObserver(listener)
                observer.observe(frame, {
                    attributes: true,
                    attributeFilter: ["data-workspace-active"],
                })
            }
        } catch {
            // 跨域或受限容器忽略 frameElement 观察
        }

        return () => {
            document.removeEventListener("visibilitychange", listener)
            observer?.disconnect()
        }
    }, [])

    return useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot)
}

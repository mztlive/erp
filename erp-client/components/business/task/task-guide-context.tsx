"use client"

import {
    createContext,
    useCallback,
    useContext,
    useEffect,
    useState,
    type ReactNode,
} from "react"

import { useWorkspaceFrameActive } from "@/hooks/use-workspace-frame-active"
import { useTaskGuidePreferences } from "@/lib/task-guide-preferences"
import { cn } from "@/lib/utils"

export type ActionGuideTone = "primary" | "warning" | "destructive"

export type WorkspaceTaskGuideControl = Readonly<{
    userId?: string
    idPrefix: string
    canRunTour: boolean
    tourOpen: boolean
    enabled: boolean
    setEnabled: (next: boolean) => void
    startTour: () => void
    closeTour: () => void
}>

const WorkspaceTaskGuideUserContext = createContext<string | undefined>(
    undefined,
)

export const WorkspaceTaskGuideContext =
    createContext<WorkspaceTaskGuideControl | null>(null)

/**
 * 在工作台列表/抽屉宿主层注入当前登录用户 ID，使工作台引导偏好按用户隔离且不引入反向依赖。
 */
export function WorkspaceTaskGuideUserProvider({
    userId,
    children,
}: {
    userId?: string
    children: ReactNode
}) {
    return (
        <WorkspaceTaskGuideUserContext.Provider value={userId}>
            {children}
        </WorkspaceTaskGuideUserContext.Provider>
    )
}

export function useWorkspaceTaskGuideUserId(): string | undefined {
    return useContext(WorkspaceTaskGuideUserContext)
}

export function useWorkspaceTaskGuide(): WorkspaceTaskGuideControl | null {
    return useContext(WorkspaceTaskGuideContext)
}

export type ActionGuideBeaconDotProps = Readonly<{
    active?: boolean
    tone?: ActionGuideTone
    placement?: "corner" | "inline"
    className?: string
}>

/**
 * 轻量呼吸圆点提示：
 * - `placement="inline"` 适用于横向滚动的页签内，避免负边距角标被容器纵向裁切；
 * - `placement="corner"` 适用于按钮或入口右上角锚点。
 */
export function ActionGuideBeaconDot({
    active = true,
    tone = "primary",
    placement = "inline",
    className,
}: ActionGuideBeaconDotProps) {
    const guide = useWorkspaceTaskGuide()
    const contextUserId = useWorkspaceTaskGuideUserId()
    const fallbackPreferences = useTaskGuidePreferences(
        guide ? undefined : contextUserId,
    )
    const frameActive = useWorkspaceFrameActive()

    const guideEnabled = guide ? guide.enabled : fallbackPreferences.enabled
    const tourOpen = guide ? guide.tourOpen : false
    const visible = active && guideEnabled && !tourOpen && frameActive

    if (!visible) return null

    return (
        <span
            aria-hidden="true"
            data-slot="action-guide-beacon"
            data-placement={placement}
            data-guide-tone={tone}
            className={className}
        />
    )
}

export type ActionGuideCueProps = Readonly<{
    active: boolean
    variant?: "pulse" | "beacon"
    tone?: ActionGuideTone
    placement?: "corner" | "inline"
    resetKey?: string | number
    dismissOnInteract?: boolean
    guideTarget?: string
    className?: string
    children: ReactNode
}>

/**
 * L1 轻量点击微引导包裹原语：
 * - `pulse`：在可点击目标外扩 3 次克制语义波纹光环后自然静止；
 * - `beacon`：在目标右上角或行内挂载 3 次声呐扩散呼吸圆点；
 * - 鼠标悬停、聚焦或点击后立即静默，不遮挡操作且不引发任何布局抖动。
 */
export function ActionGuideCue({
    active,
    variant = "pulse",
    tone = "primary",
    placement = "corner",
    resetKey,
    dismissOnInteract = true,
    guideTarget,
    className,
    children,
}: ActionGuideCueProps) {
    const guide = useWorkspaceTaskGuide()
    const contextUserId = useWorkspaceTaskGuideUserId()
    const fallbackPreferences = useTaskGuidePreferences(
        guide ? undefined : contextUserId,
    )
    const frameActive = useWorkspaceFrameActive()
    const [dismissed, setDismissed] = useState(false)

    useEffect(() => {
        setDismissed(false)
    }, [active, resetKey])

    const guideEnabled = guide ? guide.enabled : fallbackPreferences.enabled
    const tourOpen = guide ? guide.tourOpen : false
    const isCueActive =
        active && guideEnabled && !tourOpen && frameActive && !dismissed

    const dismiss = useCallback(() => {
        if (dismissOnInteract && isCueActive) {
            setDismissed(true)
        }
    }, [dismissOnInteract, isCueActive])

    return (
        <span
            data-slot="action-guide-cue"
            data-guide-cue={variant}
            data-guide-tone={tone}
            data-guide-active={isCueActive ? "true" : "false"}
            data-guide-target={guideTarget}
            className={cn("relative inline-flex shrink-0", className)}
            onPointerEnter={dismiss}
            onClickCapture={dismiss}
            onFocusCapture={dismiss}
        >
            {children}
            {variant === "beacon" && isCueActive ? (
                <span
                    aria-hidden="true"
                    data-slot="action-guide-beacon"
                    data-placement={placement}
                    data-guide-tone={tone}
                />
            ) : null}
        </span>
    )
}

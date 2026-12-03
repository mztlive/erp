/**
 * 投递动效：提交后台任务后发出 Toast，并将星星沿二次贝塞尔曲线投递到顶栏或门户任务入口。
 */

"use client"

import * as React from "react"
import { useQueryClient } from "@tanstack/react-query"
import { StarIcon } from "lucide-react"
import { createPortal } from "react-dom"

import { toast } from "@/components/ui/toast"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"
import {
    NAV_DELIVERY_TARGETS,
    launchControlPoint,
    quadraticBezier,
    rectCenter,
    subscribeNavDelivery,
    type NavDeliveryKind,
    type NavDeliveryPoint,
} from "@/lib/nav-delivery"
import { useRouter } from "@/lib/navigation"
import { hasPermission } from "@/lib/permissions"
import { SHELL_Z_INDEX } from "@/lib/shell-constants"
import { useWorkspaceShellBridge } from "@/lib/workspace-shell-bridge"

const FLIGHT_DURATION_MS = 420
const PULSE_DURATION_MS = 650

type ActivePulse = {
    key: number
    x: number
    y: number
}

function createDeliveryStarElement(
    templateIcon: Element | null | undefined,
    origin: NavDeliveryPoint,
    control: NavDeliveryPoint,
    target: NavDeliveryPoint,
    reducedMotion: boolean,
): HTMLSpanElement {
    const star = document.createElement("span")
    star.id = "nav-delivery-active-star"
    star.setAttribute("data-slot", "nav-delivery-star")
    star.className =
        "pointer-events-none fixed top-0 left-0 flex size-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center"
    star.setAttribute("data-origin-x", origin.x.toFixed(2))
    star.setAttribute("data-origin-y", origin.y.toFixed(2))
    star.setAttribute("data-control-x", control.x.toFixed(2))
    star.setAttribute("data-control-y", control.y.toFixed(2))
    star.setAttribute("data-target-x", target.x.toFixed(2))
    star.setAttribute("data-target-y", target.y.toFixed(2))
    star.setAttribute("data-reduced-motion", reducedMotion ? "true" : "false")
    if (templateIcon) {
        star.appendChild(templateIcon.cloneNode(true))
    }
    return star
}

/**
 * 挂在工作区壳与供应商门户壳上，接收提交成功后的投递。
 */
export function NavDeliveryOverlay() {
    const router = useRouter()
    const queryClient = useQueryClient()
    const { profile } = useWorkspaceShellBridge()
    const hasBackgroundJobPermission = hasPermission(
        profile.data?.permissions,
        "background_job:list",
    )
    const notifiedTasks = React.useRef(new Set<string>())
    const overlayRef = React.useRef<HTMLDivElement | null>(null)
    const starTemplateRef = React.useRef<HTMLSpanElement | null>(null)
    const activeStarRef = React.useRef<HTMLSpanElement | null>(null)
    const rafIdRef = React.useRef<number | null>(null)
    const cleanupRafRef = React.useRef<number | null>(null)
    const pulseSeqRef = React.useRef(0)
    const pulseTimer = React.useRef<number | null>(null)
    const [mounted, setMounted] = React.useState(false)
    const [pulse, setPulse] = React.useState<ActivePulse | null>(null)

    React.useEffect(() => {
        setMounted(true)
    }, [])

    const cancelActiveFlight = React.useCallback(() => {
        if (rafIdRef.current !== null) {
            window.cancelAnimationFrame(rafIdRef.current)
            rafIdRef.current = null
        }
        if (cleanupRafRef.current !== null) {
            window.cancelAnimationFrame(cleanupRafRef.current)
            cleanupRafRef.current = null
        }
        if (activeStarRef.current) {
            activeStarRef.current.remove()
            activeStarRef.current = null
        }
    }, [])

    const pulseAt = React.useCallback((point: NavDeliveryPoint) => {
        if (pulseTimer.current != null) window.clearTimeout(pulseTimer.current)
        pulseSeqRef.current += 1
        setPulse({ key: pulseSeqRef.current, x: point.x, y: point.y })
        pulseTimer.current = window.setTimeout(() => {
            setPulse(null)
            pulseTimer.current = null
        }, PULSE_DURATION_MS)
    }, [])

    React.useEffect(() => {
        const unsubscribe = subscribeNavDelivery(
            ({ kind, origin, task, animate }) => {
                const destination = deliveryDestination(
                    kind,
                    hasBackgroundJobPermission,
                )
                if (task) {
                    if (notifiedTasks.current.has(task.id)) return
                    notifiedTasks.current.add(task.id)
                    const oldest = notifiedTasks.current.values().next().value
                    if (notifiedTasks.current.size > 200 && oldest)
                        notifiedTasks.current.delete(oldest)
                    toast.add({
                        title: "已提交后台处理",
                        description: `任务 ${task.jobNo}，可离开当前页面，稍后到“${destination.label}”查看结果。`,
                        type: "info",
                        timeout: 6000,
                        actionProps: {
                            id: `data-transfer-notice-${toAutomationIdSegment(task.id)}-open`,
                            children: "查看任务",
                            onClick: () => router.push(destination.href),
                        },
                    })
                }
                void queryClient.invalidateQueries({
                    queryKey: taskCenterKeys.all,
                })
                void queryClient.invalidateQueries({
                    queryKey: backgroundJobKeys.all,
                })

                if (animate === false) return

                const overlay = overlayRef.current
                if (!overlay) return

                const targetEl = document.querySelector<HTMLElement>(
                    `[data-workspace-nav="${destination.nav}"]`,
                )
                if (kind === "portal-task") {
                    targetEl?.scrollIntoView({ block: "nearest" })
                }
                const primaryRect = targetEl?.getBoundingClientRect()
                const hasPrimaryTarget = Boolean(
                    primaryRect?.width && primaryRect.height,
                )
                const fallbackEl =
                    !hasPrimaryTarget && kind === "portal-task"
                        ? document.querySelector<HTMLElement>(
                              '[data-workspace-nav-fallback="portal-task"], #supplier-portal-sidebar-trigger',
                          )
                        : null
                const fallbackRect = fallbackEl?.getBoundingClientRect()
                const hasFallbackTarget = Boolean(
                    fallbackRect?.width && fallbackRect.height,
                )
                const targetRect = hasPrimaryTarget
                    ? primaryRect
                    : hasFallbackTarget
                      ? fallbackRect
                      : undefined
                const hasTarget = hasPrimaryTarget || hasFallbackTarget
                const target =
                    hasTarget && targetRect ? rectCenter(targetRect) : origin
                const control = launchControlPoint(origin, target)
                const reducedMotion = window.matchMedia(
                    "(prefers-reduced-motion: reduce)",
                ).matches

                cancelActiveFlight()
                overlay.setAttribute(
                    "data-last-delivery",
                    JSON.stringify({ origin, control, target, reducedMotion }),
                )

                const star = createDeliveryStarElement(
                    starTemplateRef.current?.firstElementChild,
                    origin,
                    control,
                    target,
                    reducedMotion,
                )

                if (reducedMotion) {
                    star.setAttribute("data-progress", "1")
                    star.setAttribute("data-current-x", target.x.toFixed(2))
                    star.setAttribute("data-current-y", target.y.toFixed(2))
                    star.style.left = `${target.x}px`
                    star.style.top = `${target.y}px`
                    overlay.appendChild(star)
                    activeStarRef.current = star
                    pulseAt(target)
                    cleanupRafRef.current = window.requestAnimationFrame(() => {
                        star.remove()
                        if (activeStarRef.current === star) {
                            activeStarRef.current = null
                        }
                        cleanupRafRef.current = null
                    })
                    return
                }

                star.setAttribute("data-progress", "0")
                star.setAttribute("data-current-x", origin.x.toFixed(2))
                star.setAttribute("data-current-y", origin.y.toFixed(2))
                star.style.left = `${origin.x}px`
                star.style.top = `${origin.y}px`
                overlay.appendChild(star)
                activeStarRef.current = star

                const startTime = performance.now()
                const step = (now: number) => {
                    const raw = Math.max(
                        0,
                        Math.min(1, (now - startTime) / FLIGHT_DURATION_MS),
                    )
                    if (raw <= 0) {
                        rafIdRef.current = window.requestAnimationFrame(step)
                        return
                    }
                    const eased = 1 - Math.pow(1 - raw, 2)
                    const x = quadraticBezier(
                        origin.x,
                        control.x,
                        target.x,
                        eased,
                    )
                    const y = quadraticBezier(
                        origin.y,
                        control.y,
                        target.y,
                        eased,
                    )
                    const progressAttr =
                        raw >= 1
                            ? "1"
                            : Math.min(
                                  0.999999,
                                  Math.max(0.000001, eased),
                              ).toFixed(6)
                    star.setAttribute("data-progress", progressAttr)
                    star.setAttribute("data-current-x", x.toFixed(2))
                    star.setAttribute("data-current-y", y.toFixed(2))
                    star.style.left = `${x}px`
                    star.style.top = `${y}px`

                    if (raw < 1) {
                        rafIdRef.current = window.requestAnimationFrame(step)
                    } else {
                        rafIdRef.current = null
                        pulseAt(target)
                        cleanupRafRef.current = window.requestAnimationFrame(
                            () => {
                                star.remove()
                                if (activeStarRef.current === star) {
                                    activeStarRef.current = null
                                }
                                cleanupRafRef.current = null
                            },
                        )
                    }
                }
                rafIdRef.current = window.requestAnimationFrame(step)
            },
        )
        return () => {
            unsubscribe()
            cancelActiveFlight()
            if (pulseTimer.current != null) {
                window.clearTimeout(pulseTimer.current)
                pulseTimer.current = null
            }
        }
    }, [
        cancelActiveFlight,
        hasBackgroundJobPermission,
        pulseAt,
        queryClient,
        router,
    ])

    if (!mounted) return null

    return createPortal(
        <div
            ref={overlayRef}
            data-slot="nav-delivery-overlay"
            className="pointer-events-none fixed inset-0"
            style={{ zIndex: SHELL_Z_INDEX.navDeliveryOverlay }}
            aria-hidden="true"
        >
            <span ref={starTemplateRef} className="hidden" aria-hidden="true">
                <StarIcon
                    className="size-4 fill-current text-warning drop-shadow-xs"
                    aria-hidden="true"
                />
            </span>
            {pulse ? (
                <span
                    key={pulse.key}
                    data-slot="nav-delivery-pulse"
                    className="fixed top-0 left-0 size-8 -translate-x-1/2 -translate-y-1/2 rounded-full bg-primary/20 motion-safe:animate-ping"
                    style={{ left: pulse.x, top: pulse.y }}
                />
            ) : null}
        </div>,
        document.body,
    )
}

/** 文件/后台任务优先投递到顶栏后台任务入口，无后台列表权限时链接回个人文件任务。 */
function deliveryDestination(
    kind: NavDeliveryKind,
    hasBackgroundJobPermission: boolean,
) {
    if (kind === "portal-task")
        return {
            nav: NAV_DELIVERY_TARGETS[kind],
            label: "我的文件任务",
            href: "/supplier-portal/tasks",
        }
    const canViewBackgroundJobs =
        hasBackgroundJobPermission ||
        Boolean(
            document.querySelector(
                '[data-workspace-nav="governance-background-jobs"]',
            ),
        )
    if (kind === "selection-booklet")
        return {
            nav: NAV_DELIVERY_TARGETS[kind],
            label: "后台任务",
            href: "/sales/selection",
        }
    if (!canViewBackgroundJobs)
        return {
            nav: NAV_DELIVERY_TARGETS[kind],
            label: "我的文件任务",
            href: "/account/data-transfers",
        }
    return {
        nav: NAV_DELIVERY_TARGETS[kind],
        label: "后台任务",
        href: "/governance/background-jobs",
    }
}

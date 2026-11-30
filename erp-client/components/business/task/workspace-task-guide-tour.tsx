"use client"

import {
    useCallback,
    useEffect,
    useLayoutEffect,
    useMemo,
    useRef,
    useState,
    type ReactNode,
    type RefObject,
} from "react"
import { createPortal } from "react-dom"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    CompassIcon,
    MousePointerClickIcon,
    XIcon,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import {
    Popover,
    PopoverContent,
    PopoverDescription,
    PopoverHeader,
    PopoverTitle,
    PopoverTrigger,
} from "@/components/ui/popover"
import { useWorkspaceFrameActive } from "@/hooks/use-workspace-frame-active"
import {
    markTaskGuideTourSeen,
    setTaskGuideEnabled,
    useTaskGuidePreferences,
    type TaskGuideTourKey,
} from "@/lib/task-guide-preferences"
import { cn } from "@/lib/utils"

import {
    WorkspaceTaskGuideContext,
    useWorkspaceTaskGuide,
    useWorkspaceTaskGuideUserId,
    type WorkspaceTaskGuideControl,
} from "./task-guide-context"

export type TaskGuideArchetype =
    | "decision"
    | "action"
    | "investigation"
    | "informational"

type TaskGuideStep = Readonly<{
    id: string
    target: HTMLElement
    title: string
    description: string
    clickHint?: boolean
}>

type TaskGuideScenario = Readonly<{
    tourKey: TaskGuideTourKey
    steps: readonly TaskGuideStep[]
}>

type SpotlightRect = Readonly<{
    top: number
    left: number
    width: number
    height: number
}>

const BLOCKING_MODAL_SELECTOR = [
    '[role="dialog"]:not([data-closed]):not([data-slot="toast"]):not([data-slot="task-guide-tour"]):not([data-business-component="task-action-sheet"])',
    '[role="alertdialog"]:not([data-closed])',
    '[data-slot="popover-content"][data-open]',
].join(", ")

const useIsomorphicLayoutEffect =
    typeof window !== "undefined" ? useLayoutEffect : useEffect

function isElementVisible(node: Element | null): node is HTMLElement {
    if (!(node instanceof HTMLElement)) return false
    const rect = node.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return false
    const style = window.getComputedStyle(node)
    return style.display !== "none" && style.visibility !== "hidden"
}

function findFirstVisible(
    root: HTMLElement,
    selectors: readonly string[],
): HTMLElement | null {
    for (const selector of selectors) {
        const candidates = root.querySelectorAll(selector)
        for (const candidate of candidates) {
            if (isElementVisible(candidate)) {
                return candidate
            }
        }
    }
    return null
}

function hasVisibleBusyIndicator(root: HTMLElement): boolean {
    const busy = root.querySelectorAll(
        '[aria-busy="true"], [data-slot="spinner"]',
    )
    for (const node of busy) {
        if (isElementVisible(node)) return true
    }
    return false
}

function hasOpenBlockingModal(): boolean {
    if (typeof document === "undefined") return false
    return document.querySelector(BLOCKING_MODAL_SELECTOR) !== null
}

function resolveTaskGuideScenario(
    root: HTMLElement,
    archetype: TaskGuideArchetype,
): TaskGuideScenario | null {
    const reworkCard = findFirstVisible(root, [
        '[data-slot="rework-command-card"]',
    ])
    const railTarget = findFirstVisible(root, [
        '[data-slot="workspace-approval-context-rail"]',
        '[data-slot="workbench-context-rail"]',
        '[data-testid="workspace-workbench-rail-toggle"]',
    ])
    const footerPrimaryButton = findFirstVisible(root, [
        '[data-slot="workspace-task-footer"] button[data-slot="button"][data-variant="default"]',
        '[data-slot="workspace-task-footer"]',
    ])

    if (reworkCard) {
        const steps: TaskGuideStep[] = [
            {
                id: "rework-card",
                target: reworkCard,
                title: "先看驳回原因与处理态势",
                description:
                    "聚焦上轮驳回意见与校验结论；若存在待修复项，可直接点击卡片内的直达入口。",
                clickHint: Boolean(reworkCard.querySelector("button, a")),
            },
        ]
        if (railTarget) {
            steps.push({
                id: "rework-rail",
                target: railTarget,
                title: "对照审批记录与附件",
                description:
                    "可在右栏核对审批历史与原始附件，支持拖拽中间分割线调宽对照。",
            })
        }
        if (footerPrimaryButton) {
            steps.push({
                id: "rework-footer",
                target: footerPrimaryButton,
                title: "核对完成后提交或放弃",
                description:
                    "修复完成且校验通过后点击底栏主按钮重新提交，若前提已失效可选择放弃办理。",
                clickHint: true,
            })
        }
        return { tourKey: "approval-rework", steps }
    }

    const highRiskBar = findFirstVisible(root, [
        '[data-slot="task-risk-summary-bar"][data-severity="destructive"]',
    ])
    const highRiskBarAny = findFirstVisible(root, [
        '[data-slot="approval-action-bar"][data-high-risk="true"]',
    ])

    if (archetype === "decision" && (highRiskBar || highRiskBarAny)) {
        const riskOrSummaryTarget = findFirstVisible(root, [
            '[data-slot="task-risk-summary-bar"]',
            '[data-slot="workbench-kpi-strip"]',
            '[data-slot="workspace-task-body"]',
        ])
        const approveTarget = findFirstVisible(root, [
            '[data-guide-target="approval-approve"]',
            '[data-slot="approval-action-bar"]',
            '[data-slot="workspace-task-footer"]',
        ])
        const steps: TaskGuideStep[] = []
        if (riskOrSummaryTarget) {
            steps.push({
                id: "high-risk-summary",
                target: riskOrSummaryTarget,
                title: "优先核验高危风险提示",
                description:
                    "高危单据请先点击风险条右侧入口，系统会自动清除筛选并脉冲定位异常行。",
                clickHint: Boolean(
                    riskOrSummaryTarget.querySelector("button, a"),
                ),
            })
        }
        if (railTarget) {
            steps.push({
                id: "high-risk-rail",
                target: railTarget,
                title: "对照附件与来源依据",
                description:
                    "按 P 快速切到附件对照、按 H 查看审批记录，拖动分割线可放大对比视角。",
                clickHint: true,
            })
        }
        if (approveTarget) {
            steps.push({
                id: "high-risk-decision",
                target: approveTarget,
                title: "确认风险后再提交审批",
                description:
                    "核实无误后点「通过审批」将弹出二次核对确认窗；需退回修改请点「驳回」或按 R。",
                clickHint: true,
            })
        }
        return steps.length > 0
            ? { tourKey: "approval-high-risk", steps }
            : null
    }

    if (archetype === "decision") {
        const summaryTarget = findFirstVisible(root, [
            '[data-slot="task-risk-summary-bar"]',
            '[data-slot="workbench-kpi-strip"]',
            '[data-slot="decision-kpi-bar"]',
            '[data-slot="workspace-task-body"]',
        ])
        const approveTarget = findFirstVisible(root, [
            '[data-guide-target="approval-approve"]',
            '[data-slot="approval-action-bar"]',
            '[data-slot="workspace-task-footer"]',
        ])
        const steps: TaskGuideStep[] = []
        if (summaryTarget) {
            steps.push({
                id: "decision-summary",
                target: summaryTarget,
                title: "核对关键指标与单据事实",
                description:
                    "首屏集中呈现关键金额、风险提醒与核心单据字段，支持一键定位明细。",
            })
        }
        if (railTarget) {
            steps.push({
                id: "decision-rail",
                target: railTarget,
                title: "右栏对照附件与审批记录",
                description:
                    "点页签即可切换附件对照或审批轨迹并自动扩宽；按 P / H / ] 也能快捷控制。",
                clickHint: true,
            })
        }
        if (approveTarget) {
            steps.push({
                id: "decision-footer",
                target: approveTarget,
                title: "在底栏通过或驳回",
                description:
                    "可勾选左下角「处理后自动下一项」连续审单；点击主按钮通过，或点「驳回」选用常用短语。",
                clickHint: true,
            })
        }
        return steps.length > 0 ? { tourKey: "approval-standard", steps } : null
    }

    if (archetype === "investigation") {
        const diagnosticTarget = findFirstVisible(root, [
            '[data-slot="task-risk-summary-bar"]',
            '[data-slot="workbench-alert-banner"]',
            '[data-slot="workspace-task-body"]',
        ])
        const steps: TaskGuideStep[] = []
        if (diagnosticTarget) {
            steps.push({
                id: "investigation-summary",
                target: diagnosticTarget,
                title: "查看故障诊断与影响范围",
                description:
                    "先确认异常原因与关联影响对象，避免重复提交或遗漏状态修复。",
            })
        }
        if (railTarget) {
            steps.push({
                id: "investigation-rail",
                target: railTarget,
                title: "核对诊断载荷与日志",
                description:
                    "右侧面板提供关联单据、时间线与技术载荷详情供对照排查。",
            })
        }
        if (footerPrimaryButton) {
            steps.push({
                id: "investigation-footer",
                target: footerPrimaryButton,
                title: "核实后在底栏执行处置",
                description:
                    "确认处置方式后点击底栏主按钮完成闭环，或按需刷新最新状态。",
                clickHint: true,
            })
        }
        return steps.length > 0
            ? { tourKey: "investigation-task", steps }
            : null
    }

    if (archetype === "action") {
        const bodyTarget = findFirstVisible(root, [
            '[data-slot="task-risk-summary-bar"]',
            '[data-slot="workbench-kpi-strip"]',
            '[data-slot="workspace-task-body"]',
        ])
        const steps: TaskGuideStep[] = []
        if (bodyTarget) {
            steps.push({
                id: "action-body",
                target: bodyTarget,
                title: "核对业务依据并完成录入",
                description:
                    "上部展示只读业务依据与进度指标，确认无误后在下方完成配平或执行登记。",
            })
        }
        if (railTarget) {
            steps.push({
                id: "action-rail",
                target: railTarget,
                title: "按需展开来源单据对照",
                description:
                    "点击可展开右侧参考对照栏，边核对原始单据边填写或分配明细。",
                clickHint: true,
            })
        }
        if (footerPrimaryButton) {
            steps.push({
                id: "action-footer",
                target: footerPrimaryButton,
                title: "就绪后点击底栏主按钮提交",
                description:
                    "信息校验齐备时主按钮会出现轻柔蓝色脉冲提示，也可按 Ctrl/⌘+Enter 快速提交。",
                clickHint: true,
            })
        }
        return steps.length > 0 ? { tourKey: "action-task", steps } : null
    }

    const overviewTarget = findFirstVisible(root, [
        '[data-slot="workbench-kpi-strip"]',
        '[data-slot="workspace-task-body"]',
    ])
    const steps: TaskGuideStep[] = []
    if (overviewTarget) {
        steps.push({
            id: "info-body",
            target: overviewTarget,
            title: "核对单据核心信息",
            description:
                "该任务当前为只读速览态，可在主区查看完整业务事实与明细。",
        })
    }
    if (railTarget) {
        steps.push({
            id: "info-rail",
            target: railTarget,
            title: "查看审批轨迹与附件",
            description: "可在右栏切换审批记录、原始附件与单据全动态。",
        })
    }
    return steps.length > 0 ? { tourKey: "informational-task", steps } : null
}

function measureSpotlightRect(target: HTMLElement): SpotlightRect {
    const raw = target.getBoundingClientRect()
    const pad = 4
    const maxW = window.innerWidth - 8
    const maxH = window.innerHeight - 8

    let height = raw.height
    if (
        target.getAttribute("data-slot") === "workspace-task-body" &&
        raw.height > window.innerHeight * 0.55
    ) {
        height = Math.min(raw.height, 260)
    }

    const top = Math.max(4, Math.min(raw.top - pad, window.innerHeight - 36))
    const left = Math.max(4, Math.min(raw.left - pad, window.innerWidth - 36))
    const width = Math.max(24, Math.min(raw.width + pad * 2, maxW - left + 4))
    const clampedHeight = Math.max(
        24,
        Math.min(height + pad * 2, maxH - top + 4),
    )

    return { top, left, width, height: clampedHeight }
}

function computePopoverPosition(
    spotlight: SpotlightRect,
    cardWidth: number,
    cardHeight: number,
): Readonly<{ top: number; left: number }> {
    const gap = 12
    const margin = 12
    const vw = window.innerWidth
    const vh = window.innerHeight

    const spaceBelow = vh - (spotlight.top + spotlight.height) - margin
    const spaceAbove = spotlight.top - margin
    const spaceLeft = spotlight.left - margin
    const spaceRight = vw - (spotlight.left + spotlight.width) - margin

    let top: number
    let left: number

    if (spaceBelow >= cardHeight + gap) {
        top = spotlight.top + spotlight.height + gap
        left = spotlight.left
    } else if (spaceAbove >= cardHeight + gap) {
        top = spotlight.top - cardHeight - gap
        left = spotlight.left
    } else if (spaceLeft >= cardWidth + gap) {
        top = spotlight.top
        left = spotlight.left - cardWidth - gap
    } else if (spaceRight >= cardWidth + gap) {
        top = spotlight.top
        left = spotlight.left + spotlight.width + gap
    } else {
        top =
            spaceBelow >= spaceAbove
                ? spotlight.top + spotlight.height + gap
                : spotlight.top - cardHeight - gap
        left = spotlight.left
    }

    return {
        top: Math.max(margin, Math.min(top, vh - cardHeight - margin)),
        left: Math.max(margin, Math.min(left, vw - cardWidth - margin)),
    }
}

/**
 * 自动为非审批类工作台底栏唯一主蓝操作按钮绑定就绪脉冲引导：
 * - 当存在高危风险条或驳回待处理阻断/修复态时不激活主按钮脉冲，避免诱导盲点；
 * - 从禁用态首次转为可用态时自动播放 3 次柔和脉冲，交互或动画结束后静默。
 */
function useAutoFooterPrimaryCue({
    rootRef,
    footerActionsRef,
    enabled,
    tourOpen,
    frameActive,
    resetKey,
}: {
    rootRef: RefObject<HTMLElement | null>
    footerActionsRef: RefObject<HTMLDivElement | null>
    enabled: boolean
    tourOpen: boolean
    frameActive: boolean
    resetKey?: string
}) {
    const activeBtnRef = useRef<HTMLButtonElement | null>(null)
    const mutedBtnRef = useRef<HTMLButtonElement | null>(null)
    const wasDisabledRef = useRef<boolean>(false)

    useEffect(() => {
        mutedBtnRef.current = null
        wasDisabledRef.current = false
    }, [resetKey])

    useEffect(() => {
        const root = rootRef.current
        const footer = footerActionsRef.current
        if (!root || !footer) return

        const clearActiveCue = (btn: HTMLButtonElement | null) => {
            if (!btn) return
            if (btn.getAttribute("data-guide-cue") === "pulse") {
                btn.setAttribute("data-guide-active", "false")
            }
            if (activeBtnRef.current === btn) {
                activeBtnRef.current = null
            }
        }

        const listenersCleanup = { current: () => {} }

        const sync = () => {
            listenersCleanup.current()
            listenersCleanup.current = () => {}

            const hasApprovalBar = Boolean(
                footer.querySelector('[data-slot="approval-action-bar"]'),
            )
            const hasHighRisk = Boolean(
                root.querySelector(
                    '[data-slot="task-risk-summary-bar"][data-severity="destructive"]',
                ),
            )
            const hasBlockingRework = Boolean(
                root.querySelector(
                    '[data-slot="rework-command-card"][data-rework-stance="needs_fix"], [data-slot="rework-command-card"][data-rework-stance="blocked"]',
                ),
            )

            const candidates = Array.from(
                footer.querySelectorAll<HTMLButtonElement>(
                    'button[data-slot="button"][data-variant="default"]:not([data-guide-cue="off"])',
                ),
            ).filter(
                (btn) =>
                    !btn.closest('[data-slot="action-guide-cue"]') &&
                    isElementVisible(btn),
            )

            if (candidates.length !== 1) {
                clearActiveCue(activeBtnRef.current)
                return
            }

            const btn = candidates[0]
            const isDisabled =
                btn.disabled || btn.getAttribute("aria-disabled") === "true"

            if (isDisabled) {
                wasDisabledRef.current = true
                if (mutedBtnRef.current === btn) {
                    mutedBtnRef.current = null
                }
                clearActiveCue(btn)
                return
            }

            if (wasDisabledRef.current) {
                wasDisabledRef.current = false
                mutedBtnRef.current = null
            }

            const allowed =
                enabled &&
                !tourOpen &&
                frameActive &&
                !hasApprovalBar &&
                !hasHighRisk &&
                !hasBlockingRework

            if (!allowed || mutedBtnRef.current === btn) {
                clearActiveCue(btn)
                return
            }

            if (activeBtnRef.current && activeBtnRef.current !== btn) {
                clearActiveCue(activeBtnRef.current)
            }

            btn.setAttribute("data-guide-cue", "pulse")
            btn.setAttribute("data-guide-tone", "primary")
            btn.setAttribute("data-guide-active", "true")
            activeBtnRef.current = btn

            const mute = () => {
                mutedBtnRef.current = btn
                clearActiveCue(btn)
            }

            btn.addEventListener("pointerenter", mute, { once: true })
            btn.addEventListener("click", mute, { once: true })
            btn.addEventListener("focus", mute, { once: true })
            btn.addEventListener("animationend", mute, { once: true })

            listenersCleanup.current = () => {
                btn.removeEventListener("pointerenter", mute)
                btn.removeEventListener("click", mute)
                btn.removeEventListener("focus", mute)
                btn.removeEventListener("animationend", mute)
            }
        }

        sync()

        if (typeof MutationObserver === "undefined") {
            return () => {
                listenersCleanup.current()
                clearActiveCue(activeBtnRef.current)
            }
        }

        const observer = new MutationObserver(sync)
        observer.observe(root, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: [
                "disabled",
                "aria-disabled",
                "data-variant",
                "data-severity",
                "data-rework-stance",
                "hidden",
                "class",
            ],
        })

        return () => {
            observer.disconnect()
            listenersCleanup.current()
            clearActiveCue(activeBtnRef.current)
        }
    }, [enabled, footerActionsRef, frameActive, resetKey, rootRef, tourOpen])
}

export type WorkspaceTaskGuideHostProps = Readonly<{
    rootRef: RefObject<HTMLElement | null>
    footerActionsRef: RefObject<HTMLDivElement | null>
    archetype: TaskGuideArchetype
    framed: boolean
    idPrefix: string
    userId?: string
    resetKey?: string
    children: ReactNode
}>

/**
 * 工作台统一引导宿主：管理偏好、活跃帧守卫、L1 底栏主操作就绪脉冲与 L2 首次聚光灯漫游。
 */
export function WorkspaceTaskGuideHost({
    rootRef,
    footerActionsRef,
    archetype,
    framed,
    idPrefix,
    userId,
    resetKey,
    children,
}: WorkspaceTaskGuideHostProps) {
    const contextUserId = useWorkspaceTaskGuideUserId()
    const resolvedUserId = userId ?? contextUserId
    const preferences = useTaskGuidePreferences(resolvedUserId)
    const frameActive = useWorkspaceFrameActive()

    const [tourOpen, setTourOpen] = useState(false)
    const [activeTourKey, setActiveTourKey] = useState<TaskGuideTourKey | null>(
        null,
    )
    const [steps, setSteps] = useState<readonly TaskGuideStep[]>([])
    const [stepIndex, setStepIndex] = useState(0)
    const autoLaunchedKeyRef = useRef<string | null>(null)

    const canRunTour = framed

    useEffect(() => {
        setTourOpen(false)
        setSteps([])
        setStepIndex(0)
        autoLaunchedKeyRef.current = null
    }, [resetKey, archetype])

    const closeTour = useCallback(() => {
        if (activeTourKey) {
            markTaskGuideTourSeen(resolvedUserId, activeTourKey)
        }
        setTourOpen(false)
    }, [activeTourKey, resolvedUserId])

    const startTour = useCallback(() => {
        if (!canRunTour || !rootRef.current) return
        const scenario = resolveTaskGuideScenario(rootRef.current, archetype)
        if (!scenario || scenario.steps.length === 0) return
        setActiveTourKey(scenario.tourKey)
        setSteps(scenario.steps)
        setStepIndex(0)
        setTourOpen(true)
    }, [archetype, canRunTour, rootRef])

    const setEnabled = useCallback(
        (next: boolean) => {
            setTaskGuideEnabled(resolvedUserId, next)
            if (!next && tourOpen) {
                if (activeTourKey) {
                    markTaskGuideTourSeen(resolvedUserId, activeTourKey)
                }
                setTourOpen(false)
            }
        },
        [activeTourKey, resolvedUserId, tourOpen],
    )

    useAutoFooterPrimaryCue({
        rootRef,
        footerActionsRef,
        enabled: preferences.enabled,
        tourOpen,
        frameActive,
        resetKey,
    })

    // 首次进入某类任务原型时等待骨架屏落定并自动启动分步漫游
    useEffect(() => {
        if (
            !canRunTour ||
            !preferences.enabled ||
            !frameActive ||
            tourOpen ||
            !rootRef.current
        ) {
            return
        }
        const root = rootRef.current
        const attemptKey = `${resetKey ?? ""}:${archetype}`
        if (autoLaunchedKeyRef.current === attemptKey) return

        const startedAt = Date.now()
        let debounceTimer: number | null = null
        let maxTimer: number | null = null
        let cancelled = false

        const clearTimers = () => {
            if (debounceTimer !== null) window.clearTimeout(debounceTimer)
            if (maxTimer !== null) window.clearTimeout(maxTimer)
            debounceTimer = null
            maxTimer = null
        }

        const tryLaunch = (forceWaitBypass: boolean) => {
            if (cancelled) return
            if (hasOpenBlockingModal()) return
            if (!forceWaitBypass && hasVisibleBusyIndicator(root)) return
            const scenario = resolveTaskGuideScenario(root, archetype)
            if (!scenario || scenario.steps.length === 0) return
            autoLaunchedKeyRef.current = attemptKey
            if (preferences.seenTours[scenario.tourKey]) return
            setActiveTourKey(scenario.tourKey)
            setSteps(scenario.steps)
            setStepIndex(0)
            setTourOpen(true)
        }

        const scheduleAttempt = () => {
            if (debounceTimer !== null) window.clearTimeout(debounceTimer)
            debounceTimer = window.setTimeout(() => {
                const elapsed = Date.now() - startedAt
                tryLaunch(elapsed >= 2300)
            }, 450)
        }

        scheduleAttempt()
        maxTimer = window.setTimeout(() => {
            tryLaunch(true)
        }, 2400)

        const observer =
            typeof MutationObserver !== "undefined"
                ? new MutationObserver(() => {
                      if (autoLaunchedKeyRef.current !== attemptKey) {
                          scheduleAttempt()
                      }
                  })
                : null
        observer?.observe(root, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ["aria-busy", "data-slot", "data-severity"],
        })

        return () => {
            cancelled = true
            clearTimers()
            observer?.disconnect()
        }
    }, [
        archetype,
        canRunTour,
        frameActive,
        preferences.enabled,
        preferences.seenTours,
        resetKey,
        rootRef,
        tourOpen,
    ])

    const control = useMemo<WorkspaceTaskGuideControl>(
        () => ({
            userId: resolvedUserId,
            idPrefix,
            canRunTour,
            tourOpen,
            enabled: preferences.enabled,
            setEnabled,
            startTour,
            closeTour,
        }),
        [
            canRunTour,
            closeTour,
            idPrefix,
            preferences.enabled,
            resolvedUserId,
            setEnabled,
            startTour,
            tourOpen,
        ],
    )

    return (
        <WorkspaceTaskGuideContext.Provider value={control}>
            {children}
            {canRunTour && tourOpen && steps.length > 0 ? (
                <WorkspaceTaskGuideTourOverlay
                    idPrefix={idPrefix}
                    steps={steps}
                    stepIndex={stepIndex}
                    onStepIndexChange={setStepIndex}
                    onClose={closeTour}
                    onDisable={() => setEnabled(false)}
                />
            ) : null}
        </WorkspaceTaskGuideContext.Provider>
    )
}

function WorkspaceTaskGuideTourOverlay({
    idPrefix,
    steps,
    stepIndex,
    onStepIndexChange,
    onClose,
    onDisable,
}: {
    idPrefix: string
    steps: readonly TaskGuideStep[]
    stepIndex: number
    onStepIndexChange: (next: number) => void
    onClose: () => void
    onDisable: () => void
}) {
    const safeIndex = Math.min(stepIndex, steps.length - 1)
    const currentStep = steps[safeIndex]
    const cardRef = useRef<HTMLDivElement | null>(null)
    const [spotlightRect, setSpotlightRect] = useState<SpotlightRect | null>(
        null,
    )
    const [cardSize, setCardSize] = useState<{
        width: number
        height: number
    }>({ width: 320, height: 220 })

    useEffect(() => {
        if (!currentStep) return
        const target = currentStep.target
        if (!document.contains(target)) {
            onClose()
            return
        }
        const reduced = window.matchMedia(
            "(prefers-reduced-motion: reduce)",
        ).matches
        target.scrollIntoView({
            behavior: reduced ? "instant" : "smooth",
            block: "nearest",
            inline: "nearest",
        })
    }, [currentStep, onClose])

    useIsomorphicLayoutEffect(() => {
        if (!currentStep) return
        const update = () => {
            if (!document.contains(currentStep.target)) return
            setSpotlightRect(measureSpotlightRect(currentStep.target))
            if (cardRef.current) {
                const box = cardRef.current.getBoundingClientRect()
                if (box.width > 0 && box.height > 0) {
                    setCardSize({ width: box.width, height: box.height })
                }
            }
        }

        update()
        const raf = window.requestAnimationFrame(update)
        window.addEventListener("resize", update)
        window.addEventListener("scroll", update, true)

        const ro =
            typeof ResizeObserver !== "undefined"
                ? new ResizeObserver(update)
                : null
        ro?.observe(currentStep.target)

        return () => {
            window.cancelAnimationFrame(raf)
            window.removeEventListener("resize", update)
            window.removeEventListener("scroll", update, true)
            ro?.disconnect()
        }
    }, [currentStep, safeIndex])

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                event.preventDefault()
                event.stopPropagation()
                onClose()
                return
            }
            if (event.key === "ArrowLeft") {
                if (safeIndex > 0) {
                    event.preventDefault()
                    onStepIndexChange(safeIndex - 1)
                }
                return
            }
            if (event.key === "ArrowRight") {
                event.preventDefault()
                if (safeIndex + 1 < steps.length) {
                    onStepIndexChange(safeIndex + 1)
                } else {
                    onClose()
                }
            }
        }
        window.addEventListener("keydown", onKeyDown, true)
        return () => window.removeEventListener("keydown", onKeyDown, true)
    }, [onClose, onStepIndexChange, safeIndex, steps.length])

    if (typeof document === "undefined" || !currentStep || !spotlightRect) {
        return null
    }

    const popoverPosition = computePopoverPosition(
        spotlightRect,
        cardSize.width,
        cardSize.height,
    )
    const isFirst = safeIndex === 0
    const isLast = safeIndex === steps.length - 1

    return createPortal(
        <div data-slot="task-guide-overlay-root" className="fixed inset-0 z-50">
            {/* 全屏防误触护罩：点击空白遮罩收起并记录已读 */}
            <div
                aria-hidden="true"
                className="fixed inset-0 bg-transparent"
                onClick={onClose}
            />

            {/* 聚光灯镂空高亮框 */}
            <div
                aria-hidden="true"
                data-slot="task-guide-spotlight-cutout"
                className="pointer-events-none fixed"
                style={{
                    top: spotlightRect.top,
                    left: spotlightRect.left,
                    width: spotlightRect.width,
                    height: spotlightRect.height,
                }}
            >
                {currentStep.clickHint ? (
                    <span
                        data-slot="task-guide-click-pointer"
                        className="absolute -right-2 -bottom-2 flex size-7 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md"
                    >
                        <MousePointerClickIcon
                            className="size-4"
                            aria-hidden="true"
                        />
                    </span>
                ) : null}
            </div>

            {/* 引导步骤气泡卡片 */}
            <div
                ref={cardRef}
                role="dialog"
                aria-modal="true"
                aria-labelledby={`${idPrefix}-guide-tour-title`}
                aria-describedby={`${idPrefix}-guide-tour-desc`}
                data-slot="task-guide-tour"
                className="fixed z-50 flex w-80 max-w-[calc(100vw-24px)] flex-col gap-3 rounded-lg border border-border bg-popover p-4 text-body-compact text-popover-foreground shadow-lg outline-none"
                style={{
                    top: popoverPosition.top,
                    left: popoverPosition.left,
                }}
            >
                <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                        <span className="num inline-flex items-center rounded-sm bg-info-soft px-1.5 py-0.5 text-tiny font-medium text-info-soft-foreground">
                            {safeIndex + 1} / {steps.length}
                        </span>
                        <div
                            aria-hidden="true"
                            className="flex items-center gap-1"
                        >
                            {steps.map((step, index) => (
                                <span
                                    key={step.id}
                                    className={cn(
                                        "size-1.5 rounded-full transition-colors",
                                        index === safeIndex
                                            ? "bg-primary"
                                            : "bg-border",
                                    )}
                                />
                            ))}
                        </div>
                    </div>
                    <Button
                        id={`${idPrefix}-guide-tour-close`}
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        aria-label="关闭操作引导"
                        onClick={onClose}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>

                <div className="space-y-1">
                    <h3
                        id={`${idPrefix}-guide-tour-title`}
                        className="text-section-title font-semibold tracking-tight text-foreground"
                    >
                        {currentStep.title}
                    </h3>
                    <p
                        id={`${idPrefix}-guide-tour-desc`}
                        className="text-xs text-muted-foreground"
                    >
                        {currentStep.description}
                    </p>
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-border/60 pt-2.5">
                    <Button
                        id={`${idPrefix}-guide-tour-disable`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        className="px-1.5 text-xs text-muted-foreground hover:text-foreground"
                        onClick={onDisable}
                    >
                        不再自动提示
                    </Button>
                    <div className="flex items-center gap-1.5">
                        {!isFirst ? (
                            <Button
                                id={`${idPrefix}-guide-tour-prev`}
                                type="button"
                                variant="outline"
                                size="xs"
                                onClick={() => onStepIndexChange(safeIndex - 1)}
                            >
                                <ChevronLeftIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                                上一步
                            </Button>
                        ) : null}
                        <Button
                            id={`${idPrefix}-guide-tour-next`}
                            type="button"
                            variant="default"
                            size="xs"
                            onClick={() => {
                                if (isLast) {
                                    onClose()
                                } else {
                                    onStepIndexChange(safeIndex + 1)
                                }
                            }}
                        >
                            {isLast ? "知道了" : "下一步"}
                            {!isLast ? (
                                <ChevronRightIcon
                                    data-icon="inline-end"
                                    aria-hidden="true"
                                />
                            ) : null}
                        </Button>
                    </div>
                </div>
            </div>
        </div>,
        document.body,
    )
}

/**
 * 页头操作引导控制入口：支持随时重播当前任务页的分步指引，并按用户偏好开关脉冲提示。
 */
export function WorkspaceTaskGuideButton({
    className,
}: {
    className?: string
}) {
    const guide = useWorkspaceTaskGuide()
    const [popoverOpen, setPopoverOpen] = useState(false)

    if (!guide || !guide.canRunTour) return null

    const triggerId = `${guide.idPrefix}-guide-trigger`
    const replayId = `${guide.idPrefix}-guide-replay`
    const enabledCheckboxId = `${guide.idPrefix}-guide-enabled`

    return (
        <span className={cn("inline-flex shrink-0", className)}>
            <Popover open={popoverOpen} onOpenChange={setPopoverOpen}>
                <PopoverTrigger
                    id={triggerId}
                    render={
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label="操作引导"
                            title="操作引导"
                        />
                    }
                >
                    <CompassIcon aria-hidden="true" />
                </PopoverTrigger>
                <PopoverContent
                    align="end"
                    className="w-72"
                    aria-label="任务页操作引导设置"
                >
                    <PopoverHeader>
                        <PopoverTitle>操作引导</PopoverTitle>
                        <PopoverDescription>
                            分步指引当前页的关键核对区、对照栏与底栏提交流程。
                        </PopoverDescription>
                    </PopoverHeader>

                    <Button
                        id={replayId}
                        type="button"
                        variant="default"
                        size="sm"
                        className="w-full"
                        onClick={() => {
                            setPopoverOpen(false)
                            window.requestAnimationFrame(() => {
                                guide.startTour()
                            })
                        }}
                    >
                        <CompassIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        开始本页操作引导
                    </Button>

                    <label
                        htmlFor={enabledCheckboxId}
                        className="flex cursor-pointer items-center gap-2 border-t border-border/60 pt-3 text-xs text-muted-foreground select-none hover:text-foreground"
                    >
                        <NativeCheckbox
                            id={enabledCheckboxId}
                            checked={guide.enabled}
                            onCheckedChange={(checked) =>
                                guide.setEnabled(checked === true)
                            }
                        />
                        <span>启用操作引导与点击脉冲</span>
                    </label>
                </PopoverContent>
            </Popover>
        </span>
    )
}

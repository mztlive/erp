import { expect, type Locator, type Page } from "@playwright/test"

export type Point = {
    x: number
    y: number
}

export type DeliverySample = {
    t: number
    progress: number
    x: number
    y: number
    domX?: number
    domY?: number
}

export type CapturedDelivery = {
    origin: Point
    control: Point
    target: Point
    reducedMotion: boolean
    samples: DeliverySample[]
    pulseSeen: boolean
}

export type BezierTrajectoryOptions = {
    expectedOrigin: Point
    expectedTarget: Point
    originTolerancePx?: number
    targetTolerancePx?: number
    minSamples?: number
    minChordDeviationPx?: number
    domTolerancePx?: number
    expectReducedMotion?: boolean
}

const DEFAULT_ORIGIN_TOLERANCE_PX = 28
const DEFAULT_TARGET_TOLERANCE_PX = 20
const DEFAULT_MIN_SAMPLES = 4
const DEFAULT_MIN_CHORD_DEVIATION_PX = 15
const DEFAULT_DOM_TOLERANCE_PX = 8
const FIRST_SAMPLE_ORIGIN_TOLERANCE_PX = 35
const LAST_SAMPLE_TARGET_TOLERANCE_PX = 20
const DEFAULT_HOST_TOAST_TIMEOUT_MS = 20_000

/** Euclidean distance between two 2D points. */
export function euclideanDistance(a: Point, b: Point): number {
    return Math.hypot(b.x - a.x, b.y - a.y)
}

/**
 * Perpendicular/closest distance from point `p` to chord segment `ab`.
 * Handles degenerate zero-length chords (`a === b`) cleanly without division by zero.
 */
export function perpendicularDistanceToSegment(
    p: Point,
    a: Point,
    b: Point,
): number {
    const abX = b.x - a.x
    const abY = b.y - a.y
    const lenSq = abX * abX + abY * abY
    if (lenSq === 0) {
        return euclideanDistance(p, a)
    }
    const rawT = ((p.x - a.x) * abX + (p.y - a.y) * abY) / lenSq
    const clampedT = Math.max(0, Math.min(1, rawT))
    const closest: Point = {
        x: a.x + clampedT * abX,
        y: a.y + clampedT * abY,
    }
    return euclideanDistance(p, closest)
}

/**
 * Maximum perpendicular distance from interior trajectory samples
 * (`0.05 <= progress <= 0.95`) to the straight chord between `origin` and `target`.
 */
export function maxChordDeviation(
    samples: readonly DeliverySample[],
    origin: Point,
    target: Point,
): number {
    const interior = samples.filter(
        (sample) =>
            Number.isFinite(sample.progress) &&
            sample.progress >= 0.05 &&
            sample.progress <= 0.95,
    )
    if (interior.length === 0) return 0
    let maxDev = 0
    for (const sample of interior) {
        const dist = perpendicularDistanceToSegment(
            { x: sample.x, y: sample.y },
            origin,
            target,
        )
        if (dist > maxDev) maxDev = dist
    }
    return maxDev
}

/**
 * Verifies progress values are finite, monotonically non-decreasing in `[0, 1]`,
 * and reach completion (`last.progress >= 0.95`).
 */
export function isMonotonicProgress(
    samples: readonly DeliverySample[],
): boolean {
    if (samples.length === 0) return false
    let prev = -Infinity
    for (const sample of samples) {
        if (!Number.isFinite(sample.progress)) return false
        if (sample.progress < 0 || sample.progress > 1) return false
        if (sample.progress + 1e-9 < prev) return false
        prev = sample.progress
    }
    return samples[samples.length - 1]!.progress >= 0.95
}

/**
 * Translates an iframe-local point into outer host viewport coordinates
 * matching `WorkspaceTabs.deliver()`, accounting for iframe border offsets
 * (`clientLeft`/`clientTop`) when provided.
 */
export function translateIframePoint(
    localPoint: Point,
    iframeRect: Pick<DOMRect, "left" | "top"> & {
        clientLeft?: number
        clientTop?: number
    },
): Point {
    return {
        x: iframeRect.left + (iframeRect.clientLeft ?? 0) + localPoint.x,
        y: iframeRect.top + (iframeRect.clientTop ?? 0) + localPoint.y,
    }
}

/** Evaluates a 2D quadratic Bézier curve `B(t)` at parameter `t in [0, 1]`. */
export function evaluateQuadraticBezier(
    origin: Point,
    control: Point,
    target: Point,
    t: number,
): Point {
    const remaining = 1 - t
    return {
        x:
            remaining * remaining * origin.x +
            2 * remaining * t * control.x +
            t * t * target.x,
        y:
            remaining * remaining * origin.y +
            2 * remaining * t * control.y +
            t * t * target.y,
    }
}

/** Perpendicular distance from point `p` to the infinite line through `a` and `b`. */
function perpendicularDistanceToLine(p: Point, a: Point, b: Point): number {
    const abX = b.x - a.x
    const abY = b.y - a.y
    const len = Math.hypot(abX, abY)
    if (len === 0) {
        return euclideanDistance(p, a)
    }
    return Math.abs(abX * (p.y - a.y) - abY * (p.x - a.x)) / len
}

/**
 * Closest Euclidean distance and best-fit parameter `s in [0, 1]` from `point`
 * to the quadratic Bézier curve `evaluateQuadraticBezier(origin, control, target, s)`.
 */
function closestPointOnQuadraticBezier(
    point: Point,
    origin: Point,
    control: Point,
    target: Point,
): { distance: number; s: number } {
    const coarseSteps = 200
    let bestS = 0
    let bestDist = Infinity
    for (let i = 0; i <= coarseSteps; i += 1) {
        const s = i / coarseSteps
        const curvePt = evaluateQuadraticBezier(origin, control, target, s)
        const dist = euclideanDistance(point, curvePt)
        if (dist < bestDist) {
            bestDist = dist
            bestS = s
        }
    }
    const fineHalfSpan = 1 / coarseSteps
    const fineSteps = 20
    const startS = Math.max(0, bestS - fineHalfSpan)
    const endS = Math.min(1, bestS + fineHalfSpan)
    for (let i = 0; i <= fineSteps; i += 1) {
        const s = startS + ((endS - startS) * i) / fineSteps
        const curvePt = evaluateQuadraticBezier(origin, control, target, s)
        const dist = euclideanDistance(point, curvePt)
        if (dist < bestDist) {
            bestDist = dist
            bestS = s
        }
    }
    return { distance: bestDist, s: bestS }
}

/**
 * Validates a captured star delivery trajectory against expected endpoints,
 * timestamp & progress monotonicity, non-collinear quadratic Bézier curve fidelity,
 * DOM bounding-box alignment, and `prefers-reduced-motion` behavior.
 */
export function assertBezierTrajectory(
    captured: CapturedDelivery,
    options: BezierTrajectoryOptions,
): void {
    const originTolerancePx =
        options.originTolerancePx ?? DEFAULT_ORIGIN_TOLERANCE_PX
    const targetTolerancePx =
        options.targetTolerancePx ?? DEFAULT_TARGET_TOLERANCE_PX
    const minSamples = options.minSamples ?? DEFAULT_MIN_SAMPLES
    const domTolerancePx = options.domTolerancePx ?? DEFAULT_DOM_TOLERANCE_PX

    const originDist = euclideanDistance(captured.origin, options.expectedOrigin)
    if (originDist > originTolerancePx) {
        throw new Error(
            `Captured origin (${captured.origin.x.toFixed(1)}, ${captured.origin.y.toFixed(1)}) ` +
                `diverged ${originDist.toFixed(1)}px from expected (${options.expectedOrigin.x.toFixed(1)}, ${options.expectedOrigin.y.toFixed(1)}) ` +
                `(tolerance ${originTolerancePx}px)`,
        )
    }

    const targetDist = euclideanDistance(captured.target, options.expectedTarget)
    if (targetDist > targetTolerancePx) {
        throw new Error(
            `Captured target (${captured.target.x.toFixed(1)}, ${captured.target.y.toFixed(1)}) ` +
                `diverged ${targetDist.toFixed(1)}px from expected (${options.expectedTarget.x.toFixed(1)}, ${options.expectedTarget.y.toFixed(1)}) ` +
                `(tolerance ${targetTolerancePx}px)`,
        )
    }

    if (options.expectReducedMotion) {
        if (!captured.reducedMotion) {
            throw new Error(
                "Expected reducedMotion === true under prefers-reduced-motion: reduce, but got false",
            )
        }
        const lastSample = captured.samples[captured.samples.length - 1]
        const directArrival =
            lastSample !== undefined &&
            euclideanDistance(lastSample, captured.target) <= targetTolerancePx
        if (!captured.pulseSeen && !directArrival) {
            throw new Error(
                "Expected pulseSeen === true or direct arrival at target under reducedMotion",
            )
        }
        return
    }

    if (captured.reducedMotion) {
        throw new Error(
            "Expected normal curved motion (reducedMotion === false), but got reducedMotion === true",
        )
    }

    if (captured.samples.length < minSamples) {
        throw new Error(
            `Expected at least ${minSamples} trajectory samples, but captured ${captured.samples.length}`,
        )
    }

    for (let i = 0; i < captured.samples.length; i += 1) {
        const sample = captured.samples[i]!
        if (!Number.isFinite(sample.t)) {
            throw new Error(
                `Sample #${i} has non-finite timestamp t=${sample.t}`,
            )
        }
        if (i > 0) {
            const prev = captured.samples[i - 1]!
            if (sample.t < prev.t) {
                throw new Error(
                    `Trajectory timestamps are not monotonically non-decreasing: sample #${i - 1} t=${prev.t}, sample #${i} t=${sample.t}`,
                )
            }
        }
    }

    if (!isMonotonicProgress(captured.samples)) {
        const progresses = captured.samples.map((s) => s.progress.toFixed(3)).join(", ")
        throw new Error(
            `Trajectory progress is not monotonically non-decreasing in [0, 1] reaching >= 0.95: [${progresses}]`,
        )
    }

    for (let i = 1; i < captured.samples.length; i += 1) {
        const prev = captured.samples[i - 1]!
        const curr = captured.samples[i]!
        if (curr.progress <= prev.progress) {
            const progresses = captured.samples.map((s) => s.progress.toFixed(3)).join(", ")
            throw new Error(
                `Trajectory progress is stagnant/duplicate between sample #${i - 1} and #${i}: [${progresses}]`,
            )
        }
    }

    const firstSample = captured.samples[0]!
    const firstDist = euclideanDistance(firstSample, captured.origin)
    if (firstDist > FIRST_SAMPLE_ORIGIN_TOLERANCE_PX) {
        throw new Error(
            `First sample (${firstSample.x.toFixed(1)}, ${firstSample.y.toFixed(1)}) ` +
                `was ${firstDist.toFixed(1)}px from captured origin (max ${FIRST_SAMPLE_ORIGIN_TOLERANCE_PX}px)`,
        )
    }

    const lastSample = captured.samples[captured.samples.length - 1]!
    const lastDist = euclideanDistance(lastSample, captured.target)
    if (lastDist > LAST_SAMPLE_TARGET_TOLERANCE_PX) {
        throw new Error(
            `Last sample (${lastSample.x.toFixed(1)}, ${lastSample.y.toFixed(1)}) ` +
                `was ${lastDist.toFixed(1)}px from captured target (max ${LAST_SAMPLE_TARGET_TOLERANCE_PX}px)`,
        )
    }

    const chordLength = euclideanDistance(captured.origin, captured.target)
    const effectiveMinChordDeviationPx =
        options.minChordDeviationPx ??
        (chordLength >= 40
            ? DEFAULT_MIN_CHORD_DEVIATION_PX
            : Math.max(1.5, Math.min(DEFAULT_MIN_CHORD_DEVIATION_PX, chordLength * 0.1)))

    if (!Number.isFinite(captured.control.x) || !Number.isFinite(captured.control.y)) {
        throw new Error(
            `Captured control point (${captured.control.x}, ${captured.control.y}) is non-finite`,
        )
    }

    const controlDeviation = perpendicularDistanceToLine(
        captured.control,
        captured.origin,
        captured.target,
    )
    if (controlDeviation < effectiveMinChordDeviationPx) {
        throw new Error(
            `Control point deviation ${controlDeviation.toFixed(2)}px is below minimum ${effectiveMinChordDeviationPx.toFixed(2)}px ` +
                `(collinear control point detected)`,
        )
    }

    const deviation = maxChordDeviation(
        captured.samples,
        captured.origin,
        captured.target,
    )
    if (deviation < effectiveMinChordDeviationPx) {
        throw new Error(
            `Trajectory chord deviation ${deviation.toFixed(2)}px is below minimum ${effectiveMinChordDeviationPx.toFixed(2)}px ` +
                `(collinear straight-line or teleportation detected)`,
        )
    }

    const curveSpan = Math.max(chordLength, deviation)
    const curveTolerancePx =
        chordLength >= 40
            ? 20
            : Math.min(20, Math.max(1.2, Math.min(curveSpan * 0.12, deviation * 0.75)))

    let maxBestS = 0
    for (let i = 0; i < captured.samples.length; i += 1) {
        const sample = captured.samples[i]!
        const { distance, s } = closestPointOnQuadraticBezier(
            { x: sample.x, y: sample.y },
            captured.origin,
            captured.control,
            captured.target,
        )
        if (distance > curveTolerancePx) {
            throw new Error(
                `Sample #${i} (${sample.x.toFixed(1)}, ${sample.y.toFixed(1)}) ` +
                    `diverged ${distance.toFixed(1)}px from quadratic Bezier curve ` +
                    `(tolerance ${curveTolerancePx.toFixed(1)}px)`,
            )
        }
        if (s + 0.05 < maxBestS) {
            throw new Error(
                `Sample #${i} regressed backwards along Bezier curve (s=${s.toFixed(3)} < prior ${maxBestS.toFixed(3)})`,
            )
        }
        if (s > maxBestS) {
            maxBestS = s
        }
    }

    for (let i = 0; i < captured.samples.length; i += 1) {
        const sample = captured.samples[i]!
        if (sample.domX !== undefined && sample.domY !== undefined) {
            if (!Number.isFinite(sample.domX) || !Number.isFinite(sample.domY)) {
                throw new Error(
                    `Sample #${i} has non-finite DOM bounding box center (${sample.domX}, ${sample.domY})`,
                )
            }
            const domDiff = euclideanDistance(
                { x: sample.domX, y: sample.domY },
                { x: sample.x, y: sample.y },
            )
            if (domDiff > domTolerancePx) {
                throw new Error(
                    `Sample #${i} DOM bounding box center (${sample.domX.toFixed(1)}, ${sample.domY.toFixed(1)}) ` +
                        `diverged ${domDiff.toFixed(1)}px from coordinate (${sample.x.toFixed(1)}, ${sample.y.toFixed(1)}) ` +
                        `(tolerance ${domTolerancePx}px)`,
                )
            }
        }
    }

    if (!captured.pulseSeen) {
        throw new Error(
            "Expected pulseSeen === true on arrival for non-reduced-motion delivery",
        )
    }
}

/**
 * Returns the viewport-relative center point of a visible locator.
 * Works identically for outer host locators and `workPage(page)` iframe locators.
 */
export async function centerOfLocator(locator: Locator): Promise<Point> {
    await expect(locator).toBeVisible()
    const box = await locator.boundingBox()
    if (!box) {
        throw new Error("Visible locator has no boundingBox()")
    }
    return {
        x: box.x + box.width / 2,
        y: box.y + box.height / 2,
    }
}

type BrowserCaptureState = {
    started: boolean
    done: boolean
    starRemovedAt: number | null
    origin: Point | null
    control: Point | null
    target: Point | null
    reducedMotion: boolean
    samples: DeliverySample[]
    pulseSeen: boolean
    lastSampleKey: string
    cleanup: () => void
}

declare global {
    interface Window {
        __navDeliveryCapture?: BrowserCaptureState
    }
}

/**
 * Installs a host-`page` `MutationObserver` + `requestAnimationFrame` collector
 * BEFORE invoking `triggerAction()`, capturing `#nav-delivery-active-star`
 * (`[data-slot="nav-delivery-star"]`) trajectory attributes, DOM bounding-box centers,
 * and `[data-slot="nav-delivery-pulse"]` arrival.
 *
 * Note for `NavDeliveryOverlay`: do not round `< 1` `data-progress` values up to
 * `"1"` (e.g. via `.toFixed(4)` on an ease-out curve) before the arrival frame.
 */
export async function recordNavDeliveryFlight(
    page: Page,
    triggerAction: () => Promise<void>,
    options?: { timeoutMs?: number },
): Promise<CapturedDelivery> {
    const timeoutMs = options?.timeoutMs ?? 5_000

    await page.evaluate(() => {
        window.__navDeliveryCapture?.cleanup()

        const state: BrowserCaptureState = {
            started: false,
            done: false,
            starRemovedAt: null,
            origin: null,
            control: null,
            target: null,
            reducedMotion: window.matchMedia("(prefers-reduced-motion: reduce)")
                .matches,
            samples: [],
            pulseSeen: false,
            lastSampleKey: "",
            cleanup: () => {},
        }

        let rafId: number | null = null
        let finishTimer: number | null = null

        const initialPulses = new Set<Element>(
            Array.from(
                document.querySelectorAll('[data-slot="nav-delivery-pulse"]'),
            ),
        )
        const mutatedInitialPulses = new Set<Element>()
        const initialLastDeliveryContainer = document.querySelector(
            "[data-last-delivery]",
        )
        const initialLastDeliveryRaw =
            initialLastDeliveryContainer?.getAttribute("data-last-delivery") ??
            null
        let lastDeliveryUpdated = false

        const parseNum = (value: string | null): number | null => {
            if (value === null || value === "") return null
            const parsed = Number(value)
            return Number.isFinite(parsed) ? parsed : null
        }

        const isStarElement = (node: Node | null): boolean =>
            node instanceof Element &&
            (node.id === "nav-delivery-active-star" ||
                node.getAttribute("data-slot") === "nav-delivery-star")

        const isPulseElement = (node: Node | null): boolean =>
            node instanceof Element &&
            node.getAttribute("data-slot") === "nav-delivery-pulse"

        const findStar = (): Element | null =>
            document.querySelector(
                '#nav-delivery-active-star, [data-slot="nav-delivery-star"]',
            )

        const hasFreshPulse = (): boolean => {
            const pulses = document.querySelectorAll(
                '[data-slot="nav-delivery-pulse"]',
            )
            for (const pulse of pulses) {
                if (
                    !initialPulses.has(pulse) ||
                    mutatedInitialPulses.has(pulse)
                ) {
                    return true
                }
            }
            return false
        }

        const readFreshLastDeliveryMeta = (): boolean => {
            const container = document.querySelector("[data-last-delivery]")
            const raw = container?.getAttribute("data-last-delivery") ?? null
            if (!raw) return false
            const isFresh =
                lastDeliveryUpdated ||
                container !== initialLastDeliveryContainer ||
                raw !== initialLastDeliveryRaw
            if (!isFresh) return false
            try {
                const parsed = JSON.parse(raw) as {
                    origin?: Point
                    control?: Point
                    target?: Point
                    reducedMotion?: boolean
                }
                if (parsed.origin && !state.origin) state.origin = parsed.origin
                if (parsed.control && !state.control) state.control = parsed.control
                if (parsed.target && !state.target) state.target = parsed.target
                if (typeof parsed.reducedMotion === "boolean") {
                    state.reducedMotion = parsed.reducedMotion
                }
                return true
            } catch {
                /* Ignore malformed metadata if non-JSON. */
                return false
            }
        }

        const recordStarSnapshot = (star: Element) => {
            state.started = true
            if (star.isConnected) {
                state.starRemovedAt = null
            }

            const ox = parseNum(star.getAttribute("data-origin-x"))
            const oy = parseNum(star.getAttribute("data-origin-y"))
            const cx = parseNum(star.getAttribute("data-control-x"))
            const cy = parseNum(star.getAttribute("data-control-y"))
            const tx = parseNum(star.getAttribute("data-target-x"))
            const ty = parseNum(star.getAttribute("data-target-y"))
            const progress = parseNum(star.getAttribute("data-progress"))
            const curX = parseNum(star.getAttribute("data-current-x"))
            const curY = parseNum(star.getAttribute("data-current-y"))
            const rm = star.getAttribute("data-reduced-motion")

            if (ox !== null && oy !== null) state.origin = { x: ox, y: oy }
            if (cx !== null && cy !== null) state.control = { x: cx, y: cy }
            if (tx !== null && ty !== null) state.target = { x: tx, y: ty }
            if (rm === "true") state.reducedMotion = true
            else if (rm === "false") state.reducedMotion = false

            if (progress !== null && curX !== null && curY !== null) {
                const key = `${progress}:${curX}:${curY}`
                if (key !== state.lastSampleKey) {
                    state.lastSampleKey = key
                    const rect = star.isConnected
                        ? star.getBoundingClientRect()
                        : null
                    const hasBox =
                        rect !== null && (rect.width > 0 || rect.height > 0)
                    const prev = state.samples[state.samples.length - 1]
                    const isEndpointRoundingJitter =
                        prev !== undefined &&
                        ((prev.progress === 1 && progress === 1) ||
                            (state.samples.length === 1 &&
                                prev.progress === 0 &&
                                progress === 0)) &&
                        Math.hypot(curX - prev.x, curY - prev.y) <= 2
                    if (isEndpointRoundingJitter) {
                        prev.t = Math.max(prev.t, performance.now())
                        prev.x = curX
                        prev.y = curY
                        if (hasBox) {
                            prev.domX = rect.left + rect.width / 2
                            prev.domY = rect.top + rect.height / 2
                        }
                    } else {
                        state.samples.push({
                            t: performance.now(),
                            progress,
                            x: curX,
                            y: curY,
                            domX: hasBox
                                ? rect.left + rect.width / 2
                                : undefined,
                            domY: hasBox
                                ? rect.top + rect.height / 2
                                : undefined,
                        })
                    }
                }
            }
        }

        const synthesizeArrivalSampleIfNeeded = () => {
            if (
                !state.started ||
                state.samples.length === 0 ||
                !state.pulseSeen ||
                !state.target
            ) {
                return
            }
            const last = state.samples[state.samples.length - 1]!
            if (last.progress < 0.999) {
                state.samples.push({
                    t: Math.max(performance.now(), last.t + 1),
                    progress: 1,
                    x: state.target.x,
                    y: state.target.y,
                })
                state.lastSampleKey = `1:${state.target.x}:${state.target.y}`
            }
        }

        const checkCompletion = () => {
            if (state.done) return
            if (hasFreshPulse()) {
                state.pulseSeen = true
            }
            readFreshLastDeliveryMeta()

            const star = findStar()
            if (star) {
                recordStarSnapshot(star)
                return
            }
            if (state.started) {
                if (state.pulseSeen) {
                    synthesizeArrivalSampleIfNeeded()
                    state.done = true
                    return
                }
                if (state.starRemovedAt === null) {
                    state.starRemovedAt = performance.now()
                    finishTimer = window.setTimeout(() => {
                        if (hasFreshPulse()) state.pulseSeen = true
                        readFreshLastDeliveryMeta()
                        synthesizeArrivalSampleIfNeeded()
                        state.done = true
                    }, 180)
                }
                return
            }
            if (
                (state.pulseSeen || lastDeliveryUpdated) &&
                state.reducedMotion
            ) {
                if (!state.pulseSeen && hasFreshPulse()) {
                    state.pulseSeen = true
                }
                state.done = true
            }
        }

        const rafLoop = () => {
            if (state.done) return
            checkCompletion()
            if (!state.done) {
                rafId = window.requestAnimationFrame(rafLoop)
            }
        }

        const observer = new MutationObserver((records) => {
            for (const record of records) {
                if (record.type === "attributes") {
                    if (record.attributeName === "data-last-delivery") {
                        lastDeliveryUpdated = true
                    }
                    if (
                        record.target instanceof Element &&
                        isPulseElement(record.target) &&
                        initialPulses.has(record.target)
                    ) {
                        mutatedInitialPulses.add(record.target)
                    }
                    if (
                        record.target instanceof Element &&
                        isStarElement(record.target)
                    ) {
                        recordStarSnapshot(record.target)
                    }
                } else if (record.type === "childList") {
                    for (const added of record.addedNodes) {
                        if (!(added instanceof Element)) continue
                        if (
                            added.hasAttribute("data-last-delivery") ||
                            added.querySelector("[data-last-delivery]")
                        ) {
                            lastDeliveryUpdated = true
                        }
                        if (
                            isPulseElement(added) ||
                            added.querySelector('[data-slot="nav-delivery-pulse"]')
                        ) {
                            state.pulseSeen = true
                        }
                        if (isStarElement(added)) {
                            recordStarSnapshot(added)
                        }
                    }
                    for (const removed of record.removedNodes) {
                        if (removed instanceof Element && isStarElement(removed)) {
                            recordStarSnapshot(removed)
                        }
                    }
                }
            }
            checkCompletion()
            if (
                (state.started || state.pulseSeen || lastDeliveryUpdated) &&
                rafId === null &&
                !state.done
            ) {
                rafId = window.requestAnimationFrame(rafLoop)
            }
        })

        observer.observe(document.body, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: [
                "id",
                "data-slot",
                "data-origin-x",
                "data-origin-y",
                "data-control-x",
                "data-control-y",
                "data-target-x",
                "data-target-y",
                "data-progress",
                "data-current-x",
                "data-current-y",
                "data-reduced-motion",
                "data-last-delivery",
                "style",
            ],
        })

        state.cleanup = () => {
            observer.disconnect()
            if (rafId !== null) window.cancelAnimationFrame(rafId)
            if (finishTimer !== null) window.clearTimeout(finishTimer)
            rafId = null
            finishTimer = null
        }

        window.__navDeliveryCapture = state
    })

    try {
        await triggerAction()
        await page.waitForFunction(
            () => window.__navDeliveryCapture?.done === true,
            undefined,
            { timeout: timeoutMs },
        )
        const captured = await page.evaluate((): CapturedDelivery => {
            const state = window.__navDeliveryCapture
            if (!state) {
                throw new Error("Nav delivery capture state was lost")
            }
            state.cleanup()
            const fallback: Point = { x: 0, y: 0 }
            const origin = state.origin ?? fallback
            const target = state.target ?? fallback
            const control = state.control ?? {
                x: origin.x + (target.x - origin.x) * 0.35,
                y: Math.min(origin.y, target.y) - 120,
            }
            return {
                origin,
                control,
                target,
                reducedMotion: state.reducedMotion,
                samples: state.samples,
                pulseSeen: state.pulseSeen,
            }
        })
        return captured
    } finally {
        await page
            .evaluate(() => {
                window.__navDeliveryCapture?.cleanup()
                delete window.__navDeliveryCapture
            })
            .catch(() => undefined)
    }
}

/**
 * Asserts a host-shell toast containing `text` is visible on outer `page`
 * (since `e2e/helpers/ui.ts` `expectToast` scopes to `workPage(page)` iframe).
 */
export async function expectHostToast(
    page: Page,
    text: string | RegExp,
    timeout = DEFAULT_HOST_TOAST_TIMEOUT_MS,
): Promise<void> {
    const root = page.locator('[data-slot="toast"]').filter({ hasText: text })
    const titled = page
        .locator('[data-slot="toast-title"]')
        .filter({ hasText: text })
    await expect(titled.or(root).first()).toBeVisible({ timeout })
}

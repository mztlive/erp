"use client"

import {
    useCallback,
    useEffect,
    useImperativeHandle,
    useRef,
    useState,
    type ReactNode,
    type Ref,
} from "react"
import { cn } from "@/lib/utils"

export type PackingVirtualListHandle = {
    scrollToIndex: (index: number) => void
}

const VIRTUAL_THRESHOLD = 40
const OVERSCAN = 8

/**
 * 零外部依赖轻量虚拟列表：
 * - <= 40 项直接全量渲染，保证自适应行高和极简 DOM；
 * - > 40 项仅渲染可视窗口及上下缓冲区，支持程序化滚动定位。
 */
export function PackingVirtualList<T>({
    items,
    estimateRowHeight = 76,
    getKey,
    renderRow,
    className,
    ref,
}: {
    items: readonly T[]
    estimateRowHeight?: number
    getKey: (item: T) => string
    renderRow: (item: T, index: number) => ReactNode
    className?: string
    ref?: Ref<PackingVirtualListHandle>
}) {
    const containerRef = useRef<HTMLDivElement>(null)
    const [scrollTop, setScrollTop] = useState(0)
    const [viewportHeight, setViewportHeight] = useState(520)

    const virtualized = items.length > VIRTUAL_THRESHOLD

    useEffect(() => {
        const el = containerRef.current
        if (!el || !virtualized) return
        const sync = () => {
            setViewportHeight(el.clientHeight || 520)
        }
        sync()
        const observer =
            typeof ResizeObserver !== "undefined"
                ? new ResizeObserver(sync)
                : null
        observer?.observe(el)
        return () => observer?.disconnect()
    }, [virtualized])

    useImperativeHandle(
        ref,
        () => ({
            scrollToIndex(index: number) {
                const el = containerRef.current
                if (!el || index < 0) return
                if (!virtualized) {
                    const child = el.children[index] as HTMLElement | undefined
                    child?.scrollIntoView({
                        block: "center",
                        behavior: "smooth",
                    })
                    return
                }
                const targetTop = Math.max(
                    0,
                    index * estimateRowHeight - viewportHeight / 3,
                )
                el.scrollTo({ top: targetTop, behavior: "smooth" })
                setScrollTop(targetTop)
            },
        }),
        [estimateRowHeight, viewportHeight, virtualized],
    )

    const handleScroll = useCallback(() => {
        const el = containerRef.current
        if (!el) return
        setScrollTop(el.scrollTop)
    }, [])

    if (!virtualized) {
        return (
            <div
                ref={containerRef}
                className={cn(
                    "min-h-0 flex-1 divide-y divide-border/60 overflow-y-auto overscroll-contain",
                    className,
                )}
            >
                {items.map((item, index) => (
                    <div key={getKey(item)}>{renderRow(item, index)}</div>
                ))}
            </div>
        )
    }

    const totalHeight = items.length * estimateRowHeight
    const startIndex = Math.max(
        0,
        Math.floor(scrollTop / estimateRowHeight) - OVERSCAN,
    )
    const visibleCount =
        Math.ceil(viewportHeight / estimateRowHeight) + OVERSCAN * 2
    const endIndex = Math.min(items.length, startIndex + visibleCount)
    const offsetTop = startIndex * estimateRowHeight

    return (
        <div
            ref={containerRef}
            onScroll={handleScroll}
            className={cn(
                "relative min-h-0 flex-1 overflow-y-auto overscroll-contain",
                className,
            )}
        >
            <div
                className="relative w-full"
                style={{ height: `${totalHeight}px` }}
            >
                <div
                    className="divide-y divide-border/60"
                    style={{ transform: `translateY(${offsetTop}px)` }}
                >
                    {items.slice(startIndex, endIndex).map((item, offset) => {
                        const index = startIndex + offset
                        return (
                            <div
                                key={getKey(item)}
                                style={{ minHeight: `${estimateRowHeight}px` }}
                            >
                                {renderRow(item, index)}
                            </div>
                        )
                    })}
                </div>
            </div>
        </div>
    )
}

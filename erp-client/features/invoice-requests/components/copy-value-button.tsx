"use client"

import { useEffect, useState } from "react"
import { CheckIcon, CopyIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { toast } from "@/components/ui/toast"
import { cn } from "@/lib/utils"

/** 单据字段行内一键复制按钮：点击后展示短时对勾反馈，并可选触发轻量提示。 */
export function CopyValueButton({
    id,
    label,
    value,
    notify = false,
    className,
}: {
    id: string
    label: string
    value: string
    notify?: boolean
    className?: string
}) {
    const [copied, setCopied] = useState(false)

    useEffect(() => {
        if (!copied) return
        const timer = window.setTimeout(() => setCopied(false), 1500)
        return () => window.clearTimeout(timer)
    }, [copied])

    const trimmed = value.trim()
    if (!trimmed) return null

    return (
        <Button
            id={id}
            type="button"
            variant="ghost"
            size="icon-xs"
            className={cn(
                "size-6 shrink-0 text-muted-foreground hover:bg-muted/80 hover:text-foreground",
                className,
            )}
            aria-label={copied ? `已复制${label}` : `复制${label}`}
            title={copied ? "已复制" : `复制${label}`}
            onClick={() => {
                if (typeof navigator === "undefined" || !navigator.clipboard) {
                    if (notify) {
                        toast.add({
                            title: `复制失败，请选中${label}手动复制`,
                            type: "error",
                        })
                    }
                    return
                }
                void navigator.clipboard.writeText(trimmed).then(
                    () => {
                        setCopied(true)
                        if (notify) {
                            toast.add({
                                title: `已复制${label}`,
                                type: "success",
                            })
                        }
                    },
                    () => {
                        setCopied(false)
                        if (notify) {
                            toast.add({
                                title: `复制失败，请选中${label}手动复制`,
                                type: "error",
                            })
                        }
                    },
                )
            }}
        >
            {copied ? (
                <CheckIcon
                    className="size-3 text-success-soft-foreground"
                    aria-hidden="true"
                />
            ) : (
                <CopyIcon className="size-3" aria-hidden="true" />
            )}
        </Button>
    )
}

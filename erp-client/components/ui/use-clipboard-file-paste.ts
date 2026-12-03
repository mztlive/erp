"use client"

import { useEffect, useEffectEvent, type RefObject } from "react"

import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"

const openDialogs =
    '[role="dialog"]:not([data-closed]):not([data-slot="toast"]), [role="alertdialog"]:not([data-closed])'

export function useClipboardFilePaste({
    enabled,
    respectWorkspaceFrame,
    inputRef,
    onFiles,
}: {
    enabled: boolean
    respectWorkspaceFrame: boolean
    inputRef: RefObject<HTMLInputElement | null>
    onFiles: (files: FileList) => void
}) {
    const selectFiles = useEffectEvent(onFiles)
    useEffect(() => {
        if (!enabled) return

        const handlePaste = (event: ClipboardEvent) => {
            const input = inputRef.current
            const files = event.clipboardData?.files
            if (
                event.defaultPrevented ||
                !files?.length ||
                !input ||
                input.matches(":disabled") ||
                (respectWorkspaceFrame && !isWorkspaceFrameActive())
            ) {
                return
            }
            const dialogs = document.querySelectorAll(openDialogs)
            if (Array.from(dialogs).some((dialog) => !dialog.contains(input))) {
                return
            }
            event.preventDefault()
            selectFiles(files)
        }
        window.addEventListener("paste", handlePaste)
        return () => window.removeEventListener("paste", handlePaste)
    }, [enabled, inputRef, respectWorkspaceFrame])
}

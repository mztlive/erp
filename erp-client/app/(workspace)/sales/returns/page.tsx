import { Suspense } from "react"
import type { Metadata } from "next"

import { ReturnsWorkbenchPage } from "@/features/sales-returns"

export const metadata: Metadata = {
    title: "售后与异常",
}

export default async function SalesReturnsPage({
    searchParams,
}: {
    searchParams: Promise<{
        tab?: string
        q?: string
    }>
}) {
    const params = await searchParams
    const initialTab = params.tab === "purchase" ? "purchase" : "sales"
    const initialQuery = params.q?.trim() || undefined
    return (
        <Suspense fallback={null}>
            <ReturnsWorkbenchPage
                initialTab={initialTab}
                initialQuery={initialQuery}
            />
        </Suspense>
    )
}

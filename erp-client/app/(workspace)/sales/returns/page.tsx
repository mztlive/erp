import type { Metadata } from "next"

import { ReturnsWorkbench } from "./returns-workbench"

export const metadata: Metadata = {
    title: "售后与异常",
}

export default async function SalesReturnsPage({
    searchParams,
}: {
    searchParams: Promise<{
        tab?: string
    }>
}) {
    const params = await searchParams
    const initialTab = params.tab === "purchase" ? "purchase" : "sales"
    return <ReturnsWorkbench initialTab={initialTab} />
}

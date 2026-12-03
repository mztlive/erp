import type { Metadata } from "next"

import { TestDataPage } from "@/features/test-data/pages/test-data-page"

export const metadata: Metadata = { title: "测试数据管理" }

export default function TestDataRoutePage() {
    return <TestDataPage />
}

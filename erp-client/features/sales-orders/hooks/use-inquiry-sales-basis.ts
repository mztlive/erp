"use client"
import { useQuery } from "@tanstack/react-query"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { fetchInquirySalesBasis } from "../api/inquiry-basis"

export const inquirySalesBasisKey = (id: string, round: number) =>
    [...queryKeyRoots.salesOrders, "inquiry-basis", id, round] as const

export function useInquirySalesBasis(id: string, round: number) {
    return useQuery({
        queryKey: inquirySalesBasisKey(id, round),
        queryFn: () => fetchInquirySalesBasis(id, round),
        enabled: Boolean(id) && round > 0,
        staleTime: 0,
        retry: false,
    })
}

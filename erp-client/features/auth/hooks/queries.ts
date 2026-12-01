"use client"

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"

import {
    changePassword,
    fetchAccountProfile,
    login,
    type ChangePasswordInput,
    type LoginInput,
} from "@/features/auth/api"
import { isAuthenticated } from "@/lib/api/session"

export const accountProfileKeys = {
    all: ["account", "profile"] as const,
    current: () => [...accountProfileKeys.all, "current"] as const,
}

/**
 * 当前登录账号资料（含有效权限）。
 * 侧栏按 permissions 裁剪；登录后全站共用同一缓存。
 */
export function useAccountProfileQuery() {
    return useQuery({
        queryKey: accountProfileKeys.current(),
        queryFn: fetchAccountProfile,
        meta: { feedback: { subject: "账号资料" } },
        enabled: typeof window !== "undefined" && isAuthenticated(),
        staleTime: 30_000,
        refetchOnWindowFocus: "always",
        refetchInterval: 30_000,
    })
}

/**
 * 登录 mutation：成功后调用方可跳转工作台。
 */
export function useLoginMutation() {
    const queryClient = useQueryClient()
    return useMutation({
        mutationFn: (input: LoginInput) => login(input),
        meta: { suppressErrorToast: true },
        onSuccess: () => {
            // 新会话：丢弃可能残留的匿名/旧用户缓存
            queryClient.clear()
        },
    })
}

/**
 * 当前已登录用户自助修改自己密码 mutation。
 */
export function useChangePasswordMutation() {
    return useMutation({
        mutationFn: (input: ChangePasswordInput) => changePassword(input),
        meta: { suppressErrorToast: true },
    })
}

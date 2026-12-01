"use client"

import * as React from "react"
import { useRouter } from "next/navigation"
import { useQueryClient } from "@tanstack/react-query"
import { z } from "zod"

import { applyApiFormError, useAppForm } from "@/components/form"
import { logoutAndRedirect } from "@/components/providers/auth-session-provider"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { FieldGroup } from "@/components/ui/field"
import { toast } from "@/components/ui/toast"
import { useChangePasswordMutation } from "@/features/auth/queries"
import { getErrorMessage } from "@/lib/api/errors"

const charCount = (value: string) => [...value].length

const changePasswordSchema = z
    .object({
        oldPassword: z
            .string()
            .refine(
                (value) => charCount(value) >= 6 && charCount(value) <= 32,
                {
                    message: "原密码长度必须在6-32个字符之间",
                },
            ),
        newPassword: z
            .string()
            .refine(
                (value) => charCount(value) >= 6 && charCount(value) <= 32,
                {
                    message: "新密码长度必须在6-32个字符之间",
                },
            ),
        confirmPassword: z.string().min(1, "请再次输入新密码"),
    })
    .refine((value) => value.newPassword !== value.oldPassword, {
        message: "新密码不能与原密码相同",
        path: ["newPassword"],
    })
    .refine((value) => value.confirmPassword === value.newPassword, {
        message: "两次输入的新密码不一致",
        path: ["confirmPassword"],
    })

export function ChangePasswordDialog({
    open,
    onOpenChange,
    displayName,
    account,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    displayName?: string
    account?: string
}) {
    const router = useRouter()
    const queryClient = useQueryClient()
    const mutation = useChangePasswordMutation()
    const [submitError, setSubmitError] = React.useState<string | null>(null)
    const isPending = mutation.isPending

    const identityLabel = React.useMemo(() => {
        if (displayName && account && displayName !== account) {
            return `${displayName}（${account}）`
        }
        return displayName || account || undefined
    }, [account, displayName])

    const form = useAppForm({
        defaultValues: {
            oldPassword: "",
            newPassword: "",
            confirmPassword: "",
        },
        validators: {
            onSubmit: changePasswordSchema,
        },
        listeners: {
            onChange: () => {
                setSubmitError(null)
            },
        },
        onSubmit: async ({ value }) => {
            setSubmitError(null)
            try {
                await mutation.mutateAsync({
                    old_password: value.oldPassword,
                    new_password: value.newPassword,
                })
                onOpenChange(false)
                toast.add({
                    title: "密码已修改，请使用新密码重新登录",
                    type: "success",
                    timeout: 4000,
                })
                void queryClient.cancelQueries({
                    predicate: (query) =>
                        query.queryKey[0] !== "supplier-portal",
                })
                logoutAndRedirect(router, queryClient)
            } catch (error) {
                applyApiFormError(form, error, {
                    old_password: "oldPassword",
                    new_password: "newPassword",
                })
                setSubmitError(
                    getErrorMessage(error, "修改密码失败，请核对后重试。"),
                )
            }
        },
    })

    return (
        <Dialog
            open={open}
            onOpenChange={(nextOpen) => {
                if (!nextOpen && isPending) return
                onOpenChange(nextOpen)
            }}
        >
            <DialogContent
                size="sm"
                scroll="body"
                closeButtonId="account-password-dialog-close"
                showCloseButton={!isPending}
            >
                <DialogHeader>
                    <DialogTitle>修改密码</DialogTitle>
                    <DialogDescription>
                        {identityLabel ? `${identityLabel} · ` : ""}
                        修改成功后当前登录状态将失效，需使用新密码重新登录。
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="space-y-4">
                        {submitError ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>修改密码失败</AlertTitle>
                                <AlertDescription>
                                    {submitError}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                        <FieldGroup className="gap-4">
                            <form.AppField name="oldPassword">
                                {(field) => (
                                    <field.TextField
                                        id="account-password-old"
                                        label="原密码"
                                        type="password"
                                        required
                                        disabled={isPending}
                                        placeholder="请输入当前密码"
                                        autoComplete="current-password"
                                    />
                                )}
                            </form.AppField>
                            <form.AppField name="newPassword">
                                {(field) => (
                                    <field.TextField
                                        id="account-password-new"
                                        label="新密码"
                                        type="password"
                                        required
                                        disabled={isPending}
                                        placeholder="请输入 6-32 个字符的新密码"
                                        description="密码长度须为 6-32 个字符，且不能与原密码相同。"
                                        autoComplete="new-password"
                                    />
                                )}
                            </form.AppField>
                            <form.AppField name="confirmPassword">
                                {(field) => (
                                    <field.TextField
                                        id="account-password-confirm"
                                        label="确认新密码"
                                        type="password"
                                        required
                                        disabled={isPending}
                                        placeholder="请再次输入新密码"
                                        autoComplete="new-password"
                                    />
                                )}
                            </form.AppField>
                        </FieldGroup>
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="account-password-cancel"
                            type="button"
                            variant="outline"
                            disabled={isPending}
                            onClick={() => onOpenChange(false)}
                        >
                            取消
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                id="account-password-submit"
                                label="修改密码并重新登录"
                                pendingLabel="提交中…"
                                loading={isPending}
                                errorPlacement="none"
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

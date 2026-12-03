"use client"

import { useMutation, useQueryClient } from "@tanstack/react-query"

import { submitProductImport } from "@/features/master-data/api/product-import"
import { masterDataKeys } from "@/features/master-data/hooks/queries"
import { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"

export const productImportKeys = {
    all: [...masterDataKeys.all, "product-import"] as const,
}

export function useSubmitProductImportMutation() {
    const client = useQueryClient()
    return useMutation({
        mutationFn: submitProductImport,
        retry: false,
        onSuccess: async () => {
            await Promise.all([
                client.invalidateQueries({ queryKey: productImportKeys.all }),
                client.invalidateQueries({ queryKey: masterDataKeys.all }),
                client.invalidateQueries({ queryKey: backgroundJobKeys.all }),
                client.invalidateQueries({ queryKey: taskCenterKeys.all }),
            ])
        },
    })
}

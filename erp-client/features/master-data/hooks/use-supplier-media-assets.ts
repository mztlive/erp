"use client"

import * as React from "react"

import { pendingFileReference } from "@/features/master-data/api/pending-assets"
import { parseMediaList } from "@/features/master-data/lib/resource-fields"
import type { SupplierEditorFormValues } from "@/features/master-data/lib/supplier-editor-model"
import type {
    MasterDataCenterView,
    PendingAssetUpload,
} from "@/features/master-data/types"

const MEDIA_FIELDS = [
    "qualification",
    "contractFile",
    "authorizationFile",
    "foodLicense",
    "legalPersonIdCard",
] as const

const QUALIFICATION_TYPE_BY_FIELD: Record<
    (typeof MEDIA_FIELDS)[number],
    string
> = {
    qualification: "certificate",
    contractFile: "contract",
    authorizationFile: "authorization",
    foodLicense: "food_license",
    legalPersonIdCard: "legal_person_id",
}

const EMPTY_MEDIA: Readonly<Record<string, string>> = Object.create(null)

/** 管理已登记资质和本次选择的原件，保存时按文件名提交附件引用。 */
export function useSupplierMediaAssets(
    data: MasterDataCenterView | null | undefined,
) {
    const mediaByField = React.useMemo(() => {
        const fields = new Map<
            string,
            { assetIds: Record<string, string>; urls: Record<string, string> }
        >()
        for (const [key, entries] of Object.entries(data?.mediaAssets ?? {})) {
            const assetIds: Record<string, string> = Object.create(null)
            const urls: Record<string, string> = Object.create(null)
            for (const entry of entries) {
                assetIds[entry.fileName] = entry.assetId
                urls[entry.fileName] = entry.url
            }
            fields.set(key, { assetIds, urls })
        }
        return fields
    }, [data?.mediaAssets])
    const pendingMediaFiles = React.useRef(new Map<string, File>()).current

    const mediaUrlsFor = React.useCallback(
        (fieldKey: string) => mediaByField.get(fieldKey)?.urls ?? EMPTY_MEDIA,
        [mediaByField],
    )
    const mediaAssetIdsFor = React.useCallback(
        (fieldKey: string) =>
            mediaByField.get(fieldKey)?.assetIds ?? EMPTY_MEDIA,
        [mediaByField],
    )

    /** 形成临时资产引用；文件与供应商根命令由一次 multipart 请求提交。 */
    const preparePendingMedia = React.useCallback(
        (
            values: SupplierEditorFormValues,
        ): {
            assetMaps: Record<string, Record<string, string>>
            pendingAssetUploads: readonly PendingAssetUpload[]
        } => {
            const out: Record<string, Record<string, string>> = {}
            const pendingAssetUploads: PendingAssetUpload[] = []
            for (const key of MEDIA_FIELDS) {
                const names = parseMediaList(values[key])
                const existing = mediaAssetIdsFor(key)
                const map: Record<string, string> = Object.create(null)
                for (const [index, name] of names.entries()) {
                    const assetId = existing[name]
                    if (assetId) {
                        map[name] = assetId
                        continue
                    }
                    const file = pendingMediaFiles.get(name)
                    if (!file) continue
                    const reference = pendingFileReference(
                        "supplier",
                        QUALIFICATION_TYPE_BY_FIELD[key],
                        index,
                    )
                    map[name] = reference
                    pendingAssetUploads.push({ reference, file })
                }
                out[key] = map
            }
            return { assetMaps: out, pendingAssetUploads }
        },
        [mediaAssetIdsFor, pendingMediaFiles],
    )

    return {
        pendingMediaFiles,
        mediaUrlsFor,
        mediaAssetIdsFor,
        preparePendingMedia,
    }
}

"use client"

import { PermissionGuard } from "@/features/auth/components/permission-guard"
import { useState } from "react"
import { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"
import type { BackgroundJobView } from "@/lib/background-jobs"
import Link from "next/link"
import { useMutation, useQueryClient } from "@tanstack/react-query"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { FileUpload } from "@/components/ui/file-upload"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import {
    Dialog,
    DialogContent,
    DialogHeader,
    DialogTitle,
    DialogDescription,
} from "@/components/ui/dialog"
import { apiPost } from "@/lib/api"
import { getErrorMessage, ApiErrorException } from "@/lib/api/errors"
import { readSupplierFile, type SupplierImportRow } from "@/lib/supplier-import"

/** 读取模板并提交后台任务；响应未知时保留原内容和提交身份供核对。 */
export const SupplierImportDialog = ({
    onClose,
    onSubmitted,
}: {
    onClose: () => void
    onSubmitted: (job: BackgroundJobView, fileName: string) => void
}) => {
    const [rows, setRows] = useState<SupplierImportRow[]>([])
    const [requestId, setRequestId] = useState("")
    const [fileName, setFileName] = useState("")
    const [selectedFile, setSelectedFile] = useState<File | null>(null)
    const [error, setError] = useState("")
    const [reading, setReading] = useState(false)
    const [uncertain, setUncertain] = useState(false)
    const client = useQueryClient()
    const mutation = useMutation({
        mutationFn: (rows: SupplierImportRow[]) =>
            apiPost<BackgroundJobView>(
                "/admin/supplier-profiles/import/jobs",
                { rows, request_id: requestId, file_name: fileName },
                { timeoutMs: 120_000 },
            ),
        retry: false,
    })
    const locked = reading || mutation.isPending || uncertain
    // 选择新文件时分配一次提交身份，重试时保留。
    const read = async (file?: File) => {
        if (!file) return
        setReading(true)
        setError("")
        setRows([])
        setRequestId(crypto.randomUUID())
        setUncertain(false)
        setFileName(file.name)
        setSelectedFile(file)
        try {
            setRows(await readSupplierFile(file))
        } catch (err) {
            setError(getErrorMessage(err, "文件读取失败，请检查格式"))
        } finally {
            setReading(false)
        }
    }
    // 仅登记任务；投递动画与去向由调用页决定。
    const submit = async () => {
        setError("")
        try {
            const job = await mutation.mutateAsync(rows)
            void client.invalidateQueries({ queryKey: backgroundJobKeys.all })
            void client.invalidateQueries({ queryKey: taskCenterKeys.all })
            onSubmitted(job, fileName)
            onClose()
        } catch (err) {
            setUncertain(
                !(
                    err instanceof ApiErrorException &&
                    typeof err.status === "number" &&
                    err.status >= 400 &&
                    err.status < 500 &&
                    err.status !== 408
                ),
            )
            setError(
                `${getErrorMessage(err, "导入响应未收到")}。网络响应超时，暂未确认是否提交成功，请点击「重新确认」（不会重复创建记录）。`,
            )
        }
    }
    const summary = `已读取 ${rows.length} 行，提交后后台逐行导入。`
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !locked) onClose()
            }}
        >
            <DialogContent
                size="xl"
                closeButtonId="supplier-import-dismiss"
                id="supplier-import-dialog"
            >
                <DialogHeader>
                    <DialogTitle>导入供应商</DialogTitle>
                    <DialogDescription>
                        使用供应商信息录入模板。提交后可关闭窗口，进度、逐行结果和待处理行下载在「后台任务」查看。资料不完整的行不写入，重复供应商跳过。
                    </DialogDescription>
                </DialogHeader>
                <div className="space-y-4">
                    <div className="rounded-lg bg-muted/50 p-4 text-body-compact">
                        签约和付款主体互相补齐，并按公司全称、简称或别名匹配。周期结算默认期末后
                        15 天计划付款；不明确的合同有效期留空。
                        <PermissionGuard permission="company:list">
                            {" "}
                            <Link
                                id="supplier-import-companies"
                                className="ml-2 underline"
                                href="/master-data/companies"
                                target="_blank"
                            >
                                维护公司主体
                            </Link>
                        </PermissionGuard>
                    </div>
                    <FileUpload
                        idPrefix="supplier-import-file"
                        inputId="supplier-import-file"
                        label="导入供应商资料"
                        description="选择或拖入 Excel 文件，仅支持 XLSX"
                        density="compact"
                        multiple={false}
                        accept=".xlsx"
                        disabled={locked}
                        selectedFiles={selectedFile ? [selectedFile] : []}
                        onFileRemove={() => {
                            setSelectedFile(null)
                            setFileName("")
                            setRows([])
                            setRequestId("")
                            setError("")
                        }}
                        onFilesSelected={(files) => void read(files[0])}
                    />
                    {fileName && (
                        <p className="text-body-compact">
                            {reading ? "读取中…" : summary}
                        </p>
                    )}
                    {error && (
                        <p
                            role="alert"
                            className="text-body-compact text-destructive"
                        >
                            {error}
                        </p>
                    )}
                    {rows.length > 0 && (
                        <div className="overflow-hidden rounded-lg border [&>[data-slot=table-container]]:max-h-80 [&>[data-slot=table-container]]:overflow-auto">
                            <Table data-density="compact">
                                <TableHeader>
                                    <TableRow>
                                        <TableHead scope="col">
                                            Excel 行
                                        </TableHead>
                                        <TableHead scope="col">
                                            供应商全称
                                        </TableHead>
                                        <TableHead scope="col">结果</TableHead>
                                        <TableHead scope="col">说明</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {rows.map((row) => {
                                        return (
                                            <TableRow key={row.row_number}>
                                                <TableCell className="num">
                                                    {row.row_number}
                                                </TableCell>
                                                <TableCell className="min-w-48 whitespace-normal">
                                                    {row.cells[1] || "未填写"}
                                                </TableCell>
                                                <TableCell>
                                                    {row.parse_errors.length
                                                        ? "读取失败"
                                                        : "待导入"}
                                                </TableCell>
                                                <TableCell className="min-w-56 whitespace-normal">
                                                    {row.parse_errors.join(
                                                        "；",
                                                    ) ||
                                                        "提交时核对必填数据、公司主体及重复记录"}
                                                </TableCell>
                                            </TableRow>
                                        )
                                    })}
                                </TableBody>
                            </Table>
                        </div>
                    )}
                    <div className="flex flex-wrap justify-end gap-2">
                        <Button
                            id="supplier-import-close"
                            variant="outline"
                            disabled={locked}
                            onClick={onClose}
                        >
                            关闭
                        </Button>
                        <LoadingButton
                            id="supplier-import-submit"
                            loading={mutation.isPending}
                            disabled={
                                !rows.length || reading || mutation.isPending
                            }
                            onClick={() => void submit()}
                        >
                            {mutation.isPending
                                ? "提交中…"
                                : uncertain
                                  ? "重新确认"
                                  : "提交后台导入"}
                        </LoadingButton>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    )
}

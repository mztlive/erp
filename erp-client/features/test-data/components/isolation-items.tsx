import { TableTextCell } from "@/components/business"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import type { IsolationItem } from "@/features/test-data/api"

export function IsolationItems({ items }: { items: IsolationItem[] }) {
    const hasBlockers = items.some((item) => item.blocker)
    return (
        <Table aria-label="关联记录">
            <TableHeader>
                <TableRow>
                    <TableHead>类型</TableHead>
                    <TableHead>单号</TableHead>
                    <TableHead className="text-right">数量</TableHead>
                    {hasBlockers ? <TableHead>处理提示</TableHead> : null}
                </TableRow>
            </TableHeader>
            <TableBody>
                {items.map((item) => (
                    <TableRow
                        key={`${item.kind}-${item.number}-${item.blocker ?? ""}`}
                    >
                        <TableCell>{item.kind}</TableCell>
                        <TableCell className="num">
                            <TableTextCell value={item.number} />
                        </TableCell>
                        <TableCell className="num text-right">
                            {item.count}
                        </TableCell>
                        {hasBlockers ? (
                            <TableCell>
                                <TableTextCell value={item.blocker} />
                            </TableCell>
                        ) : null}
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    )
}

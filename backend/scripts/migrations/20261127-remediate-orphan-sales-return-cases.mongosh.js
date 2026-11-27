// 历史孤儿销售直退处理单（如 SR-ee75124e...）修复脚本（默认干跑，完全幂等）。
// 背景：早期数据中存在 `return_route == "direct_to_supplier"`、状态为 `pending_procurement` 但明细行缺少
// `source_delivery_id` / `source_fulfillment_line_id` 的历史处理单，导致供应商直退确认链路被阻断且无法自然流转。
//
// 干跑（默认，只读输出核对计划）：
//   mongosh "$ERP_MONGO_URI" --file backend/scripts/migrations/20261127-remediate-orphan-sales-return-cases.mongosh.js
//
// 安全回填（仅当对应销售行在 `deliveries` 中存在唯一一条未删除的 `supplier_direct` 发货明细时回填 `source_delivery_id` / `source_fulfillment_line_id` / `source_fulfillment_fact_type`）：
//   ERP_RETURN_REMEDIATE_APPLY=1 mongosh "$ERP_MONGO_URI" --file backend/scripts/migrations/20261127-remediate-orphan-sales-return-cases.mongosh.js
//
// 如需对无法唯一匹配原发货批次且尚未收货/未生成采购退货单的孤儿单执行规范作废（同时关闭其开放直退待办）：
//   ERP_RETURN_REMEDIATE_APPLY=1 ERP_RETURN_REMEDIATE_VOID_UNRESOLVABLE=1 mongosh "$ERP_MONGO_URI" --file backend/scripts/migrations/20261127-remediate-orphan-sales-return-cases.mongosh.js
//
// 可选：通过 `ERP_RETURN_REMEDIATE_CASE_NO=SR-ee75124e...` 仅针对单张处理单运行。

const APPLY = process.env.ERP_RETURN_REMEDIATE_APPLY === "1";
const VOID_UNRESOLVABLE = process.env.ERP_RETURN_REMEDIATE_VOID_UNRESOLVABLE === "1";
const TARGET_RETURN_NO =
    typeof process.env.ERP_RETURN_REMEDIATE_CASE_NO === "string"
        ? process.env.ERP_RETURN_REMEDIATE_CASE_NO.trim() || null
        : null;
const NOW_SECS = Math.floor(Date.now() / 1000);
const ACTOR_ID = "migration:20261127-remediate-orphan-sales-return-cases";

const caseQuery = {
    deleted_at: 0,
    return_route: "direct_to_supplier",
    status: "pending_procurement",
};
if (TARGET_RETURN_NO) {
    caseQuery.return_no = TARGET_RETURN_NO;
}

const report = {
    mode: APPLY ? (VOID_UNRESOLVABLE ? "APPLY+VOID_UNRESOLVABLE" : "APPLY_BACKFILL_ONLY") : "DRY_RUN",
    target_return_no: TARGET_RETURN_NO,
    scanned_cases: 0,
    orphan_cases: 0,
    backfillable_cases: 0,
    backfilled_cases: 0,
    backfilled_lines: 0,
    unresolvable_cases: 0,
    voided_cases: 0,
    closed_work_items: 0,
    skipped_with_progress: 0,
    details: [],
};

const cases = db.getCollection("sales_return_cases").find(caseQuery).sort({ created_at: 1, id: 1 }).toArray();

for (const rc of cases) {
    report.scanned_cases += 1;
    const lines = db
        .getCollection("sales_return_lines")
        .find({ deleted_at: 0, sales_return_case_id: rc.id })
        .toArray();
    const missingLines = lines.filter(
        (line) => !line.source_delivery_id || !line.source_fulfillment_line_id,
    );
    if (missingLines.length === 0) {
        continue;
    }

    report.orphan_cases += 1;

    const activePurchaseReturns = db.getCollection("purchase_return_orders").countDocuments({
        deleted_at: 0,
        sales_return_case_id: rc.id,
        status: { $ne: "voided" },
    });
    const hasLineProgress = lines.some(
        (line) =>
            line.received_quantity != null ||
            (line.reshipped_quantity != null && String(line.reshipped_quantity) !== "0"),
    );

    if (activePurchaseReturns > 0 || hasLineProgress) {
        report.skipped_with_progress += 1;
        report.details.push({
            case_id: rc.id,
            return_no: rc.return_no,
            sales_order_id: rc.sales_order_id,
            action: "SKIP_MANUAL_REVIEW",
            reason: "已存在非作废采购退货单或已记录收货/补发进度，需人工核对",
        });
        continue;
    }

    // 尝试为每一条缺失来源批次的明细寻找原销售单下唯一一条 `supplier_direct` 发货明细。
    const supplierDirectDeliveries = db
        .getCollection("deliveries")
        .find({
            deleted_at: 0,
            sales_order_id: rc.sales_order_id,
            delivery_type: { $in: ["SUPPLIER_DIRECT", "supplier_direct"] },
            status: { $in: ["shipped", "delivered", "completed", "SHIPPED", "DELIVERED", "COMPLETED"] },
        })
        .toArray();
    const deliveryIds = supplierDirectDeliveries.map((d) => d.id);
    const deliveryLines = deliveryIds.length
        ? db
              .getCollection("delivery_lines")
              .find({ deleted_at: 0, delivery_id: { $in: deliveryIds } })
              .toArray()
        : [];

    const backfillPlan = [];
    let allResolvable = true;
    for (const line of missingLines) {
        const candidates = deliveryLines.filter(
            (dl) => dl.sales_order_line_id === line.sales_order_line_id,
        );
        if (candidates.length === 1) {
            backfillPlan.push({
                sales_return_line_id: line.id,
                source_fulfillment_fact_type: "DELIVERY",
                source_delivery_id: candidates[0].delivery_id,
                source_fulfillment_line_id: candidates[0].id,
            });
        } else {
            allResolvable = false;
        }
    }

    if (allResolvable && backfillPlan.length === missingLines.length) {
        report.backfillable_cases += 1;
        if (APPLY) {
            for (const step of backfillPlan) {
                const res = db.getCollection("sales_return_lines").updateOne(
                    {
                        id: step.sales_return_line_id,
                        deleted_at: 0,
                        $or: [
                            { source_delivery_id: null },
                            { source_delivery_id: { $exists: false } },
                            { source_fulfillment_line_id: null },
                            { source_fulfillment_line_id: { $exists: false } },
                        ],
                    },
                    {
                        $set: {
                            source_fulfillment_fact_type: step.source_fulfillment_fact_type,
                            source_delivery_id: step.source_delivery_id,
                            source_fulfillment_line_id: step.source_fulfillment_line_id,
                            updated_at: NOW_SECS,
                        },
                        $inc: { version: 1 },
                    },
                );
                if (res.modifiedCount > 0) {
                    report.backfilled_lines += 1;
                }
            }
            report.backfilled_cases += 1;
        }
        report.details.push({
            case_id: rc.id,
            return_no: rc.return_no,
            sales_order_id: rc.sales_order_id,
            action: APPLY ? "BACKFILLED" : "WOULD_BACKFILL",
            plan: backfillPlan,
        });
        continue;
    }

    report.unresolvable_cases += 1;
    if (APPLY && VOID_UNRESOLVABLE) {
        const voidReason =
            "历史孤儿直退处理单缺少来源发货批次且无法唯一匹配供应商直发记录，由迁移脚本规范作废";
        const caseRes = db.getCollection("sales_return_cases").updateOne(
            { id: rc.id, deleted_at: 0, status: "pending_procurement" },
            {
                $set: {
                    status: "voided",
                    void_reason: voidReason,
                    updated_by: ACTOR_ID,
                    updated_at: NOW_SECS,
                },
                $inc: { version: 1 },
            },
        );
        if (caseRes.modifiedCount > 0) {
            report.voided_cases += 1;
            const wiRes = db.getCollection("work_items").updateMany(
                {
                    deleted_at: 0,
                    status: { $in: ["OPEN", "open"] },
                    links: { $elemMatch: { object_type: "sales_return_case", object_id: rc.id } },
                },
                {
                    $set: {
                        status: "CLOSED",
                        close_reason: voidReason,
                        closed_by: ACTOR_ID,
                        closed_at: NOW_SECS,
                        updated_at: NOW_SECS,
                    },
                    $inc: { version: 1 },
                },
            );
            report.closed_work_items += wiRes.modifiedCount || 0;
        }
        report.details.push({
            case_id: rc.id,
            return_no: rc.return_no,
            sales_order_id: rc.sales_order_id,
            action: "VOIDED",
            reason: voidReason,
        });
    } else {
        report.details.push({
            case_id: rc.id,
            return_no: rc.return_no,
            sales_order_id: rc.sales_order_id,
            action: "UNRESOLVABLE_NEEDS_VOID_FLAG",
            supplier_direct_delivery_count: supplierDirectDeliveries.length,
            missing_line_count: missingLines.length,
        });
    }
}

printjson(report);

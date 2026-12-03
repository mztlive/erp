use std::collections::BTreeSet;

use application_core::CommandFingerprint;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::{Executor, isolation};

use super::{TargetGroup, exists, records};
use crate::Result;
use crate::errors::messages::test_data as messages;
use crate::test_data::{IsolationItem, IsolationPreview, RECORD_LIMIT};

pub(in crate::test_data) struct Plan {
    pub(in crate::test_data) preview: IsolationPreview,
    pub(in crate::test_data) targets: Vec<TargetGroup>,
}

impl Plan {
    pub(in crate::test_data) async fn read(
        db: &Database,
        order_numbers: Vec<String>,
        nonce: &str,
        executor: &mut dyn Executor,
    ) -> Result<Self> {
        let mut plan =
            Builder { db, executor, targets: Vec::new(), items: Vec::new(), fingerprint: vec![nonce.into()] };

        let sales = plan.rows("sales_orders", by("order_no", &order_numbers)).await?;
        for number in &order_numbers {
            let found = sales.iter().filter(|row| row.get_str("order_no").ok() == Some(number.as_str()));
            let rows = found.collect::<Vec<_>>();
            let blocker = match rows.as_slice() {
                [] => Some("找不到销售单，请核对单号"),
                [row] if row.contains_key(isolation::FIELD) => Some("该销售单已隔离，可在隔离记录中查看"),
                [row] if deleted(row) => Some("该销售单已删除，请核对单号"),
                [row]
                    if row.get_str("origin_system").ok() != Some("ERP")
                        || row.get("source_identity_id").is_some_and(|value| value != &Bson::Null) =>
                {
                    Some("销售单来自外部系统，请核对外部业务影响")
                },
                [row]
                    if progressed(
                        row,
                        &[
                            ("fulfillment_progress", "NOT_STARTED"),
                            ("collection_progress", "NOT_COLLECTED"),
                            ("invoice_progress", "NOT_INVOICED"),
                        ],
                    ) =>
                {
                    Some("销售单已有履约、回款或开票进度，请核对原单")
                },
                [_] => None,
                _ => Some("销售单号对应多条记录，请核对原单"),
            };
            plan.item("销售单", number, rows.len(), blocker);
        }
        if plan.blocked() {
            return Ok(plan.finish(order_numbers));
        }

        let sale_ids = plan.add("sales_orders", &sales)?;
        let inquiries = plan.inquiries(&sale_ids).await?;
        let buy = plan.rows("purchase_orders", by("sales_order_id", &sale_ids)).await?;
        for row in buy.iter().filter(|row| !deleted(row)) {
            let executed = matches!(row.get_str("status").ok(), Some("PARTIALLY_EXECUTED" | "COMPLETED"))
                || progressed(
                    row,
                    &[
                        ("fulfillment_progress", "NONE"),
                        ("payment_progress", "NONE"),
                        ("invoice_progress", "NONE"),
                    ],
                );
            plan.item(
                "采购单",
                row.get_str("purchase_no").unwrap_or_default(),
                1,
                executed.then_some("采购单已有履约、付款或收票进度，请核对原单"),
            );
        }
        let buy_ids = plan.add("purchase_orders", &buy)?;
        let fulfillment = plan.fulfillment(&sale_ids, &buy_ids).await?;
        let documents = merge([&sale_ids, &inquiries, &buy_ids, &fulfillment]);

        let (sale_lines, sale_revision_lines) = plan.sales_dependents(&sale_ids).await?;
        plan.purchase_dependents(&buy_ids, &sale_lines, &sale_revision_lines).await?;
        plan.block_business_effects(&sale_ids, &buy_ids, &sale_lines, &documents).await?;
        let accounts = plan.financial_sources(&sale_ids, &buy_ids, &documents).await?;
        plan.workflow(&merge([&documents, &accounts])).await?;

        Ok(plan.finish(order_numbers))
    }
}

struct Builder<'a> {
    db: &'a Database,
    executor: &'a mut dyn Executor,
    targets: Vec<TargetGroup>,
    items: Vec<IsolationItem>,
    fingerprint: Vec<String>,
}

impl Builder<'_> {
    async fn rows(&mut self, collection: &str, filter: Document) -> Result<Vec<Document>> {
        records(self.db, collection, filter, self.executor).await
    }

    async fn owned(&mut self, collection: &str, field: &str, parents: &[String]) -> Result<Vec<String>> {
        if parents.is_empty() {
            return Ok(Vec::new());
        }
        let rows = self.rows(collection, by(field, parents)).await?;
        self.add(collection, &rows)
    }

    fn add(&mut self, collection: &str, rows: &[Document]) -> Result<Vec<String>> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        if !isolation::supports(collection) {
            return Err(messages::invalid_chain());
        }
        if rows.iter().any(|row| row.contains_key(isolation::FIELD)) {
            self.item("关联记录", "", 0, Some("关联记录已在另一批次隔离，请核对隔离记录"));
            return Ok(Vec::new());
        }
        let current_size: usize = self.targets.iter().map(|group| group.ids.len()).sum();
        if current_size + rows.len() > RECORD_LIMIT {
            return Err(messages::chain_too_large());
        }
        let mut ids = Vec::with_capacity(rows.len());
        let mut stable_ids = Vec::with_capacity(rows.len());
        self.fingerprint.extend([collection.to_owned(), rows.len().to_string()]);
        for row in rows {
            let id = row.get("_id").ok_or_else(messages::invalid_chain)?;
            let stable_id = row.get_str("id").map_err(|_| messages::invalid_chain())?;
            self.fingerprint.extend([
                id.to_string(),
                stable_id.to_owned(),
                row.get("version").map_or_else(String::new, ToString::to_string),
                row.get("updated_at").map_or_else(String::new, ToString::to_string),
                row.get("deleted_at").map_or_else(String::new, ToString::to_string),
            ]);
            ids.push(id.clone());
            stable_ids.push(stable_id.to_owned());
        }
        self.targets.push(TargetGroup { collection: collection.into(), ids });
        Ok(stable_ids)
    }

    fn item(&mut self, kind: &str, number: &str, count: usize, blocker: Option<&str>) {
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.kind == kind && item.number == number && item.blocker.as_deref() == blocker)
        {
            item.count += count;
            return;
        }
        self.items.push(IsolationItem {
            kind: kind.into(),
            number: number.into(),
            count,
            blocker: blocker.map(str::to_owned),
        });
    }

    fn fulfillment_documents(&mut self, kind: &str, number_field: &str, rows: &[Document]) {
        for row in rows.iter().filter(|row| !deleted(row)) {
            let number = row.get_str(number_field).unwrap_or_default();
            let blocker = (row.get_str("status").ok() != Some("DRAFT"))
                .then_some("已产生履约或出入库记录，请由对应业务负责人核对");
            self.item(kind, number, 1, blocker);
        }
    }

    fn blocked(&self) -> bool {
        self.items.iter().any(|item| item.blocker.is_some())
    }

    fn finish(self, order_numbers: Vec<String>) -> Plan {
        let preview_token = (!self.blocked()).then(|| {
            let nonce = self.fingerprint[0].clone();
            let fingerprint = CommandFingerprint::from_parts(self.fingerprint);
            format!("{nonce}:{}", fingerprint.as_str())
        });
        Plan {
            preview: IsolationPreview { order_numbers, items: self.items, preview_token },
            targets: self.targets,
        }
    }

    async fn inquiries(&mut self, sales: &[String]) -> Result<Vec<String>> {
        let sources = self.rows("sales_order_inquiry_sources", by("id", sales)).await?;
        let inquiry_ids = sources
            .iter()
            .filter_map(|row| row.get_str("inquiry_id").ok().map(str::to_owned))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        self.add("sales_order_inquiry_sources", &sources)?;
        if inquiry_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows = self.rows("sales_inquiries", by("id", &inquiry_ids)).await?;
        let links = self.rows("sales_order_inquiry_sources", by("inquiry_id", &inquiry_ids)).await?;
        for row in &rows {
            let id = row.get_str("id").map_err(|_| messages::invalid_chain())?;
            let shared = links.iter().any(|link| {
                link.get_str("inquiry_id").ok() == Some(id)
                    && !deleted(link)
                    && link.get_str("id").is_ok_and(|sale| !contains(sales, sale))
            });
            self.item(
                "询价单",
                row.get_str("inquiry_no").unwrap_or_default(),
                1,
                shared.then_some("同一询价还有其他销售单，请先核对这些销售单"),
            );
        }
        if rows.len() != inquiry_ids.len() || sources.iter().any(|row| row.get_str("inquiry_id").is_err()) {
            self.item("询价单", "", 0, Some("关联询价单缺失，请核对原单"));
        }
        self.add("sales_inquiries", &rows)
    }

    async fn sales_dependents(&mut self, sales: &[String]) -> Result<(Vec<String>, Vec<String>)> {
        let sale_lines = self.owned("sales_order_lines", "sales_order_id", sales).await?;
        let copies = self.owned("sales_order_working_copies", "sales_order_id", sales).await?;
        self.owned("sales_order_working_copy_lines", "working_copy_id", &copies).await?;
        let submissions = self.owned("sales_order_submissions", "sales_order_id", sales).await?;
        self.owned("sales_order_submission_lines", "submission_id", &submissions).await?;
        let revisions = self.owned("sales_order_revisions", "sales_order_id", sales).await?;
        let lines = self.owned("sales_order_revision_lines", "sales_order_revision_id", &revisions).await?;
        self.owned("sales_order_goods_service_line_revisions", "revision_line_id", &lines).await?;
        self.owned("sales_order_voucher_line_revisions", "revision_line_id", &lines).await?;
        self.owned("fulfillment_address_arrangements", "id", sales).await?;
        Ok((sale_lines, lines))
    }

    async fn purchase_dependents(
        &mut self,
        purchases: &[String],
        sale_lines: &[String],
        sale_revision_lines: &[String],
    ) -> Result<()> {
        let submissions = self.owned("purchase_order_submissions", "purchase_order_id", purchases).await?;
        let revisions = self.owned("purchase_order_revisions", "purchase_order_id", purchases).await?;
        let revision_lines =
            self.rows("purchase_order_revision_lines", by("purchase_order_revision_id", &revisions)).await?;
        let submission_lines = self
            .rows("purchase_order_submission_lines", by("purchase_order_submission_id", &submissions))
            .await?;
        let mixed = revision_lines.iter().chain(&submission_lines).any(|line| {
            !deleted(line) && line.get_str("sales_order_line_id").is_ok_and(|id| !contains(sale_lines, id))
        });
        if mixed {
            self.item("采购单", "", 0, Some("采购单包含其他销售单的明细，请由采购负责人核对"));
        }
        let revision_lines = self.add("purchase_order_revision_lines", &revision_lines)?;
        self.add("purchase_order_submission_lines", &submission_lines)?;
        let allocations = self
            .rows(
                "purchase_line_sales_allocations",
                doc! { "$or": [
                    by("purchase_order_revision_line_id", &revision_lines),
                    by("sales_order_revision_line_id", sale_revision_lines)
                ] },
            )
            .await?;
        if allocations.iter().any(|row| {
            !deleted(row)
                && (row
                    .get_str("purchase_order_revision_line_id")
                    .map_or(true, |id| !contains(&revision_lines, id))
                    || row
                        .get_str("sales_order_revision_line_id")
                        .map_or(true, |id| !contains(sale_revision_lines, id)))
        }) {
            self.item("采购分配", "", 0, Some("采购分配关联本批之外的销售或采购明细，请先核对"));
        }
        self.add("purchase_line_sales_allocations", &allocations)?;
        Ok(())
    }

    async fn fulfillment(&mut self, sales: &[String], purchases: &[String]) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        let deliveries = self
            .rows(
                "deliveries",
                doc! { "$or": [
                    by("sales_order_id", sales), by("purchase_order_id", purchases)
                ] },
            )
            .await?;
        if deliveries.iter().any(|row| {
            !deleted(row)
                && (row.get_str("sales_order_id").map_or(true, |id| !contains(sales, id))
                    || row.get_str("purchase_order_id").is_ok_and(|id| !contains(purchases, id)))
        }) {
            self.item("发货单", "", 0, Some("发货单关联其他业务，请由履约负责人核对"));
        }
        self.fulfillment_documents("发货单", "delivery_no", &deliveries);
        let delivery_ids = self.add("deliveries", &deliveries)?;
        self.owned("delivery_lines", "delivery_id", &delivery_ids).await?;
        ids.extend(delivery_ids);

        for (collection, field, parents, label, number, details) in [
            (
                "purchase_receipts",
                "purchase_order_id",
                purchases,
                "采购收货单",
                "receipt_no",
                Some(("purchase_receipt_lines", "purchase_receipt_id")),
            ),
            (
                "customer_acceptances",
                "sales_order_id",
                sales,
                "客户验收单",
                "acceptance_no",
                Some(("customer_acceptance_lines", "customer_acceptance_id")),
            ),
            ("service_fulfillments", "purchase_order_id", purchases, "服务履约单", "fulfillment_no", None),
            ("electronic_deliveries", "purchase_order_id", purchases, "电子交付单", "fulfillment_no", None),
        ] {
            if parents.is_empty() {
                continue;
            }
            let rows = self.rows(collection, by(field, parents)).await?;
            self.fulfillment_documents(label, number, &rows);
            let children = self.add(collection, &rows)?;
            if let Some((detail_collection, foreign_field)) = details {
                let line_ids = self.owned(detail_collection, foreign_field, &children).await?;
                if collection == "customer_acceptances" {
                    self.owned(
                        "acceptance_fulfillment_allocations",
                        "customer_acceptance_line_id",
                        &line_ids,
                    )
                    .await?;
                }
            }
            ids.extend(children);
        }
        Ok(ids)
    }

    async fn workflow(&mut self, documents: &[String]) -> Result<()> {
        let registered = self.rows("business_documents", by("id", documents)).await?;
        self.add("business_documents", &registered)?;
        let relations = self
            .rows(
                "document_relations",
                doc! { "$or": [
                    by("from_document_id", documents), by("to_document_id", documents)
                ] },
            )
            .await?;
        if relations.iter().any(|row| {
            !deleted(row)
                && ["from_document_id", "to_document_id"]
                    .iter()
                    .any(|field| row.get_str(*field).map_or(true, |id| !contains(documents, id)))
        }) {
            self.item("单据关系", "", 0, Some("存在本批之外的关联单据（如变更、退货或冲正），请先核对"));
        }
        self.add("document_relations", &relations)?;

        for collection in ["document_participants", "document_participant_revisions", "workflow_actions"] {
            self.owned(collection, "document_id", documents).await?;
        }

        let instance_rows =
            self.rows("approval_process_instances", by("subject.subject_id", documents)).await?;
        let instances = self.add("approval_process_instances", &instance_rows)?;
        let executions = self.owned("approval_node_executions", "process_instance_id", &instances).await?;
        self.approval_notifications(&instance_rows, &executions).await?;
        for (collection, field) in [
            ("approval_instance_assignees", "process_instance_id"),
            ("approval_subject_snapshots", "approval_process_instance_id"),
            ("approval_copy_receipts", "instance_id"),
        ] {
            self.owned(collection, field, &instances).await?;
        }
        self.owned("approval_cancellation_facts", "subject.subject_id", documents).await?;
        let tasks = self
            .rows(
                "work_items",
                doc! { "$or": [
                    by("business_object_id", documents), by("links.object_id", documents),
                    by("approval_node_execution_id", &executions)
                ] },
            )
            .await?;
        if tasks.iter().any(|row| !deleted(row) && row.get_str("id").is_err()) {
            return Err(messages::invalid_chain());
        }
        if tasks.iter().any(|row| {
            !deleted(row)
                && row.get_str("business_object_id").is_ok_and(|id| !contains(documents, id))
                && row.get_str("approval_node_execution_id").map_or(true, |id| !contains(&executions, id))
        }) {
            self.item("工作台任务", "", 0, Some("关联任务同时涉及本批之外的业务，请先核对"));
        }
        self.add("work_items", &tasks)?;
        self.owned("document_attachments", "document_id", documents).await?;
        for (label, count) in
            [("审批", instances.len()), ("待办及历史任务", tasks.iter().filter(|row| !deleted(row)).count())]
        {
            if count > 0 {
                self.item(label, "", count, None);
            }
        }
        Ok(())
    }

    async fn approval_notifications(&mut self, instances: &[Document], executions: &[String]) -> Result<()> {
        let mut keys = Vec::new();
        for instance in instances {
            let id = instance.get_str("id").map_err(|_| messages::invalid_chain())?;
            let round = instance
                .get_i32("current_round_no")
                .or_else(|_| {
                    instance.get_i64("current_round_no").map(|value| i32::try_from(value).unwrap_or(i32::MAX))
                })
                .unwrap_or_default();
            if round > RECORD_LIMIT as i32 {
                return Err(messages::chain_too_large());
            }

            keys.extend(["started", "completed", "blocked_cancelled"].map(|kind| format!("{kind}:{id}")));
            keys.extend((1..=round).map(|round| format!("cancelled:{id}:{round}")));
        }
        for execution in executions {
            keys.extend(
                ["entered", "approved", "rejected", "blocked", "resumed"]
                    .map(|kind| format!("{kind}:{execution}")),
            );
        }
        if keys.is_empty() {
            return Ok(());
        }
        let outbox = self.rows("approval_notification_outbox", by("dedup_key", &keys)).await?;
        if outbox.iter().any(|row| row.get_str("delivery_status").ok() == Some("IN_FLIGHT")) {
            self.item("审批通知", "", 0, Some("审批通知正在发送，请稍后重新预览"));
        }
        let ids = self.add("approval_notification_outbox", &outbox)?;
        let inbox = ids.into_iter().map(|id| format!("approval:{id}")).collect::<Vec<_>>();
        self.owned("notifications", "dedup_key", &inbox).await?;
        Ok(())
    }

    async fn block_business_effects(
        &mut self,
        sales: &[String],
        purchases: &[String],
        sale_lines: &[String],
        documents: &[String],
    ) -> Result<()> {
        for (collection, filter, label, reason) in [
            (
                "stock_movements",
                by("source_document_id", documents),
                "库存流水",
                "已产生库存流水，请由仓库负责人核对",
            ),
            (
                "stock_reservations",
                by("sales_order_line_id", sale_lines),
                "库存预占",
                "已产生库存预占，请由仓库负责人核对",
            ),
            (
                "purchase_emails",
                by("purchase_order_id", purchases),
                "供应商通知",
                "采购单已有外发记录，请由采购负责人核对",
            ),
            (
                "supplier_api_order_executions",
                by("purchase_order_id", purchases),
                "供应商接口订单",
                "已有供应商下单记录，请由采购负责人核对",
            ),
            (
                "supplier_deposit_authorizations",
                by("purchase_order_ids", purchases),
                "供应商接口订单",
                "已进入供应商接口下单流程，请由采购负责人核对",
            ),
            (
                "supplier_deposit_reservations",
                by("purchase_order_id", purchases),
                "供应商资金预占",
                "已产生供应商资金预占，请由财务负责人核对",
            ),
            (
                "external_identity_targets",
                by("internal_object_id", documents),
                "外部业务记录",
                "单据有外部系统映射，请先核对外部业务影响",
            ),
            ("sales_change_orders", by("sales_order_id", sales), "销售变更", "已有销售变更单，请先核对"),
            ("sales_return_cases", by("sales_order_id", sales), "销售退货", "已有销售退货单，请先核对"),
            (
                "purchase_return_orders",
                by("purchase_order_id", purchases),
                "采购退货",
                "已有采购退货单，请先核对",
            ),
            (
                "purchase_change_orders",
                by("purchase_order_id", purchases),
                "采购变更",
                "已有采购变更单，请先核对",
            ),
            (
                "purchase_source_updates",
                by("purchase_order_id", purchases),
                "采购来源更新",
                "已有采购来源更新，请先核对",
            ),
            (
                "cost_entries",
                by("source_document_id", documents),
                "成本过账",
                "已形成成本流水，请由财务负责人核对",
            ),
            (
                "cost_allocations",
                by("sales_order_id", sales),
                "成本分摊",
                "已形成成本分摊，请由财务负责人核对",
            ),
        ] {
            if exists(self.db, collection, filter, self.executor).await? {
                self.item(label, "", 1, Some(reason));
            }
        }
        Ok(())
    }

    async fn financial_sources(
        &mut self,
        sales: &[String],
        purchases: &[String],
        documents: &[String],
    ) -> Result<Vec<String>> {
        let mut financial_accounts = Vec::new();
        for (
            kind,
            accounts_collection,
            entries_collection,
            source,
            account_field,
            entry_field,
            allocations,
            invoice_allocations,
            request_collection,
            request_field,
            cash_collection,
        ) in [
            (
                "应收",
                "receivable_accounts",
                "receivable_entries",
                by("sales_order_id", sales),
                "receivable_account_id",
                "receivable_entry_id",
                "receipt_allocations",
                "sales_invoice_allocations",
                "sales_invoice_requests",
                "sales_order_id",
                "customer_receipts",
            ),
            (
                "应付",
                "payable_accounts",
                "payable_entries",
                by("source_document_id", documents),
                "payable_account_id",
                "payable_entry_id",
                "payment_allocations",
                "purchase_invoice_allocations",
                "purchase_payment_requests",
                "lines.purchase_order_id",
                "supplier_payments",
            ),
        ] {
            let accounts = self.rows(accounts_collection, source).await?;
            let account_ids = self.add(accounts_collection, &accounts)?;
            let entries = self.rows(entries_collection, by(account_field, &account_ids)).await?;
            let source_has_entries = entries.iter().any(|entry| {
                !deleted(entry)
                    && (entry.get_str("entry_type").ok() != Some("original")
                        || entry.get_str("source_document_id").map_or(true, |id| !contains(documents, id)))
            });
            let entry_ids = self.add(entries_collection, &entries)?;
            let request_ids = if kind == "应收" { sales } else { purchases };
            let pending_field = format!("pending_allocations.{entry_field}");
            let blocked = source_has_entries
                || exists(self.db, allocations, by(entry_field, &entry_ids), self.executor).await?
                || exists(self.db, invoice_allocations, by(account_field, &account_ids), self.executor)
                    .await?
                || exists(self.db, request_collection, by(request_field, request_ids), self.executor).await?
                || exists(self.db, cash_collection, by(&pending_field, &entry_ids), self.executor).await?;
            if blocked {
                self.item(kind, "", 1, Some("已有收付款、开票、冲减或财务申请记录，请由财务负责人核对"));
            } else if !accounts.is_empty() {
                self.item(kind, "", accounts.len(), None);
            }
            financial_accounts.extend(account_ids);
        }
        Ok(financial_accounts)
    }
}

fn by(field: &str, ids: &[String]) -> Document {
    doc! { field: { "$in": ids } }
}

fn merge<const N: usize>(groups: [&Vec<String>; N]) -> Vec<String> {
    groups.into_iter().flatten().cloned().collect::<BTreeSet<_>>().into_iter().collect()
}

fn contains(ids: &[String], id: &str) -> bool {
    ids.iter().any(|candidate| candidate == id)
}

fn progressed(row: &Document, initial: &[(&str, &str)]) -> bool {
    initial.iter().any(|(field, initial)| row.get_str(*field).is_ok_and(|value| value != *initial))
}

fn deleted(row: &Document) -> bool {
    row.get("deleted_at")
        .and_then(|value| value.as_i64().or_else(|| value.as_i32().map(i64::from)))
        .unwrap_or_default()
        != 0
}

#[cfg(test)]
mod tests {
    use mongodb::Client;
    use mongodb::options::{ClientOptions, ServerAddress};
    use persistence_core::NoTransaction;

    use super::*;

    #[tokio::test]
    async fn preview_token_binds_target_versions_and_disappears_for_blocked_chains() {
        let options = ClientOptions::builder()
            .hosts(vec![ServerAddress::Tcp { host: "127.0.0.1".into(), port: Some(1) }])
            .build();
        let db = Client::with_options(options).unwrap().database("unit_test");
        let nonce = "isolated-preview";
        let make_plan = |version, already_isolated| {
            let mut executor = NoTransaction;
            let mut builder = Builder {
                db: &db,
                executor: &mut executor,
                targets: Vec::new(),
                items: Vec::new(),
                fingerprint: vec![nonce.into()],
            };
            let mut row = doc! { "_id": "storage-key", "id": "so-test", "version": version };
            if already_isolated {
                row.insert(isolation::FIELD, "CS-1");
            }
            builder.add("sales_orders", &[row]).unwrap();
            builder.finish(vec!["XS-1".into()])
        };

        let plan = make_plan(1_i64, false);
        assert_ne!(plan.preview.preview_token, make_plan(2, false).preview.preview_token);
        assert_eq!(plan.targets[0].ids, [Bson::String("storage-key".into())]);
        let blocked = make_plan(1, true);
        assert!(blocked.preview.preview_token.is_none());
        assert!(blocked.targets.is_empty());
    }
}

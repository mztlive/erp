use application_core::AuditActor;
use chrono::{DateTime, FixedOffset};
use futures_util::future::try_join_all;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use rust_xlsxwriter::{DocProperties, Format, IgnoreError, Workbook, Worksheet};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::task::spawn_blocking;

use super::excel_style::{
    CellAlign, CellTone, TAB_PRIMARY, TAB_SECONDARY, configure_print_layout, data_cell_format,
    display_width_px, header_slate_format, ignore_number_as_text_cols, quantity_num_format, row_height_px,
};
use super::workbook::{XLSX_MIME, xlsx};
use super::{BusinessTransfers, TransferKind, TransferResult};
use crate::Result;

const MAX_REQUESTS: u64 = 10_000;
const MAX_TASKS: u64 = 2_000;
const MAX_DETAILS: usize = 100_000;
const TASK_SHEET: &str = "开票任务";
const DETAIL_SHEET: &str = "开票申请明细";
const NO_DETAILS: &str = "无可导出的申请明细";

pub(super) struct InvoiceExportSource {
    rows: Vec<Value>,
    scope: Value,
    linked: Option<Vec<Option<Value>>>,
    finance_profiles: Option<Vec<Option<Value>>>,
}

impl BusinessTransfers {
    pub(super) async fn invoice_workbook(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
    ) -> Result<TransferResult> {
        let source = self.invoice_export_source(kind, input, actor, true).await?;
        let authorization = source.authorization()?;
        let row_count = source.rows.len();
        let detail_row_count = source.detail_row_count()?;
        let name = if source.linked.is_some() { "工作台开票任务.xlsx" } else { "开票申请.xlsx" };
        let bytes = spawn_blocking(move || source.render())
            .await
            .map_err(|_| crate::errors::messages::data_transfer::generate_failed())??;
        let mut result = TransferResult::file(name.into(), XLSX_MIME, bytes, authorization)?;
        result.metadata = json!({"row_count": row_count, "detail_row_count": detail_row_count});
        Ok(result)
    }

    pub(super) async fn invoice_export_source(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        reveal: bool,
    ) -> Result<InvoiceExportSource> {
        let tasks = kind == TransferKind::WorkbenchInvoiceExecutionExcel;
        if tasks {
            let (rows, scope, queue_total) =
                self.collect_workbench_tasks(kind, input, actor, MAX_TASKS).await?;
            let mut requests = Vec::with_capacity(rows.len());
            for batch in rows.chunks(8) {
                let reads = batch.iter().map(|row| self.linked_invoice_for_task(row, reveal, actor));
                requests.extend(try_join_all(reads).await?);
            }
            let mut query = input.clone();
            query["page"] = json!(1);
            query["page_size"] = json!(100);
            for key in ["scope_version", "queue_context_id"] {
                query[key] = scope[key].clone();
            }
            self.check_final_scope(kind, &query, actor, Some(queue_total)).await?;
            Ok(InvoiceExportSource { rows, scope, linked: Some(requests), finance_profiles: None })
        } else {
            let (rows, scope) = self.collect_export(kind, input, actor, MAX_REQUESTS).await?;
            let mut profiles = Vec::with_capacity(rows.len());
            for batch in rows.chunks(8) {
                let reads = batch.iter().map(|row| {
                    let id = string(&row["id"]).to_owned();
                    async move {
                        if id.is_empty() {
                            return Ok(None);
                        }
                        self.reader.invoice_request_enrichment(&id, reveal, actor).await
                    }
                });
                profiles.extend(try_join_all(reads).await?);
            }
            let mut query = input.clone();
            query["page"] = json!(1);
            query["page_size"] = json!(100);
            for key in ["scope_version", "queue_context_id"] {
                query[key] = scope[key].clone();
            }
            self.check_final_scope(kind, &query, actor, Some(rows.len() as u64)).await?;
            Ok(InvoiceExportSource { rows, scope, linked: None, finance_profiles: Some(profiles) })
        }
    }

    async fn linked_invoice_for_task(
        &self,
        row: &Value,
        reveal: bool,
        actor: &AuditActor,
    ) -> Result<Option<Value>> {
        let id = invoice_task_id(row)?;
        let request = self
            .reader
            .linked_invoice_request(id, string(&row["receivable_account_id"]), reveal, actor)
            .await?;
        ensure_link(id, request.as_ref())?;
        Ok(request)
    }
}

impl InvoiceExportSource {
    pub(super) fn authorization(&self) -> Result<Value> {
        let mut hash = Sha256::new();
        hash_json(&mut hash, &self.scope)?;
        for (index, row) in self.rows.iter().enumerate() {
            hash_json(&mut hash, row)?;
            if let Some(linked) = &self.linked {
                if let Some(item) = &linked[index] {
                    hash_json(&mut hash, &item["data"])?;
                    hash_json(&mut hash, &item["profile_fingerprint"])?;
                    hash_json(&mut hash, &item["scope_version"])?;
                } else {
                    hash_json(&mut hash, &Value::Null)?;
                }
            } else if let Some(profiles) = &self.finance_profiles {
                if let Some(item) = &profiles[index] {
                    hash_json(&mut hash, &item["profile_fingerprint"])?;
                } else {
                    hash_json(&mut hash, &Value::Null)?;
                }
            }
        }
        Ok(json!({"invoice_export_v2": hex::encode(hash.finalize())}))
    }

    fn detail_row_count(&self) -> Result<usize> {
        let mut count = 0;
        for (request, _) in self.requests_with_profiles() {
            count += lines(request).len().max(1);
            if count > MAX_DETAILS {
                return Err(crate::errors::messages::data_transfer::invoicing_line_exceeded());
            }
        }
        Ok(count)
    }

    fn requests_with_profiles(&self) -> Vec<(&Value, Option<&Value>)> {
        if let Some(linked) = &self.linked {
            linked
                .iter()
                .flatten()
                .map(|item| (&item["data"], item.get("profile").filter(|v| v.is_object())))
                .collect()
        } else {
            self.rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let profile = self
                        .finance_profiles
                        .as_ref()
                        .and_then(|profiles| profiles.get(index))
                        .and_then(Option::as_ref)
                        .and_then(|item| item.get("profile"))
                        .filter(|v| v.is_object());
                    (row, profile)
                })
                .collect()
        }
    }

    fn render(&self) -> Result<Vec<u8>> {
        let mut book = Workbook::new();
        book.set_properties(
            &DocProperties::new()
                .set_title(if self.linked.is_some() { "工作台开票任务" } else { "开票申请明细" })
                .set_author("财务开票"),
        );

        if let Some(linked) = &self.linked {
            let widths = measure_task_widths(&self.rows, linked);
            let sheet = configure_sheet(&mut book, TASK_SHEET, TASK_COLUMNS, &widths, TAB_PRIMARY, 1)?;
            let last_idx = self.rows.len().saturating_sub(1);
            for (index, (task, linked_item)) in self.rows.iter().zip(linked).enumerate() {
                let request = linked_item.as_ref().map(|row| &row["data"]);
                let profile =
                    linked_item.as_ref().and_then(|row| row.get("profile")).filter(|v| v.is_object());
                write_task(
                    sheet,
                    index as u32 + 1,
                    index % 2 == 1,
                    index == last_idx,
                    &widths,
                    task,
                    request,
                    profile,
                )?;
            }
            if !self.rows.is_empty() {
                let last_row = self.rows.len() as u32;
                sheet.autofilter(0, 0, last_row, (TASK_COLUMNS.len() - 1) as u16).map_err(xlsx)?;
                ignore_number_as_text_cols(sheet, 1, last_row, TASK_TEXT_IGNORE_COLS).map_err(xlsx)?;
            }
        }

        let requests = self.requests_with_profiles();
        let (widths, total_detail_rows) = measure_request_widths(&requests);
        let sheet = configure_sheet(&mut book, DETAIL_SHEET, REQUEST_COLUMNS, &widths, TAB_SECONDARY, 2)?;
        let mut index = 1u32;
        for (req_idx, (request, profile)) in requests.iter().enumerate() {
            let rows = lines(request);
            if rows.is_empty() {
                write_request(
                    sheet,
                    index,
                    (index - 1) % 2 == 1,
                    req_idx > 0,
                    index == total_detail_rows,
                    &widths,
                    request,
                    *profile,
                    None,
                )?;
                index += 1;
            } else {
                for (line, data) in rows.iter().enumerate() {
                    write_request(
                        sheet,
                        index,
                        (index - 1) % 2 == 1,
                        req_idx > 0 && line == 0,
                        index == total_detail_rows,
                        &widths,
                        request,
                        *profile,
                        Some((line + 1, data)),
                    )?;
                    index += 1;
                }
            }
        }
        if index > 1 {
            let last_row = index - 1;
            sheet.autofilter(0, 0, last_row, (REQUEST_COLUMNS.len() - 1) as u16).map_err(xlsx)?;
            ignore_number_as_text_cols(sheet, 1, last_row, REQUEST_TEXT_IGNORE_COLS).map_err(xlsx)?;
        }
        book.save_to_buffer().map_err(xlsx)
    }
}

fn invoice_task_id(row: &Value) -> Result<&str> {
    if row["work_item_type"] != "SALES_INVOICE_EXECUTION" {
        return Err(crate::errors::messages::data_transfer::export_task_unsupported());
    }
    row["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(crate::errors::messages::data_transfer::export_task_missing)
}

fn ensure_link(id: &str, request: Option<&Value>) -> Result<()> {
    if request.is_some_and(|request| {
        request["data"]["work_item_id"].as_str() != Some(id) || !request["scope_version"].is_string()
    }) {
        return Err(crate::errors::messages::data_transfer::invoicing_changed());
    }
    Ok(())
}

fn hash_json(hash: &mut Sha256, value: &impl serde::Serialize) -> Result<()> {
    hash.update(
        serde_json::to_vec(value)
            .map_err(|_| crate::errors::messages::data_transfer::export_generate_failed())?,
    );
    hash.update(b"\n");
    Ok(())
}

fn lines(request: &Value) -> &[Value] {
    request["data"]["lines"].as_array().map_or(&[], Vec::as_slice)
}

struct ColumnSpec {
    title: &'static str,
    min_px: u32,
    max_px: u32,
    tone: CellTone,
    align: CellAlign,
}

fn configure_sheet<'a>(
    book: &'a mut Workbook,
    name: &str,
    columns: &[ColumnSpec],
    widths: &[u32],
    tab_color: &str,
    freeze_cols: u16,
) -> Result<&'a mut Worksheet> {
    let sheet = book.add_worksheet();
    sheet.set_name(name).map_err(xlsx)?.set_screen_gridlines(false).set_tab_color(tab_color);
    sheet.set_freeze_panes(1, freeze_cols).map_err(xlsx)?;
    configure_print_layout(sheet, 0, 0).map_err(xlsx)?;
    sheet.set_row_height(0, 30.0).map_err(xlsx)?;

    let last_col = columns.len().saturating_sub(1);
    for (column, (spec, &width)) in columns.iter().zip(widths.iter()).enumerate() {
        let header = header_slate_format(column == 0, column == last_col);
        sheet
            .set_column_width_pixels(column as u16, width)
            .map_err(xlsx)?
            .write_string_with_format(0, column as u16, spec.title, &header)
            .map_err(xlsx)?;
    }
    Ok(sheet)
}

fn update_max_px(max_px: &mut [u32], col: usize, text: &str, extra_px: u32) {
    if !text.is_empty() {
        let w = display_width_px(text).saturating_add(extra_px);
        if w > max_px[col] {
            max_px[col] = w;
        }
    }
}

fn clamp_widths(columns: &[ColumnSpec], raw_max: &[u32]) -> Vec<u32> {
    columns
        .iter()
        .zip(raw_max.iter())
        .map(|(spec, &content)| display_width_px(spec.title).max(content).clamp(spec.min_px, spec.max_px))
        .collect()
}

fn measure_task_widths(rows: &[Value], linked: &[Option<Value>]) -> Vec<u32> {
    let mut raw_max = vec![0u32; TASK_COLUMNS.len()];
    for (task, linked_item) in rows.iter().zip(linked) {
        let request = linked_item.as_ref().map(|row| &row["data"]);
        let profile = linked_item.as_ref().and_then(|row| row.get("profile")).filter(|v| v.is_object());
        let timestamps =
            ["created_at", "due_at", "completed_at", "closed_at"].map(|field| timestamp(&task[field]));
        for (col, text) in [
            string(&task["id"]),
            string(&task["type_label"]),
            string(&task["status_label"]),
            string(&task["priority_label"]),
            string(&task["owner_user"]["display_name"]),
            string(&task["owner_organization"]["display_name"]),
            &timestamps[0],
            &timestamps[1],
            &timestamps[2],
            &timestamps[3],
            request.map_or(NO_DETAILS, |_| "见开票申请明细"),
        ]
        .into_iter()
        .enumerate()
        {
            update_max_px(&mut raw_max, col, text, 0);
        }
        if let Some(request) = request {
            let data = &request["data"];
            for (offset, text) in [
                string(&request["request_no"]),
                string(&request["sales_order_no"]),
                profile_field(request, profile, "customer_name"),
                profile_field(request, profile, "invoice_type"),
                profile_field(request, profile, "tax_point"),
                string(&data["invoice_title"]),
                string(&data["tax_number"]),
                string(&data["seller_name"]),
            ]
            .into_iter()
            .enumerate()
            {
                update_max_px(&mut raw_max, 11 + offset, text, 0);
            }
            for (col, field) in [(19, "amount"), (20, "invoiced_amount"), (21, "remaining_amount")] {
                update_max_px(&mut raw_max, col, string(&request[field]), 18);
            }
            update_max_px(&mut raw_max, 22, string(&request["status_label"]), 0);
            update_max_px(
                &mut raw_max,
                23,
                display_or_fallback(request, profile, "applicant_name", "applicant_user_id"),
                0,
            );
            update_max_px(&mut raw_max, 24, string(&data["reason"]), 0);
        }
    }
    clamp_widths(TASK_COLUMNS, &raw_max)
}

fn measure_request_widths(requests: &[(&Value, Option<&Value>)]) -> (Vec<u32>, u32) {
    let mut raw_max = vec![0u32; REQUEST_COLUMNS.len()];
    let mut total_rows = 0u32;
    for &(request, profile) in requests {
        let data = &request["data"];
        let rows = lines(request);
        let line_count = rows.len().max(1);
        total_rows += line_count as u32;

        let created_at = timestamp(&request["created_at"]);
        for (col, text) in [
            string(&request["work_item_id"]),
            string(&request["request_no"]),
            string(&request["sales_order_no"]),
            profile_field(request, profile, "customer_name"),
            profile_field(request, profile, "contract_no"),
            profile_field(request, profile, "project_name"),
            profile_field(request, profile, "invoice_type"),
            profile_field(request, profile, "tax_point"),
            string(&data["seller_name"]),
            string(&data["seller_tax_number"]),
            profile_field(request, profile, "seller_address"),
            profile_field(request, profile, "seller_telephone"),
            profile_field(request, profile, "seller_bank_name"),
            profile_field(request, profile, "seller_bank_account_number"),
            string(&data["invoice_title"]),
            string(&data["tax_number"]),
            profile_field(request, profile, "buyer_address"),
            profile_field(request, profile, "buyer_telephone"),
            profile_field(request, profile, "buyer_bank_name"),
            profile_field(request, profile, "buyer_bank_account_number"),
            profile_field(request, profile, "buyer_email"),
        ]
        .into_iter()
        .enumerate()
        {
            update_max_px(&mut raw_max, col, text, 0);
        }
        if rows.is_empty() {
            update_max_px(&mut raw_max, 21, string(&data["invoice_content"]), 0);
        } else {
            for line in rows {
                update_max_px(&mut raw_max, 21, string(&line["content"]), 0);
                update_max_px(&mut raw_max, 23, string(&line["quantity"]), 14);
                update_max_px(&mut raw_max, 24, string(&line["unit_price"]), 18);
                update_max_px(&mut raw_max, 25, string(&line["line_amount"]), 18);
            }
        }
        for (col, field) in [(26, "amount"), (27, "invoiced_amount"), (28, "remaining_amount")] {
            update_max_px(&mut raw_max, col, string(&request[field]), 18);
        }
        for (offset, text) in [
            string(&request["status_label"]),
            display_or_fallback(request, profile, "applicant_name", "applicant_user_id"),
            display_or_fallback(request, profile, "handler_name", "handler_user_id"),
            created_at.as_str(),
            string(&data["reason"]),
        ]
        .into_iter()
        .enumerate()
        {
            update_max_px(&mut raw_max, 29 + offset, text, 0);
        }
    }
    (clamp_widths(REQUEST_COLUMNS, &raw_max), total_rows)
}

fn cell_format(
    columns: &[ColumnSpec],
    col: usize,
    tone_override: Option<CellTone>,
    is_alt: bool,
    is_group_start: bool,
    is_last_row: bool,
    num_format: Option<&str>,
) -> Format {
    let spec = &columns[col];
    data_cell_format(
        tone_override.unwrap_or(spec.tone),
        spec.align,
        is_alt,
        is_group_start,
        col == 0,
        col + 1 == columns.len(),
        is_last_row,
        num_format,
    )
}

fn profile_field<'a>(request: &'a Value, profile: Option<&'a Value>, key: &str) -> &'a str {
    profile
        .and_then(|item| item.get(key))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| request.get(key).and_then(Value::as_str).filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

fn display_or_fallback<'a>(
    request: &'a Value,
    profile: Option<&'a Value>,
    name_key: &str,
    id_key: &str,
) -> &'a str {
    let name = profile_field(request, profile, name_key);
    if !name.is_empty() { name } else { string(&request[id_key]) }
}

#[allow(clippy::too_many_arguments)]
fn write_task(
    sheet: &mut Worksheet,
    index: u32,
    is_alt: bool,
    is_last_row: bool,
    widths: &[u32],
    task: &Value,
    request: Option<&Value>,
    profile: Option<&Value>,
) -> Result<()> {
    let timestamps =
        ["created_at", "due_at", "completed_at", "closed_at"].map(|field| timestamp(&task[field]));
    let detail_hint = request.map_or(NO_DETAILS, |_| "见开票申请明细");
    let leading = [
        string(&task["id"]),
        string(&task["type_label"]),
        string(&task["status_label"]),
        string(&task["priority_label"]),
        string(&task["owner_user"]["display_name"]),
        string(&task["owner_organization"]["display_name"]),
        &timestamps[0],
        &timestamps[1],
        &timestamps[2],
        &timestamps[3],
        detail_hint,
    ];

    let mut measure_texts = vec![leading[0], leading[5], leading[10]];
    let mut measure_widths = vec![widths[0], widths[5], widths[10]];

    for (column, text) in leading.into_iter().enumerate() {
        let tone_override = if column == 10 && request.is_none() { Some(CellTone::Muted) } else { None };
        let fmt = cell_format(TASK_COLUMNS, column, tone_override, is_alt, false, is_last_row, None);
        write_styled_text(sheet, index, column as u16, text, &fmt, false)?;
    }

    if let Some(request) = request {
        let data = &request["data"];
        let req_texts = [
            string(&request["request_no"]),
            string(&request["sales_order_no"]),
            profile_field(request, profile, "customer_name"),
            profile_field(request, profile, "invoice_type"),
            profile_field(request, profile, "tax_point"),
            string(&data["invoice_title"]),
            string(&data["tax_number"]),
            string(&data["seller_name"]),
        ];
        for (offset, text) in req_texts.into_iter().enumerate() {
            let col = 11 + offset;
            let fmt = cell_format(TASK_COLUMNS, col, None, is_alt, false, is_last_row, None);
            write_styled_text(sheet, index, col as u16, text, &fmt, false)?;
        }
        for (col, field) in [(19usize, "amount"), (20, "invoiced_amount"), (21, "remaining_amount")] {
            write_styled_decimal(
                sheet,
                index,
                col as u16,
                &request[field],
                Some("#,##0.00"),
                |nf| cell_format(TASK_COLUMNS, col, None, is_alt, false, is_last_row, nf),
                false,
            )?;
        }
        let status = string(&request["status_label"]);
        let applicant = display_or_fallback(request, profile, "applicant_name", "applicant_user_id");
        let reason = string(&data["reason"]);
        for (col, text) in [(22usize, status), (23, applicant), (24, reason)] {
            let fmt = cell_format(TASK_COLUMNS, col, None, is_alt, false, is_last_row, None);
            write_styled_text(sheet, index, col as u16, text, &fmt, false)?;
        }
        measure_texts.extend([req_texts[2], req_texts[5], req_texts[7], reason]);
        measure_widths.extend([widths[13], widths[16], widths[18], widths[24]]);
    }

    let height = row_height_px(&measure_texts, &measure_widths, 28, 19, 10, 180);
    sheet.set_row_height_pixels(index, height).map_err(xlsx)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_request(
    sheet: &mut Worksheet,
    index: u32,
    is_alt: bool,
    is_group_start: bool,
    is_last_row: bool,
    widths: &[u32],
    request: &Value,
    profile: Option<&Value>,
    line: Option<(usize, &Value)>,
) -> Result<()> {
    let data = &request["data"];
    let content = line.map_or(&data["invoice_content"], |(_, line)| &line["content"]);
    let leading = [
        string(&request["work_item_id"]),
        string(&request["request_no"]),
        string(&request["sales_order_no"]),
        profile_field(request, profile, "customer_name"),
        profile_field(request, profile, "contract_no"),
        profile_field(request, profile, "project_name"),
        profile_field(request, profile, "invoice_type"),
        profile_field(request, profile, "tax_point"),
        string(&data["seller_name"]),
        string(&data["seller_tax_number"]),
        profile_field(request, profile, "seller_address"),
        profile_field(request, profile, "seller_telephone"),
        profile_field(request, profile, "seller_bank_name"),
        profile_field(request, profile, "seller_bank_account_number"),
        string(&data["invoice_title"]),
        string(&data["tax_number"]),
        profile_field(request, profile, "buyer_address"),
        profile_field(request, profile, "buyer_telephone"),
        profile_field(request, profile, "buyer_bank_name"),
        profile_field(request, profile, "buyer_bank_account_number"),
        profile_field(request, profile, "buyer_email"),
        string(content),
    ];
    for (column, text) in leading.into_iter().enumerate() {
        let fmt = cell_format(REQUEST_COLUMNS, column, None, is_alt, is_group_start, is_last_row, None);
        write_styled_text(sheet, index, column as u16, text, &fmt, false)?;
    }
    if let Some((line_no, line)) = line {
        let line_no_fmt =
            cell_format(REQUEST_COLUMNS, 22, None, is_alt, is_group_start, is_last_row, Some("0"));
        sheet.write_number_with_format(index, 22, line_no as f64, &line_no_fmt).map_err(xlsx)?;
        write_styled_decimal(
            sheet,
            index,
            23,
            &line["quantity"],
            None,
            |nf| cell_format(REQUEST_COLUMNS, 23, None, is_alt, is_group_start, is_last_row, nf),
            false,
        )?;
        write_styled_decimal(
            sheet,
            index,
            24,
            &line["unit_price"],
            Some("#,##0.0000"),
            |nf| cell_format(REQUEST_COLUMNS, 24, None, is_alt, is_group_start, is_last_row, nf),
            false,
        )?;
        write_styled_decimal(
            sheet,
            index,
            25,
            &line["line_amount"],
            Some("#,##0.00"),
            |nf| cell_format(REQUEST_COLUMNS, 25, None, is_alt, is_group_start, is_last_row, nf),
            false,
        )?;
    }
    if line.is_none_or(|(line_no, _)| line_no == 1) {
        for (col, field) in [(26usize, "amount"), (27, "invoiced_amount"), (28, "remaining_amount")] {
            write_styled_decimal(
                sheet,
                index,
                col as u16,
                &request[field],
                Some("#,##0.00"),
                |nf| cell_format(REQUEST_COLUMNS, col, None, is_alt, is_group_start, is_last_row, nf),
                false,
            )?;
        }
    }
    let created_at = timestamp(&request["created_at"]);
    let reason = string(&data["reason"]);
    let trailing = [
        string(&request["status_label"]),
        display_or_fallback(request, profile, "applicant_name", "applicant_user_id"),
        display_or_fallback(request, profile, "handler_name", "handler_user_id"),
        created_at.as_str(),
        reason,
    ];
    for (offset, text) in trailing.into_iter().enumerate() {
        let col = 29 + offset;
        let fmt = cell_format(REQUEST_COLUMNS, col, None, is_alt, is_group_start, is_last_row, None);
        write_styled_text(sheet, index, col as u16, text, &fmt, false)?;
    }

    let height = row_height_px(
        &[
            leading[3],
            leading[5],
            leading[8],
            leading[10],
            leading[12],
            leading[14],
            leading[16],
            leading[18],
            leading[21],
            reason,
        ],
        &[
            widths[3], widths[5], widths[8], widths[10], widths[12], widths[14], widths[16], widths[18],
            widths[21], widths[33],
        ],
        28,
        19,
        10,
        180,
    );
    sheet.set_row_height_pixels(index, height).map_err(xlsx)?;
    Ok(())
}

pub(super) fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(super) fn timestamp(value: &Value) -> String {
    value.as_i64().and_then(|seconds| DateTime::from_timestamp(seconds, 0)).map_or_else(String::new, |at| {
        let beijing = FixedOffset::east_opt(8 * 3600).expect("UTC+8");
        at.with_timezone(&beijing).format("%Y-%m-%d %H:%M:%S").to_string()
    })
}

pub(super) fn write_styled_text(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    value: &str,
    format: &Format,
    write_empty_blank: bool,
) -> Result<()> {
    if !value.is_empty() {
        sheet.write_string_with_format(row, col, value, format).map_err(xlsx)?;
    } else if write_empty_blank {
        sheet.write_blank(row, col, format).map_err(xlsx)?;
    }
    Ok(())
}

pub(super) fn write_styled_decimal(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    value: &Value,
    num_format: Option<&str>,
    build_format: impl FnOnce(Option<&str>) -> Format,
    write_empty_blank: bool,
) -> Result<()> {
    let text = if value.is_null() { "" } else { string(value) };
    if text.is_empty() {
        if write_empty_blank {
            sheet.write_blank(row, col, &build_format(None)).map_err(xlsx)?;
        }
        return Ok(());
    }
    let decimal = text
        .parse::<Decimal>()
        .map_err(|_| crate::errors::messages::data_transfer::export_amount_invalid())?;
    let normalized = decimal.normalize();
    // Excel 只保留 15 位有效数字；超限时保留完整的十进制文本，并抑制绿色三角提示。
    if normalized.mantissa().unsigned_abs() < 1_000_000_000_000_000
        && let Some(number) = normalized.to_f64()
        && number.is_finite()
    {
        let pattern = num_format.unwrap_or_else(|| quantity_num_format(normalized.scale()));
        sheet.write_number_with_format(row, col, number, &build_format(Some(pattern))).map_err(xlsx)?;
    } else {
        sheet.write_string_with_format(row, col, text, &build_format(None)).map_err(xlsx)?;
        sheet.ignore_error(row, col, IgnoreError::NumberStoredAsText).map_err(xlsx)?;
    }
    Ok(())
}

const TASK_TEXT_IGNORE_COLS: &[u16] = &[0, 11, 12, 17];
const REQUEST_TEXT_IGNORE_COLS: &[u16] = &[0, 1, 2, 4, 9, 11, 13, 15, 17, 19];

const TASK_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        title: "工作项 ID",
        min_px: 120,
        max_px: 240,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "任务类型",
        min_px: 100,
        max_px: 160,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "任务状态",
        min_px: 90,
        max_px: 140,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "优先级", min_px: 76, max_px: 110, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "处理人", min_px: 96, max_px: 160, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "责任组织", min_px: 120, max_px: 200, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "创建时间（北京时间）",
        min_px: 162,
        max_px: 176,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "截止时间（北京时间）",
        min_px: 162,
        max_px: 176,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "完成时间（北京时间）",
        min_px: 162,
        max_px: 176,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "关闭时间（北京时间）",
        min_px: 162,
        max_px: 176,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "开票申请明细",
        min_px: 132,
        max_px: 170,
        tone: CellTone::LinkHint,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "关联申请单号",
        min_px: 120,
        max_px: 200,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "来源销售单号",
        min_px: 120,
        max_px: 200,
        tone: CellTone::Body,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "客户名称",
        min_px: 150,
        max_px: 260,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "开票类型",
        min_px: 120,
        max_px: 170,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "约定税点", min_px: 84, max_px: 110, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "购方名称（发票抬头）",
        min_px: 170,
        max_px: 280,
        tone: CellTone::Body,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方纳税人识别号",
        min_px: 160,
        max_px: 230,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销方名称", min_px: 150, max_px: 260, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "申请金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "已开票金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "待开票金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "申请状态", min_px: 90, max_px: 140, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "申请人", min_px: 90, max_px: 150, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "申请事由", min_px: 160, max_px: 320, tone: CellTone::Muted, align: CellAlign::Left
    },
];

const REQUEST_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        title: "工作项 ID",
        min_px: 105,
        max_px: 220,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "申请单号",
        min_px: 120,
        max_px: 200,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销售单号", min_px: 110, max_px: 200, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "客户名称",
        min_px: 140,
        max_px: 260,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "合同编号", min_px: 110, max_px: 200, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "项目名称", min_px: 120, max_px: 240, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "开票类型",
        min_px: 110,
        max_px: 170,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "约定税点", min_px: 84, max_px: 110, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "销方名称", min_px: 140, max_px: 260, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "销方纳税人识别号",
        min_px: 150,
        max_px: 225,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销方注册地址",
        min_px: 140,
        max_px: 280,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销方联系电话",
        min_px: 120,
        max_px: 175,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销方开户银行",
        min_px: 140,
        max_px: 250,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "销方银行账号",
        min_px: 155,
        max_px: 235,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方名称（发票抬头）",
        min_px: 165,
        max_px: 280,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方纳税人识别号",
        min_px: 150,
        max_px: 225,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方注册地址",
        min_px: 140,
        max_px: 280,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方联系电话",
        min_px: 120,
        max_px: 175,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方开户银行",
        min_px: 140,
        max_px: 250,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方银行账号",
        min_px: 155,
        max_px: 235,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "购方收票邮箱",
        min_px: 140,
        max_px: 240,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "开票内容",
        min_px: 150,
        max_px: 300,
        tone: CellTone::Primary,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "明细序号", min_px: 84, max_px: 98, tone: CellTone::Muted, align: CellAlign::Center
    },
    ColumnSpec { title: "数量", min_px: 96, max_px: 140, tone: CellTone::Body, align: CellAlign::Right },
    ColumnSpec {
        title: "含税单价", min_px: 116, max_px: 160, tone: CellTone::Body, align: CellAlign::Right
    },
    ColumnSpec {
        title: "明细含税金额",
        min_px: 124,
        max_px: 170,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "申请金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "已开票金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "待开票金额（元）",
        min_px: 124,
        max_px: 170,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "申请状态", min_px: 90, max_px: 140, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "申请人", min_px: 90, max_px: 150, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "开票处理人",
        min_px: 96,
        max_px: 150,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "申请时间（北京时间）",
        min_px: 162,
        max_px: 176,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "申请事由（备注参考）",
        min_px: 165,
        max_px: 320,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
];

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use zip::ZipArchive;

    use super::*;

    fn workbook_file(bytes: &[u8], path: &str) -> String {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name(path).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    fn request() -> Value {
        json!({"id":"invoice", "work_item_id":"task-1", "request_no":"KP-001",
        "sales_order_no":"SO-1", "amount":"50.00", "invoiced_amount":"10.00",
        "remaining_amount":"40.00", "status_label":"待开票",
        "applicant_user_id":"u-app", "handler_user_id":"u-han",
        "data":{"invoice_title":"=DO_NOT_RUN()", "tax_number":"001234567890123456",
            "seller_name":"销方甲", "seller_tax_number":"0099", "invoice_content":"不重复旧内容",
            "reason":"按合同首期开票",
            "lines":[
                {"content":"项目甲","quantity":"2","unit_price":"12.40","line_amount":"24.80"},
                {"content":"项目乙","quantity":"1","unit_price":"25.20","line_amount":"25.20"}
            ]}})
    }

    fn profile() -> Value {
        json!({
            "customer_name": "测试客户有限公司",
            "contract_no": "HT-2026-001",
            "project_name": "年度采购项目",
            "invoice_type": "增值税专用发票",
            "tax_point": "13%",
            "seller_address": "广州市天河区华夏路28号",
            "seller_telephone": "15360055429",
            "seller_bank_name": "招商银行广州淘金支行",
            "seller_bank_account_number": "00120924765010000",
            "buyer_address": "深圳市南山区科技园1号",
            "buyer_telephone": "0755-88889999",
            "buyer_bank_name": "工商银行深圳支行",
            "buyer_bank_account_number": "0062220210011234567",
            "buyer_email": "billing@example.com",
            "applicant_name": "张三",
            "handler_name": "李四"
        })
    }

    fn workbench() -> InvoiceExportSource {
        InvoiceExportSource {
            rows: vec![task("task-1"), task("task-without-details")],
            scope: json!({"scope_version":"queue-version", "queue_context_id":"queue-context"}),
            linked: Some(vec![
                Some(json!({
                    "data": request(),
                    "profile": profile(),
                    "profile_fingerprint": {"invoice_type": "增值税专用发票", "tax_point": "13%", "buyer_bank_version": 2},
                    "scope_version": "request-version"
                })),
                None,
            ]),
            finance_profiles: None,
        }
    }

    fn task(id: &str) -> Value {
        json!({"id":id, "work_item_type":"SALES_INVOICE_EXECUTION", "status":"OPEN",
            "business_object_id":"do-not-export-without-request-read", "created_at":0})
    }

    #[test]
    fn workbench_keeps_every_task_and_emits_full_invoicing_details() {
        let source = workbench();
        assert_eq!(source.detail_row_count().unwrap(), 2);
        let bytes = source.render().unwrap();
        let workbook = workbook_file(&bytes, "xl/workbook.xml");
        assert!(workbook.contains(TASK_SHEET) && workbook.contains(DETAIL_SHEET));
        let tasks = workbook_file(&bytes, "xl/worksheets/sheet1.xml");
        let details = workbook_file(&bytes, "xl/worksheets/sheet2.xml");
        assert_eq!(row_count(&tasks), 3);
        assert_eq!(row_count(&details), 3);
        // 第 26 列(Z)为明细含税金额，第 27-29 列(AA/AB/AC)仅首行写入申请/已开/待开金额，次行留空防止 SUM 重复累计。
        assert!(details.contains(r#"r="Z2" s=""#) && details.contains(">24.8<"));
        assert!(details.contains(r#"r="AA2" s=""#) && details.contains(">50<"));
        assert!(details.contains(r#"r="AC2" s=""#) && details.contains(">40<"));
        assert!(!details.contains(r#"r="AA3""#));
        assert!(!details.contains(r#"r="AC3""#));
        for sheet in [&tasks, &details] {
            assert!(!sheet.contains("<f>") && !sheet.contains("<f "));
        }
        let strings = workbook_file(&bytes, "xl/sharedStrings.xml");
        for expected in [
            "task-without-details",
            NO_DETAILS,
            "=DO_NOT_RUN()",
            "001234567890123456",
            "增值税专用发票",
            "13%",
            "测试客户有限公司",
            "HT-2026-001",
            "年度采购项目",
            "00120924765010000",
            "0062220210011234567",
            "billing@example.com",
            "张三",
            "李四",
        ] {
            assert!(strings.contains(expected), "missing expected string: {expected}");
        }
        assert!(!strings.contains("不重复旧内容"));
        assert!(!strings.contains("do-not-export-without-request-read"));
    }

    #[test]
    fn finance_uses_shared_detail_columns_and_does_not_invent_legacy_values() {
        let source = InvoiceExportSource {
            rows: vec![json!({"id":"legacy", "amount":"1234567890123456.00",
                "data":{"invoice_title":"历史购方", "tax_number":"0011", "invoice_content":"历史内容"}})],
            scope: json!({"scope_version":"finance-scope"}),
            linked: None,
            finance_profiles: Some(vec![None]),
        };
        assert_eq!(source.detail_row_count().unwrap(), 1);
        let bytes = source.render().unwrap();
        let workbook = workbook_file(&bytes, "xl/workbook.xml");
        assert!(workbook.contains(DETAIL_SHEET) && !workbook.contains(TASK_SHEET));
        let sheet = workbook_file(&bytes, "xl/worksheets/sheet1.xml");
        assert_eq!(row_count(&sheet), 2);
        // 缺少销售单/主体档案/明细行时对应单元格留空，不编造历史值。
        for blank in ["D2", "E2", "G2", "H2", "I2", "J2", "W2", "X2", "Y2", "Z2"] {
            assert!(!sheet.contains(&format!(r#"r="{blank}""#)), "unexpected value at {blank}");
        }
        let strings = workbook_file(&bytes, "xl/sharedStrings.xml");
        assert!(strings.contains("历史内容") && strings.contains("1234567890123456.00"));
    }

    fn row_count(sheet: &str) -> usize {
        sheet.matches("<row ").count()
    }

    #[test]
    fn linked_request_must_match_exact_work_item_and_result_detects_revocation_and_profile_change() {
        let mut source = workbench();
        let baseline = source.authorization().unwrap();
        {
            let link = &source.linked.as_ref().unwrap()[0];
            assert!(ensure_link("task-1", link.as_ref()).is_ok());
            assert!(ensure_link("another-task", link.as_ref()).is_err());
        }
        assert!(ensure_link("task-1", None).is_ok());
        assert!(invoice_task_id(&json!({"id":"task", "work_item_type":"DOCUMENT_APPROVAL"})).is_err());

        // 明文 profile 不进入授权摘要，保证 execute(reveal=true) 与 authorize_result(reveal=false) 一致。
        source.linked.as_mut().unwrap()[0].as_mut().unwrap()["profile"] = json!({});
        assert_eq!(baseline, source.authorization().unwrap());

        // 档案指纹或授权范围任一变化即失效。
        source.linked.as_mut().unwrap()[0].as_mut().unwrap()["profile_fingerprint"]["buyer_bank_version"] =
            json!(3);
        assert_ne!(baseline, source.authorization().unwrap());
        source.linked.as_mut().unwrap()[0].as_mut().unwrap()["scope_version"] =
            json!("changed-authorization");
        assert_ne!(baseline, source.authorization().unwrap());
        source.linked.as_mut().unwrap()[0] = None;
        assert_ne!(baseline, source.authorization().unwrap());
        assert_eq!(source.rows.len(), 2);
    }

    #[test]
    fn invoice_workbook_applies_executive_slate_style_exact_quantity_scale_and_print_layout() {
        let mut source = workbench();
        source.linked.as_mut().unwrap()[0].as_mut().unwrap()["data"]["data"]["lines"][1]["quantity"] =
            json!("1.50");
        let bytes = source.render().unwrap();

        let styles = workbook_file(&bytes, "xl/styles.xml");
        assert!(styles.contains("微软雅黑"));
        assert!(styles.contains("243B53"));
        assert!(styles.contains("F8FAFC"));
        assert!(styles.contains("#,##0.00\""));
        assert!(styles.contains("#,##0.0000\""));
        assert!(styles.contains("#,##0\""));
        assert!(styles.contains("#,##0.0\""));
        assert!(!styles.contains("0.######"));

        let workbook = workbook_file(&bytes, "xl/workbook.xml");
        assert!(workbook.contains("_xlnm.Print_Titles"));

        let tasks = workbook_file(&bytes, "xl/worksheets/sheet1.xml");
        let details = workbook_file(&bytes, "xl/worksheets/sheet2.xml");
        assert!(tasks.contains("1E3A5F"));
        assert!(details.contains("0F766E"));
        for xml in [&tasks, &details] {
            assert!(xml.contains(r#"showGridLines="0""#));
            assert!(xml.contains(r#"numberStoredAsText="1""#));
            assert!(xml.contains(r#"orientation="landscape""#));
            assert!(xml.contains(r#"paperSize="9""#));
            assert!(xml.contains(r#"fitToPage="1""#));
            assert!(xml.contains("<autoFilter"));
            assert!(!xml.contains("<f>") && !xml.contains("<f "));
        }
    }
}

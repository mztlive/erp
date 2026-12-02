use application_core::AuditActor;
use futures_util::future::try_join_all;
use rust_xlsxwriter::{DocProperties, Format, Workbook, Worksheet};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::task::spawn_blocking;

use super::excel_style::{
    CellAlign, CellTone, TAB_PRIMARY, TAB_SECONDARY, configure_print_layout, data_cell_format,
    display_width_px, header_slate_format, ignore_number_as_text_cols, row_height_px,
};
use super::invoice_export::{string, timestamp, write_styled_decimal, write_styled_text};
use super::workbook::{XLSX_MIME, xlsx};
use super::{BusinessTransfers, TransferKind, TransferResult};
use crate::{Error, Result};

const MAX_PAYMENT_TASKS: u64 = 500;
const MAX_PAYMENT_LINES: usize = 50_000;
const PAYMENT_SHEET: &str = "待执行采购付款";
const LINE_SHEET: &str = "采购付款明细";

pub(super) struct PaymentExportSource {
    tasks: Vec<Value>,
    details: Vec<Value>,
    scope: Value,
}

impl BusinessTransfers {
    pub(super) async fn payment_workbook(&self, input: &Value, actor: &AuditActor) -> Result<TransferResult> {
        let source = self.payment_export_source(input, actor, true).await?;
        let authorization = source.authorization()?;
        let row_count = source.tasks.len();
        let detail_row_count = source.detail_row_count()?;
        let bytes = spawn_blocking(move || source.render())
            .await
            .map_err(|_| crate::errors::messages::data_transfer::generate_failed())??;
        let mut result = TransferResult::file("工作台付款任务.xlsx".into(), XLSX_MIME, bytes, authorization)?;
        result.metadata = json!({"row_count": row_count, "detail_row_count": detail_row_count});
        Ok(result)
    }

    pub(super) async fn payment_export_source(
        &self,
        input: &Value,
        actor: &AuditActor,
        reveal: bool,
    ) -> Result<PaymentExportSource> {
        let (tasks, scope, queue_total) = self
            .collect_workbench_tasks(
                TransferKind::WorkbenchPaymentExecutionExcel,
                input,
                actor,
                MAX_PAYMENT_TASKS,
            )
            .await?;
        if tasks.is_empty() {
            return Err(crate::errors::messages::data_transfer::export_payment_invalid());
        }

        let mut details = Vec::with_capacity(tasks.len());
        for batch in tasks.chunks(4) {
            let reads = batch.iter().map(|task| self.payment_detail_for_task(task, reveal, actor));
            details.extend(try_join_all(reads).await?);
        }

        let mut query = input.clone();
        query["page"] = json!(1);
        query["page_size"] = json!(100);
        for key in ["scope_version", "queue_context_id"] {
            query[key] = scope[key].clone();
        }
        self.check_final_scope(
            TransferKind::WorkbenchPaymentExecutionExcel,
            &query,
            actor,
            Some(queue_total),
        )
        .await?;
        Ok(PaymentExportSource { tasks, details, scope })
    }

    async fn payment_detail_for_task(&self, task: &Value, reveal: bool, actor: &AuditActor) -> Result<Value> {
        let task_id = payment_task_id(task)?;
        let detail = self.reader.payment_task_detail(task, reveal, actor).await?;
        ensure_payment_detail(task_id, task, &detail, reveal)?;
        Ok(detail)
    }
}

impl PaymentExportSource {
    pub(super) fn authorization(&self) -> Result<Value> {
        let mut hash = Sha256::new();
        hash_json(&mut hash, &self.scope)?;
        for (task, detail) in self.tasks.iter().zip(&self.details) {
            hash_json(&mut hash, task)?;
            hash_json(&mut hash, &detail["fingerprint"])?;
        }
        Ok(json!({"payment_export_v1": hex::encode(hash.finalize())}))
    }

    fn detail_row_count(&self) -> Result<usize> {
        let mut count = 0;
        for detail in &self.details {
            let lines = payment_lines(detail);
            count += lines.len();
            if count > MAX_PAYMENT_LINES {
                return Err(crate::errors::messages::data_transfer::payment_line_exceeded());
            }
        }
        Ok(count)
    }

    fn render(&self) -> Result<Vec<u8>> {
        let mut book = Workbook::new();
        book.set_properties(&DocProperties::new().set_title("工作台付款任务").set_author("采购付款"));

        let payment_widths = measure_payment_widths(&self.tasks, &self.details);
        let sheet =
            configure_sheet(&mut book, PAYMENT_SHEET, PAYMENT_COLUMNS, &payment_widths, TAB_PRIMARY, 1)?;
        let last_task_idx = self.tasks.len().saturating_sub(1);
        for (index, (task, detail)) in self.tasks.iter().zip(&self.details).enumerate() {
            write_payment_row(
                sheet,
                index as u32 + 1,
                index % 2 == 1,
                index == last_task_idx,
                &payment_widths,
                task,
                detail,
            )?;
        }
        if !self.tasks.is_empty() {
            let last_row = self.tasks.len() as u32;
            sheet.autofilter(0, 0, last_row, (PAYMENT_COLUMNS.len() - 1) as u16).map_err(xlsx)?;
            ignore_number_as_text_cols(sheet, 1, last_row, PAYMENT_TEXT_IGNORE_COLS).map_err(xlsx)?;
        }

        let (line_widths, total_line_rows) = measure_line_widths(&self.details);
        let line_sheet =
            configure_sheet(&mut book, LINE_SHEET, LINE_COLUMNS, &line_widths, TAB_SECONDARY, 2)?;
        let mut row_index = 1u32;
        for (detail_idx, detail) in self.details.iter().enumerate() {
            for (line_idx, line) in payment_lines(detail).iter().enumerate() {
                write_payment_line_row(
                    line_sheet,
                    row_index,
                    (row_index - 1) % 2 == 1,
                    detail_idx > 0 && line_idx == 0,
                    row_index == total_line_rows,
                    &line_widths,
                    detail,
                    line,
                )?;
                row_index += 1;
            }
        }
        if row_index > 1 {
            let last_row = row_index - 1;
            line_sheet.autofilter(0, 0, last_row, (LINE_COLUMNS.len() - 1) as u16).map_err(xlsx)?;
            ignore_number_as_text_cols(line_sheet, 1, last_row, LINE_TEXT_IGNORE_COLS).map_err(xlsx)?;
        }
        book.save_to_buffer().map_err(xlsx)
    }
}

fn payment_task_id(task: &Value) -> Result<&str> {
    if task["work_item_type"] != "SUPPLIER_PAYMENT_EXECUTION"
        || task["business_object_type"] != "purchase_payment_request"
    {
        return Err(crate::errors::messages::data_transfer::export_payment_unsupported());
    }
    task["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(crate::errors::messages::data_transfer::export_task_missing)
}

fn ensure_payment_detail(task_id: &str, task: &Value, detail: &Value, reveal: bool) -> Result<()> {
    let request = &detail["request"];
    if request["work_item_id"].as_str() != Some(task_id)
        || request["id"].as_str() != task["business_object_id"].as_str()
        || !detail["fingerprint"].is_object()
    {
        return Err(crate::errors::messages::data_transfer::payment_task_changed());
    }
    let is_bank = request["execution_method_type"].as_str() == Some("bank_transfer");
    if reveal && is_bank {
        let recipient = &detail["recipient"];
        if string(&recipient["account_number"]).is_empty()
            || string(&recipient["account_name"]).is_empty()
            || string(&recipient["bank_name"]).is_empty()
        {
            return Err(Error::ConflictError(crate::errors::formatting::data_transfer!(
                collection_missing,
                string(&request["request_no"])
            )));
        }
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

fn payment_lines(detail: &Value) -> &[Value] {
    detail["lines"].as_array().map_or(&[], Vec::as_slice)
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

fn payment_row_fields<'a>(task: &'a Value, detail: &'a Value) -> ([&'a str; 6], [&'a str; 14], String) {
    let req = &detail["request"];
    let recipient = &detail["recipient"];
    let payer_bank = &detail["payer_bank"];
    let is_bank = req["execution_method_type"].as_str() == Some("bank_transfer");

    let payer_bank_name = if is_bank { string(&payer_bank["bank_name"]) } else { "不适用" };
    let payer_bank_account = if is_bank { string(&payer_bank["account_number"]) } else { "不适用" };
    let payee_name = if is_bank { string(&recipient["account_name"]) } else { string(&req["supplier_name"]) };
    let payee_account = if is_bank { string(&recipient["account_number"]) } else { "不适用" };
    let payee_bank = if is_bank { string(&recipient["bank_name"]) } else { "不适用" };
    let payee_branch = if is_bank { string(&recipient["bank_branch_name"]) } else { "不适用" };
    let payee_routing = if is_bank {
        let routing = string(&recipient["bank_routing_number"]);
        if routing.is_empty() { "未填写" } else { routing }
    } else {
        "不适用"
    };
    let deposit_ref = if is_bank { "不适用" } else { string(&req["deposit_account_ref"]) };
    let due_at = timestamp(&task["due_at"]);

    let leading = [
        string(&req["request_no"]),
        string(&req["status_label"]),
        string(&req["execution_method_label"]),
        string(&req["payer_party_name"]),
        payer_bank_name,
        payer_bank_account,
    ];
    let trailing = [
        string(&req["desired_payment_date"]),
        payee_name,
        payee_account,
        payee_bank,
        payee_branch,
        payee_routing,
        deposit_ref,
        string(&req["supplier_name"]),
        string(&req["payment_terms_summary"]),
        string(&req["purchase_orders_summary"]),
        string(&req["reason"]),
        string(&req["applicant_name"]),
        string(&task["owner_user"]["display_name"]),
        string(&task["priority_label"]),
    ];
    (leading, trailing, due_at)
}

fn measure_payment_widths(tasks: &[Value], details: &[Value]) -> Vec<u32> {
    let mut raw_max = vec![0u32; PAYMENT_COLUMNS.len()];
    for (task, detail) in tasks.iter().zip(details) {
        let req = &detail["request"];
        let (leading, trailing, due_at) = payment_row_fields(task, detail);
        for (col, text) in leading.into_iter().enumerate() {
            update_max_px(&mut raw_max, col, text, 0);
        }
        for (col, value) in [
            (6, &req["remaining_amount"]),
            (7, &req["total_amount"]),
            (8, &req["paid_amount"]),
            (9, &req["closed_amount"]),
            (10, &req["used_credit_amount"]),
            (11, &detail["available_credit_amount"]),
        ] {
            update_max_px(&mut raw_max, col, string(value), 18);
        }
        for (offset, text) in trailing.into_iter().enumerate() {
            update_max_px(&mut raw_max, 12 + offset, text, 0);
        }
        update_max_px(&mut raw_max, 26, due_at.as_str(), 0);
    }
    clamp_widths(PAYMENT_COLUMNS, &raw_max)
}

fn measure_line_widths(details: &[Value]) -> (Vec<u32>, u32) {
    let mut raw_max = vec![0u32; LINE_COLUMNS.len()];
    let mut total_rows = 0u32;
    for detail in details {
        let req = &detail["request"];
        for line in payment_lines(detail) {
            total_rows += 1;
            for (col, text) in [
                string(&req["request_no"]),
                string(&line["purchase_no"]),
                string(&req["payer_party_name"]),
                string(&req["supplier_name"]),
                string(&req["execution_method_label"]),
                string(&line["payment_term_name"]),
            ]
            .into_iter()
            .enumerate()
            {
                update_max_px(&mut raw_max, col, text, 0);
            }
            for (col, field) in [
                (6, "remaining_amount"),
                (7, "requested_amount"),
                (8, "paid_amount"),
                (9, "closed_amount"),
                (10, "current_gross_total"),
                (11, "current_settled_total"),
                (12, "current_open_total"),
            ] {
                update_max_px(&mut raw_max, col, string(&line[field]), 18);
            }
            for (offset, text) in [
                string(&line["receiving_progress_label"]),
                string(&line["sales_order_nos"]),
                string(&line["customer_names"]),
                string(&line["purchase_summary"]),
            ]
            .into_iter()
            .enumerate()
            {
                update_max_px(&mut raw_max, 13 + offset, text, 0);
            }
        }
    }
    (clamp_widths(LINE_COLUMNS, &raw_max), total_rows)
}

fn cell_format(
    columns: &[ColumnSpec],
    col: usize,
    is_alt: bool,
    is_group_start: bool,
    is_last_row: bool,
    num_format: Option<&str>,
) -> Format {
    let spec = &columns[col];
    data_cell_format(
        spec.tone,
        spec.align,
        is_alt,
        is_group_start,
        col == 0,
        col + 1 == columns.len(),
        is_last_row,
        num_format,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_payment_row(
    sheet: &mut Worksheet,
    row: u32,
    is_alt: bool,
    is_last_row: bool,
    widths: &[u32],
    task: &Value,
    detail: &Value,
) -> Result<()> {
    let req = &detail["request"];
    let (leading, trailing, due_at) = payment_row_fields(task, detail);

    for (col, text) in leading.into_iter().enumerate() {
        let fmt = cell_format(PAYMENT_COLUMNS, col, is_alt, false, is_last_row, None);
        write_styled_text(sheet, row, col as u16, text, &fmt, true)?;
    }

    for (col, value) in [
        (6usize, &req["remaining_amount"]),
        (7, &req["total_amount"]),
        (8, &req["paid_amount"]),
        (9, &req["closed_amount"]),
        (10, &req["used_credit_amount"]),
        (11, &detail["available_credit_amount"]),
    ] {
        write_styled_decimal(
            sheet,
            row,
            col as u16,
            value,
            Some("#,##0.00"),
            |nf| cell_format(PAYMENT_COLUMNS, col, is_alt, false, is_last_row, nf),
            true,
        )?;
    }

    for (offset, text) in trailing.into_iter().enumerate() {
        let col = 12 + offset;
        let fmt = cell_format(PAYMENT_COLUMNS, col, is_alt, false, is_last_row, None);
        write_styled_text(sheet, row, col as u16, text, &fmt, true)?;
    }
    let due_fmt = cell_format(PAYMENT_COLUMNS, 26, is_alt, false, is_last_row, None);
    write_styled_text(sheet, row, 26, due_at.as_str(), &due_fmt, true)?;

    let height = row_height_px(
        &[
            leading[3],
            leading[4],
            trailing[1],
            trailing[3],
            trailing[4],
            trailing[7],
            trailing[8],
            trailing[9],
            trailing[10],
        ],
        &[
            widths[3], widths[4], widths[13], widths[15], widths[16], widths[19], widths[20], widths[21],
            widths[22],
        ],
        28,
        19,
        10,
        180,
    );
    sheet.set_row_height_pixels(row, height).map_err(xlsx)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_payment_line_row(
    sheet: &mut Worksheet,
    row: u32,
    is_alt: bool,
    is_group_start: bool,
    is_last_row: bool,
    widths: &[u32],
    detail: &Value,
    line: &Value,
) -> Result<()> {
    let req = &detail["request"];
    let leading = [
        string(&req["request_no"]),
        string(&line["purchase_no"]),
        string(&req["payer_party_name"]),
        string(&req["supplier_name"]),
        string(&req["execution_method_label"]),
        string(&line["payment_term_name"]),
    ];
    for (col, text) in leading.into_iter().enumerate() {
        let fmt = cell_format(LINE_COLUMNS, col, is_alt, is_group_start, is_last_row, None);
        write_styled_text(sheet, row, col as u16, text, &fmt, true)?;
    }
    for (col, field) in [
        (6usize, "remaining_amount"),
        (7, "requested_amount"),
        (8, "paid_amount"),
        (9, "closed_amount"),
        (10, "current_gross_total"),
        (11, "current_settled_total"),
        (12, "current_open_total"),
    ] {
        write_styled_decimal(
            sheet,
            row,
            col as u16,
            &line[field],
            Some("#,##0.00"),
            |nf| cell_format(LINE_COLUMNS, col, is_alt, is_group_start, is_last_row, nf),
            true,
        )?;
    }

    let trailing = [
        string(&line["receiving_progress_label"]),
        string(&line["sales_order_nos"]),
        string(&line["customer_names"]),
        string(&line["purchase_summary"]),
    ];
    for (offset, text) in trailing.into_iter().enumerate() {
        let col = 13 + offset;
        let fmt = cell_format(LINE_COLUMNS, col, is_alt, is_group_start, is_last_row, None);
        write_styled_text(sheet, row, col as u16, text, &fmt, true)?;
    }

    let height = row_height_px(
        &[leading[2], leading[3], leading[5], trailing[1], trailing[2], trailing[3]],
        &[widths[2], widths[3], widths[5], widths[14], widths[15], widths[16]],
        28,
        19,
        10,
        180,
    );
    sheet.set_row_height_pixels(row, height).map_err(xlsx)?;
    Ok(())
}

const PAYMENT_TEXT_IGNORE_COLS: &[u16] = &[0, 5, 14, 17, 18, 21];
const LINE_TEXT_IGNORE_COLS: &[u16] = &[0, 1, 14];

const PAYMENT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        title: "付款申请号",
        min_px: 130,
        max_px: 210,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "申请状态",
        min_px: 88,
        max_px: 130,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "付款方式",
        min_px: 105,
        max_px: 150,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "付款主体公司名称",
        min_px: 160,
        max_px: 260,
        tone: CellTone::Body,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "我方付款开户行",
        min_px: 150,
        max_px: 260,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "我方付款账号",
        min_px: 155,
        max_px: 230,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "本次待付金额（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "申请金额（元）",
        min_px: 124,
        max_px: 165,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "已付金额（元）",
        min_px: 124,
        max_px: 165,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "已关闭金额（元）",
        min_px: 124,
        max_px: 165,
        tone: CellTone::Muted,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "本申请已用留抵（元）",
        min_px: 142,
        max_px: 180,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "供应商可用留抵（元）",
        min_px: 142,
        max_px: 180,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "希望付款日",
        min_px: 108,
        max_px: 130,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "收款人全称（户名）",
        min_px: 160,
        max_px: 260,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "收款银行账号",
        min_px: 165,
        max_px: 240,
        tone: CellTone::Primary,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "开户银行", min_px: 130, max_px: 220, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "开户支行", min_px: 140, max_px: 240, tone: CellTone::Muted, align: CellAlign::Left
    },
    ColumnSpec {
        title: "联行号", min_px: 120, max_px: 180, tone: CellTone::Muted, align: CellAlign::Left
    },
    ColumnSpec {
        title: "预存款账户编号",
        min_px: 130,
        max_px: 200,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "供应商名称",
        min_px: 150,
        max_px: 260,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "付款账期", min_px: 120, max_px: 210, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "来源采购单",
        min_px: 140,
        max_px: 240,
        tone: CellTone::Primary,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "申请说明（汇款备注参考）",
        min_px: 180,
        max_px: 320,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "申请人", min_px: 88, max_px: 140, tone: CellTone::Body, align: CellAlign::Center
    },
    ColumnSpec {
        title: "当前处理人",
        min_px: 96,
        max_px: 140,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "任务优先级",
        min_px: 92,
        max_px: 120,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "任务截止时间（北京时间）",
        min_px: 165,
        max_px: 180,
        tone: CellTone::Muted,
        align: CellAlign::Center,
    },
];

const LINE_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        title: "付款申请号",
        min_px: 130,
        max_px: 210,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "来源采购单号",
        min_px: 130,
        max_px: 210,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "付款主体公司名称",
        min_px: 160,
        max_px: 260,
        tone: CellTone::Body,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "供应商名称",
        min_px: 150,
        max_px: 260,
        tone: CellTone::Primary,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "付款方式",
        min_px: 105,
        max_px: 150,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "付款账期", min_px: 110, max_px: 200, tone: CellTone::Body, align: CellAlign::Left
    },
    ColumnSpec {
        title: "本行待付金额（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "本行申请金额（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "本行已付金额（元）",
        min_px: 125,
        max_px: 165,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "本行已关闭金额（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::Muted,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "采购应付总额（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "采购累计已付（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::Body,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "采购当前未付（元）",
        min_px: 135,
        max_px: 175,
        tone: CellTone::PrimaryBold,
        align: CellAlign::Right,
    },
    ColumnSpec {
        title: "收货/履约进度",
        min_px: 115,
        max_px: 160,
        tone: CellTone::Body,
        align: CellAlign::Center,
    },
    ColumnSpec {
        title: "关联销售单号",
        min_px: 120,
        max_px: 210,
        tone: CellTone::Muted,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "关联客户名称",
        min_px: 130,
        max_px: 240,
        tone: CellTone::Body,
        align: CellAlign::Left,
    },
    ColumnSpec {
        title: "采购商品/费用摘要",
        min_px: 180,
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

    fn bank_task() -> Value {
        json!({
            "id": "wi-pay-1",
            "work_item_type": "SUPPLIER_PAYMENT_EXECUTION",
            "business_object_type": "purchase_payment_request",
            "business_object_id": "ppr-1",
            "task_version": 3,
            "priority_label": "高",
            "owner_user": {"display_name": "出纳甲"},
            "due_at": 1_760_000_000
        })
    }

    fn deposit_task() -> Value {
        json!({
            "id": "wi-pay-2",
            "work_item_type": "SUPPLIER_PAYMENT_EXECUTION",
            "business_object_type": "purchase_payment_request",
            "business_object_id": "ppr-2",
            "task_version": 1,
            "priority_label": "普通",
            "owner_user": {"display_name": "出纳甲"},
            "due_at": null
        })
    }

    fn bank_detail() -> Value {
        json!({
            "fingerprint": {"request_version": 2, "bank_account_id": "ba-1", "bank_account_version": 4, "available_credit_amount": "150.00"},
            "request": {
                "id": "ppr-1",
                "work_item_id": "wi-pay-1",
                "request_no": "FK-2026-001",
                "status_label": "部分付款",
                "execution_method_type": "bank_transfer",
                "execution_method_label": "银行付款",
                "payer_party_name": "广东福尚云科技有限公司",
                "supplier_name": "深圳供应商有限公司",
                "desired_payment_date": "2026-11-28",
                "total_amount": "1000.00",
                "paid_amount": "200.00",
                "closed_amount": "0.00",
                "remaining_amount": "800.00",
                "used_credit_amount": "50.00",
                "payment_terms_summary": "月结30天",
                "purchase_orders_summary": "PO-101；PO-102",
                "reason": "=SUM(A1:A2) 货款结算",
                "applicant_name": "采购乙",
                "deposit_account_ref": ""
            },
            "recipient": {
                "account_name": "深圳供应商有限公司",
                "account_number": "0062220210019876543",
                "bank_name": "招商银行",
                "bank_branch_name": "深圳高新园支行",
                "bank_routing_number": "030858401001"
            },
            "payer_bank": {
                "bank_name": "招商银行股份有限公司广州淘金支行",
                "account_number": "00120924765010000"
            },
            "available_credit_amount": "150.00",
            "lines": [
                {
                    "purchase_no": "PO-101",
                    "payment_term_name": "月结30天",
                    "remaining_amount": "800.00",
                    "requested_amount": "1000.00",
                    "paid_amount": "200.00",
                    "closed_amount": "0.00",
                    "current_gross_total": "1200.00",
                    "current_settled_total": "400.00",
                    "current_open_total": "800.00",
                    "receiving_progress_label": "已全部收货",
                    "sales_order_nos": "SO-501",
                    "customer_names": "大客户甲",
                    "purchase_summary": "精品礼盒、物流：顺丰冷链"
                }
            ]
        })
    }

    fn deposit_detail() -> Value {
        json!({
            "fingerprint": {"request_version": 1, "deposit_account_id": "dep-1", "available_credit_amount": "0.00"},
            "request": {
                "id": "ppr-2",
                "work_item_id": "wi-pay-2",
                "request_no": "FK-2026-002",
                "status_label": "待付款",
                "execution_method_type": "supplier_deposit",
                "execution_method_label": "供应商预存款",
                "payer_party_name": "广东福尚云科技有限公司",
                "supplier_name": "预存供应商",
                "desired_payment_date": "2026-11-29",
                "total_amount": "300.00",
                "paid_amount": "0.00",
                "closed_amount": "0.00",
                "remaining_amount": "300.00",
                "used_credit_amount": "0.00",
                "payment_terms_summary": "预付款",
                "purchase_orders_summary": "PO-201",
                "reason": "使用预存款抵扣",
                "applicant_name": "采购丙",
                "deposit_account_ref": "DEP-ACCT-0098"
            },
            "recipient": {},
            "payer_bank": {},
            "available_credit_amount": "0.00",
            "lines": [
                {
                    "purchase_no": "PO-201",
                    "payment_term_name": "预付款",
                    "remaining_amount": "300.00",
                    "requested_amount": "300.00",
                    "paid_amount": "0.00",
                    "closed_amount": "0.00",
                    "current_gross_total": "300.00",
                    "current_settled_total": "0.00",
                    "current_open_total": "300.00",
                    "receiving_progress_label": "未开始",
                    "sales_order_nos": "SO-601",
                    "customer_names": "客户乙",
                    "purchase_summary": "电子卡券"
                }
            ]
        })
    }

    #[test]
    fn payment_workbook_renders_bank_and_deposit_rows_with_numeric_amounts_and_exact_accounts() {
        let source = PaymentExportSource {
            tasks: vec![bank_task(), deposit_task()],
            details: vec![bank_detail(), deposit_detail()],
            scope: json!({"scope_version": "sv-1", "queue_context_id": "qc-1"}),
        };
        assert_eq!(source.detail_row_count().unwrap(), 2);
        let bytes = source.render().unwrap();
        let workbook = workbook_file(&bytes, "xl/workbook.xml");
        assert!(workbook.contains(PAYMENT_SHEET) && workbook.contains(LINE_SHEET));

        let sheet1 = workbook_file(&bytes, "xl/worksheets/sheet1.xml");
        let sheet2 = workbook_file(&bytes, "xl/worksheets/sheet2.xml");
        assert_eq!(sheet1.matches("<row ").count(), 3);
        assert_eq!(sheet2.matches("<row ").count(), 3);
        // 金额列为真实数值（G2=800, L2=150），支持 Excel SUM；不含任何公式节点。
        assert!(sheet1.contains(r#"r="G2" s=""#) && sheet1.contains(">800<"));
        assert!(sheet1.contains(r#"r="L2" s=""#) && sheet1.contains(">150<"));
        assert!(sheet2.contains(r#"r="G2" s=""#) && sheet2.contains(">800<"));
        for xml in [&sheet1, &sheet2] {
            assert!(!xml.contains("<f>") && !xml.contains("<f "));
        }

        let strings = workbook_file(&bytes, "xl/sharedStrings.xml");
        for expected in [
            "0062220210019876543",
            "030858401001",
            "00120924765010000",
            "招商银行",
            "深圳高新园支行",
            "DEP-ACCT-0098",
            "=SUM(A1:A2) 货款结算",
            "精品礼盒、物流：顺丰冷链",
            "已全部收货",
            "SO-501",
            "大客户甲",
        ] {
            assert!(strings.contains(expected), "missing expected string: {expected}");
        }
    }

    #[test]
    fn payment_authorization_ignores_plaintext_and_detects_version_or_credit_drift() {
        let mut source = PaymentExportSource {
            tasks: vec![bank_task()],
            details: vec![bank_detail()],
            scope: json!({"scope_version": "sv-1", "queue_context_id": "qc-1"}),
        };
        let baseline = source.authorization().unwrap();

        // 明文收款账号仅存在于 execute(reveal=true)，不进入 authorization 摘要。
        source.details[0]["recipient"] = json!({});
        assert_eq!(baseline, source.authorization().unwrap());

        // 任一版本、银行账户或留抵余额变化均使下载授权失效。
        source.details[0]["fingerprint"]["bank_account_version"] = json!(5);
        assert_ne!(baseline, source.authorization().unwrap());

        let mut bad_detail = bank_detail();
        bad_detail["recipient"]["account_number"] = json!("");
        assert!(ensure_payment_detail("wi-pay-1", &bank_task(), &bad_detail, true).is_err());
        assert!(ensure_payment_detail("wi-pay-1", &bank_task(), &bad_detail, false).is_ok());
        assert!(ensure_payment_detail("wrong-task", &bank_task(), &bank_detail(), true).is_err());
    }

    #[test]
    fn payment_workbook_applies_executive_slate_style_and_print_layout() {
        let source = PaymentExportSource {
            tasks: vec![bank_task(), deposit_task()],
            details: vec![bank_detail(), deposit_detail()],
            scope: json!({"scope_version": "sv-1", "queue_context_id": "qc-1"}),
        };
        let bytes = source.render().unwrap();

        let styles = workbook_file(&bytes, "xl/styles.xml");
        assert!(styles.contains("微软雅黑"));
        assert!(styles.contains("243B53"));
        assert!(styles.contains("F8FAFC"));
        assert!(styles.contains("#,##0.00\""));

        let workbook = workbook_file(&bytes, "xl/workbook.xml");
        assert!(workbook.contains("_xlnm.Print_Titles"));

        let sheet1 = workbook_file(&bytes, "xl/worksheets/sheet1.xml");
        let sheet2 = workbook_file(&bytes, "xl/worksheets/sheet2.xml");
        assert!(sheet1.contains("1E3A5F"));
        assert!(sheet2.contains("0F766E"));
        for xml in [&sheet1, &sheet2] {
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

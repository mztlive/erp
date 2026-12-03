//! 带参数的错误文案。

macro_rules! contract_import {
    (identity_from_candidates_blocked, $($args:tt)*) => {
        ::std::format!("对方签约主体：{}{visibility_hint}", $($args)*)
    };
}

pub(crate) use contract_import;

macro_rules! data_transfer {
    (collection_missing, $($args:tt)*) => {
        ::std::format!("{} 缺少完整收款资料，请刷新后重新导出", $($args)*)
    };
    (decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}须为非负数，最多 {scale} 位小数", $($args)*)
    };
    (export_record_exceeded, $($args:tt)*) => {
        ::std::format!("导出超过 {limit} 条记录，请缩小范围", $($args)*)
    };
    (export_task_disallowed, $($args:tt)*) => {
        ::std::format!("单次勾选导出不得超过 {MAX_SELECTED_WORK_ITEMS} 条任务", $($args)*)
    };
    (required_invalid, $($args:tt)*) => {
        ::std::format!("缺少{field}，请返回原业务页面补齐后重新提交", $($args)*)
    };
}

pub(crate) use data_transfer;

macro_rules! import_apply {
    (ensure_file_assets_exist_not_found, $($args:tt)*) => {
        ::std::format!("{label}资产不存在", $($args)*)
    };
}

pub(crate) use import_apply;

macro_rules! product_import {
    (abort_direct_upload_failed, $($args:tt)*) => {
        ::std::format!("取消直传失败: {error}", $($args)*)
    };
    (address_failed, $($args:tt)*) => {
        ::std::format!("签发分片地址失败: {error}", $($args)*)
    };
    (amount_invalid, $($args:tt)*) => {
        ::std::format!("{label}须填写有效金额，最多保留 4 位小数", $($args)*)
    };
    (data_read_unreadable, $($args:tt)*) => {
        ::std::format!("Excel 第 {source_row_no} 行的源数据无法读取", $($args)*)
    };
    (from_cells_invalid, $($args:tt)*) => {
        ::std::format!("{INPUT_TAX}最多保留 4 位小数", $($args)*)
    };
    (init_direct_upload_failed, $($args:tt)*) => {
        ::std::format!("初始化直传失败: {error}", $($args)*)
    };
    (minimum_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{BULK_MINIMUM}必须大于 0", $($args)*)
    };
    (parse_optional_amount_amount_invalid, $($args:tt)*) => {
        ::std::format!("「{column}」不是有效金额", $($args)*)
    };
    (parse_optional_quantity_quantity_invalid, $($args:tt)*) => {
        ::std::format!("「{column}」不是有效数量", $($args)*)
    };
    (percent_from_invalid, $($args:tt)*) => {
        ::std::format!("{INPUT_TAX}须在 0 到 100 之间", $($args)*)
    };
    (price_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为负数", $($args)*)
    };
    (quantity_invalid, $($args:tt)*) => {
        ::std::format!("{BULK_MINIMUM}须填写有效数量，最多保留 6 位小数", $($args)*)
    };
    (quantity_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("「{column}」必须大于 0", $($args)*)
    };
    (read_failed, $($args:tt)*) => {
        ::std::format!("读取行清单失败: {error}", $($args)*)
    };
    (read_import_failed, $($args:tt)*) => {
        ::std::format!("读取导入文件失败: {error}", $($args)*)
    };
    (save_image_failed, $($args:tt)*) => {
        ::std::format!("保存预提图片失败: {error}", $($args)*)
    };
    (save_product_failed, $($args:tt)*) => {
        ::std::format!("保存商品图片失败: {error}", $($args)*)
    };
    (submit_direct_upload_failed, $($args:tt)*) => {
        ::std::format!("合并直传分片失败，请重试: {error}", $($args)*)
    };
    (save_workbook_failed, $($args:tt)*) => {
        ::std::format!("保存导入工作簿失败: {error}", $($args)*)
    };
    (supplier_number_invalid, $($args:tt)*) => {
        ::std::format!("供应商编号「{}」未录入，请先建立供应商资料", $($args)*)
    };
    (supply_input_invalid, $($args:tt)*) => {
        ::std::format!("{INPUT_TAX}须填写 0 到 100 之间的数字，如 13 表示 13%", $($args)*)
    };
    (write_failed, $($args:tt)*) => {
        ::std::format!("写入行清单失败: {error}", $($args)*)
    };
    (temporary_file_failed, $($args:tt)*) => {
        ::std::format!("读取或写入导入临时文件失败: {error}", $($args)*)
    };
}

pub(crate) use product_import;

macro_rules! sales_inquiry_import {
    (values_sources_insert_invalid, $($args:tt)*) => {
        ::std::format!("{POOL_SHEET}第 {} 行配送关联缺失或重复，请保留原导出的隐藏关联列", $($args)*)
    };
}

pub(crate) use sales_inquiry_import;

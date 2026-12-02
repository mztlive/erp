macro_rules! format_message {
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
    (read_file_failed, $($args:tt)*) => {
        ::std::format!("读取直传文件失败: {error}", $($args)*)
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
    (supplier_number_invalid, $($args:tt)*) => {
        ::std::format!("供应商编号「{}」未录入，请先建立供应商资料", $($args)*)
    };
    (supply_input_invalid, $($args:tt)*) => {
        ::std::format!("{INPUT_TAX}须填写 0 到 100 之间的数字，如 13 表示 13%", $($args)*)
    };
    (write_failed, $($args:tt)*) => {
        ::std::format!("写入行清单失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;

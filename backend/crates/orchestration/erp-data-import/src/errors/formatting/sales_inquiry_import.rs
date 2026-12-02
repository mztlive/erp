macro_rules! format_message {
    (values_sources_insert_invalid, $($args:tt)*) => {
        ::std::format!("{POOL_SHEET}第 {} 行配送关联缺失或重复，请保留原导出的隐藏关联列", $($args)*)
    };
}

pub(crate) use format_message;

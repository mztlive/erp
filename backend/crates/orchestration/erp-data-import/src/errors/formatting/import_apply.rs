macro_rules! format_message {
    (ensure_file_assets_exist_not_found, $($args:tt)*) => {
        ::std::format!("{label}资产不存在", $($args)*)
    };
}

pub(crate) use format_message;

macro_rules! format_message {
    (cell_index_invalid, $($args:tt)*) => {
        ::std::format!("缺少{label}", $($args)*)
    };
}

pub(crate) use format_message;

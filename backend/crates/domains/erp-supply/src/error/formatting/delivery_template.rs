macro_rules! format_message {
    (template_invalid, $($args:tt)*) => {
        ::std::format!("一次最多为 {MAX_ASSIGN_OFFERINGS} 条供给指定模板", $($args)*)
    };
}

pub(crate) use format_message;

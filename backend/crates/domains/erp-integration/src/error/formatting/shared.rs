macro_rules! format_message {
    (selection_staff_disallowed, $($args:tt)*) => {
        ::std::format!("{field}请选择具体人员，不能填写当前账号简称", $($args)*)
    };
}

pub(crate) use format_message;

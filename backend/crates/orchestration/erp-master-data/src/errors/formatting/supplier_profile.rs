macro_rules! format_message {
    (maintenance_invalid, $($args:tt)*) => {
        ::std::format!("公司主体“{name}”尚未维护或已停用", $($args)*)
    };
}

pub(crate) use format_message;

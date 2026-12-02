macro_rules! format_message {
    (ensure_admin_password_length_invalid, $($args:tt)*) => {
        ::std::format!("{label}密码长度必须在6-32个字符之间", $($args)*)
    };
}

pub(crate) use format_message;

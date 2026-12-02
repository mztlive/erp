macro_rules! format_message {
    (identity_from_candidates_blocked, $($args:tt)*) => {
        ::std::format!("对方签约主体：{}{visibility_hint}", $($args)*)
    };
}

pub(crate) use format_message;

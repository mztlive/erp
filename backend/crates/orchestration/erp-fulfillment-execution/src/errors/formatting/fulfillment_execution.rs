macro_rules! format_message {
    (removed_reset_packages_conflict, $($args:tt)*) => {
        ::std::format!("本次调整影响 {} 的 {} 个包裹，请确认重新核对后保存", $($args)*)
    };
}

pub(crate) use format_message;

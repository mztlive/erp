macro_rules! format_message {
    (ensure_in_approval_requires_pending_approval, $($args:tt)*) => {
        ::std::format!("只有审批中的{document_label}可以由最终通过动作过账", $($args)*)
    };
    (ensure_return_in_approval_requires_pending_approval, $($args:tt)*) => {
        ::std::format!("只有审批中的{document_label}可以由最终通过动作生效", $($args)*)
    };
}

pub(crate) use format_message;

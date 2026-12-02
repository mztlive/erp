//! 带参数的错误文案。

macro_rules! approval {
    (ensure_in_approval_requires_pending_approval, $($args:tt)*) => {
        ::std::format!("只有审批中的{document_label}可以由最终通过动作过账", $($args)*)
    };
    (ensure_return_in_approval_requires_pending_approval, $($args:tt)*) => {
        ::std::format!("只有审批中的{document_label}可以由最终通过动作生效", $($args)*)
    };
}

pub(crate) use approval;

macro_rules! returns {
    (value_trim_len_invalid, $($args:tt)*) => {
        ::std::format!("请填写{label}，长度不得超过 1500 字节", $($args)*)
    };
}

pub(crate) use returns;

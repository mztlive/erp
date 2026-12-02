macro_rules! format_message {
    (amount_fee_disallowed, $($args:tt)*) => {
        ::std::format!("冲减金额不能超过原费用剩余金额 {remaining_gross}", $($args)*)
    };
}

pub(crate) use format_message;

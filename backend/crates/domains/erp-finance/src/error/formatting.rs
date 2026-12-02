//! 带参数的错误文案。

macro_rules! cost {
    (amount_fee_disallowed, $($args:tt)*) => {
        ::std::format!("冲减金额不能超过原费用剩余金额 {remaining_gross}", $($args)*)
    };
}

pub(crate) use cost;

macro_rules! payable {
    (invoiceable_total_invoiced_total_invalid, $($args:tt)*) => {
        ::std::format!("改单后的可收票净额 {invoiceable_total} 低于已收票 {}，请办理进项红票后再改单", $($args)*)
    };
    (payable_payment_invalid, $($args:tt)*) => {
        ::std::format!("改单后的含税应付净额 {gross_total} 低于已付款 {}，请办理供应商退款后再改单", $($args)*)
    };
}

pub(crate) use payable;

macro_rules! receivable {
    (amount_scope_out_of_range, $($args:tt)*) => {
        ::std::format!("差额绝对金额超出合法范围：{absolute}", $($args)*)
    };
}

pub(crate) use receivable;

macro_rules! shared {
    (fixed_direction_invalid, $($args:tt)*) => {
        ::std::format!("{} 分录方向必须为 {}", $($args)*)
    };
    (required_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (shared_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
}

pub(crate) use shared;

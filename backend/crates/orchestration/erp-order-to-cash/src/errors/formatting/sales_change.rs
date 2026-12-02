macro_rules! format_message {
    (fulfillment_quantity_disallowed, $($args:tt)*) => {
        ::std::format!("{label} 已履约 {}，改后数量不能低于已履约数量。请办理销售退货/售后单", $($args)*)
    };
}

pub(crate) use format_message;

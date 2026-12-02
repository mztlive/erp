macro_rules! format_message {
    (invoiceable_total_invoiced_total_invalid, $($args:tt)*) => {
        ::std::format!("改单后的可收票净额 {invoiceable_total} 低于已收票 {}，请办理进项红票后再改单", $($args)*)
    };
    (payable_payment_invalid, $($args:tt)*) => {
        ::std::format!("改单后的含税应付净额 {gross_total} 低于已付款 {}，请办理供应商退款后再改单", $($args)*)
    };
}

pub(crate) use format_message;

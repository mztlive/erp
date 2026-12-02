//! 带参数的错误文案。

macro_rules! approver_directory {
    (purchase_order_procurement_invalid, $($args:tt)*) => {
        ::std::format!("关联原采购单 {} 未指定采购负责人，请先维护采购单负责人后再提交", $($args)*)
    };
}

pub(crate) use approver_directory;

//! 带参数的错误文案。

macro_rules! customer_profile {
    (required_text_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (take_existing_conflict, $($args:tt)*) => {
        ::std::format!("{label}已变化，请刷新后重试", $($args)*)
    };
}

pub(crate) use customer_profile;

macro_rules! offering_handover {
    (command_serialization_failed, $($args:tt)*) => {
        ::std::format!("供给交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use offering_handover;

macro_rules! product_handover {
    (product_command_failed, $($args:tt)*) => {
        ::std::format!("商品交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use product_handover;

macro_rules! supplier_profile {
    (maintenance_invalid, $($args:tt)*) => {
        ::std::format!("公司主体“{name}”尚未维护或已停用", $($args)*)
    };
}

pub(crate) use supplier_profile;

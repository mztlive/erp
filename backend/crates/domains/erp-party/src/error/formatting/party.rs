macro_rules! format_message {
    (account_delete_conflict, $($args:tt)*) => {
        ::std::format!("内建公司 {} 的银行账户已删除、停用或不在有效期", $($args)*)
    };
    (delete_conflict, $($args:tt)*) => {
        ::std::format!("内建公司 {} 命中已删除或非企业主体", $($args)*)
    };
    (existing_db_parties_conflict, $($args:tt)*) => {
        ::std::format!("统一社会信用代码「{credit_code}」已存在", $($args)*)
    };
    (name_conflict, $($args:tt)*) => {
        ::std::format!("内建公司 {} 的税号与名称指向不同主体", $($args)*)
    };
    (number_duplicate, $($args:tt)*) => {
        ::std::format!("主体编号「{party_no}」已存在", $($args)*)
    };
}

pub(crate) use format_message;

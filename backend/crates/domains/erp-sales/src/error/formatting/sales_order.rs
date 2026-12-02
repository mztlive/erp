macro_rules! format_message {
    (card_count_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行卡张数必须为正整数", $($args)*)
    };
    (command_serialization_failed, $($args:tt)*) => {
        ::std::format!("销售交接命令序列化失败: {error}", $($args)*)
    };
    (contract_terms_mismatch, $($args:tt)*) => {
        ::std::format!("合同条款不一致，不能补录。{differences}。请先修正销售草稿或完成销售变更，再重新核对", $($args)*)
    };
    (duplicate_line_no, $($args:tt)*) => {
        ::std::format!("行号 {} 重复", $($args)*)
    };
    (field_mismatch, $($args:tt)*) => {
        ::std::format!("第 {} 行字段组与行类型不一致", $($args)*)
    };
    (line_no_line_invalid, $($args:tt)*) => {
        ::std::format!("行号 {} 无对应稳定明细", $($args)*)
    };
    (line_type_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行不是卡券行", $($args)*)
    };
    (product_changed, $($args:tt)*) => {
        ::std::format!("销售商品已失效或修订已变化，请刷新公司商品池后重试: {}", $($args)*)
    };
    (quantity_submission_invalid, $($args:tt)*) => {
        ::std::format!("请填写第 {} 行的数量后再提交审批", $($args)*)
    };
    (required_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行缺少{field}", $($args)*)
    };
    (revision_mismatch, $($args:tt)*) => {
        ::std::format!("第 {} 行的正式版本身份与行类型不一致", $($args)*)
    };
    (sales_order_create_fingerprint_command_serialization_failed, $($args:tt)*) => {
        ::std::format!("销售建单命令序列化失败: {error}", $($args)*)
    };
    (sales_order_current_revision_invalid, $($args:tt)*) => {
        ::std::format!("销售单当前版本第 {} 行不是实物服务行", $($args)*)
    };
    (sales_order_current_revision_mismatch, $($args:tt)*) => {
        ::std::format!("销售单当前版本第 {} 行与已确认的实物或服务资料不一致，请刷新后核对", $($args)*)
    };
    (sales_order_revision_missing, $($args:tt)*) => {
        ::std::format!("销售单第 {} 行的成交资料缺失或与该版本不一致，请核对销售单", $($args)*)
    };
    (sales_order_sku_missing, $($args:tt)*) => {
        ::std::format!("第 {} 行缺少 SKU", $($args)*)
    };
    (sellable_sku_ref_sku_missing, $($args:tt)*) => {
        ::std::format!("第 {} 行缺少 SKU 修订", $($args)*)
    };
    (service_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行不是实物及服务行", $($args)*)
    };
    (sku_missing, $($args:tt)*) => {
        ::std::format!("第 {} 行缺少 SKU", $($args)*)
    };
    (submission_approval_invalid, $($args:tt)*) => {
        ::std::format!("请填写第 {} 行的卡张数后再提交审批", $($args)*)
    };
    (submission_command_failed, $($args:tt)*) => {
        ::std::format!("销售提交命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;

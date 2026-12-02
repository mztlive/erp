macro_rules! format_message {
    (approval_approval_task_invalid, $($args:tt)*) => {
        ::std::format!("中止受阻审批时无需指定具体审批任务（{task_id}），请刷新后重试", $($args)*)
    };
    (approval_binding_not_bound, $($args:tt)*) => {
        ::std::format!("审批领域动作 {} 尚未绑定，已按安全策略拒绝推进", $($args)*)
    };
    (approval_command_failed, $($args:tt)*) => {
        ::std::format!("审批命令幂等键构造失败: {other}", $($args)*)
    };
    (approval_definition_command_failed, $($args:tt)*) => {
        ::std::format!("审批定义命令身份构造失败: {error}", $($args)*)
    };
    (approval_disallowed, $($args:tt)*) => {
        ::std::format!("{} 无需审批，不能管理流程定义", $($args)*)
    };
    (contains_limit_invalid, $($args:tt)*) => {
        ::std::format!("每页显示条数须为 1 至 {MAX_RUNTIME_INSTANCE_LIST_LIMIT}", $($args)*)
    };
    (key_disallowed, $($args:tt)*) => {
        ::std::format!("搜索关键词不能超过 {RUNTIME_INSTANCE_LIST_TEXT_MAX_LEN} 个字符", $($args)*)
    };
    (node_disallowed, $($args:tt)*) => {
        ::std::format!("{} 不得包含节点用途", $($args)*)
    };
    (node_invalid, $($args:tt)*) => {
        ::std::format!("“{}”节点：{error}", $($args)*)
    };
    (parse_document_type_invalid, $($args:tt)*) => {
        ::std::format!("未登记单据类型: {code}", $($args)*)
    };
    (read_approval_invalid, $($args:tt)*) => {
        ::std::format!("单次最多读取 {MAX_REFERENCES} 份审批资料", $($args)*)
    };
    (spec_on_approval_start_action_invalid, $($args:tt)*) => {
        ::std::format!("动作 {} 不属于 {}", $($args)*)
    };
    (trimmed_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (update_revision_conflict, $($args:tt)*) => {
        ::std::format!("{label}已有更新版本，请刷新核对后再试", $($args)*)
    };
}

pub(crate) use format_message;

//! 带参数的错误文案。

macro_rules! approval {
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

pub(crate) use approval;

macro_rules! document_registry {
    (normalize_status_code_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (status_required, $($args:tt)*) => {
        ::std::format!("{label}必须是稳定状态代码（大写字母/数字/下划线）", $($args)*)
    };
    (try_from_code_invalid, $($args:tt)*) => {
        ::std::format!("未登记单据类型: {code}", $($args)*)
    };
    (workflow_action_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
}

pub(crate) use document_registry;

macro_rules! work_item {
    (configuration_owner_not_configured, $($args:tt)*) => {
        ::std::format!("{}未配置{}责任人，也未配置默认负责人", $($args)*)
    };
    (id_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选项不能为空，请重新选择", $($args)*)
    };
    (id_len_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选项长度超限，请重新选择", $($args)*)
    };
    (ids_len_invalid, $($args:tt)*) => {
        ::std::format!("{label}筛选最多 100 项", $($args)*)
    };
    (matched_next_invalid, $($args:tt)*) => {
        ::std::format!("{}存在重复启用责任规则，请先停用冲突规则", $($args)*)
    };
    (owner_not_found, $($args:tt)*) => {
        ::std::format!("{}负责人账号不存在，请重新选择", $($args)*)
    };
    (owner_permission_missing, $($args:tt)*) => {
        ::std::format!("{}负责人缺少完整执行权限，请先调整财务角色或重新选择", $($args)*)
    };
    (owner_return_missing, $($args:tt)*) => {
        ::std::format!("{}负责人缺少退货处理权限，请调整财务责任配置", $($args)*)
    };
    (owner_unavailable, $($args:tt)*) => {
        ::std::format!("{}负责人账号不可用，请重新选择", $($args)*)
    };
    (resolve_finance_responsibility_blocked, $($args:tt)*) => {
        ::std::format!("{}，请先维护财务责任配置", $($args)*)
    };
    (selection_required, $($args:tt)*) => {
        ::std::format!("精确{}责任规则必须选择{}", $($args)*)
    };
}

pub(crate) use work_item;

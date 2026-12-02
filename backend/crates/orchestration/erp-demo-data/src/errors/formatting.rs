//! 带参数的错误文案。

macro_rules! demo_master_data {
    (account_id_not_found, $($args:tt)*) => {
        ::std::format!("责任人 {key} 尚未建号", $($args)*)
    };
    (approval_duplicate, $($args:tt)*) => {
        ::std::format!("演示审批类型重复或不适用：{}", $($args)*)
    };
    (approval_missing, $($args:tt)*) => {
        ::std::format!("演示审批缺少类型：{}", $($args)*)
    };
    (approval_position_invalid, $($args:tt)*) => {
        ::std::format!("未定义审批岗位 {}", $($args)*)
    };
    (approval_position_missing, $($args:tt)*) => {
        ::std::format!("演示审批岗位缺失或审批链为空：{}", $($args)*)
    };
    (approval_role_missing, $($args:tt)*) => {
        ::std::format!("审批账号 {} 缺少同一启用角色的审批读取与决定权限", $($args)*)
    };
    (approval_unavailable, $($args:tt)*) => {
        ::std::format!("审批账号 {} 不可用", $($args)*)
    };
    (approver_not_found, $($args:tt)*) => {
        ::std::format!("审批人 {} 尚未建号", $($args)*)
    };
    (count_invalid, $($args:tt)*) => {
        ::std::format!("演示账号 {login} 必须有且只有一个部门", $($args)*)
    };
    (create_failed, $($args:tt)*) => {
        ::std::format!("创建{}后未返回部门", $($args)*)
    };
    (data_invalid, $($args:tt)*) => {
        ::std::format!("请先完成演示主数据：{key}", $($args)*)
    };
    (find_unit_invalid, $($args:tt)*) => {
        ::std::format!("部门 {name} 重名，请先合并后重新初始化", $($args)*)
    };
    (generate_data_invalid, $($args:tt)*) => {
        ::std::format!("请先生成关联主数据：{key}", $($args)*)
    };
    (matches_len_invalid, $($args:tt)*) => {
        ::std::format!("{user_id} 存在多个有效所属部门", $($args)*)
    };
    (owner_invalid, $($args:tt)*) => {
        ::std::format!("未定义演示负责人 {login}", $($args)*)
    };
    (permission_missing, $($args:tt)*) => {
        ::std::format!("演示账号 {} 缺少操作权限 {permission}，请在角色配置中核定后重新生成", $($args)*)
    };
    (permission_position_invalid, $($args:tt)*) => {
        ::std::format!("演示权限岗位无效：{key}", $($args)*)
    };
    (permission_unavailable, $($args:tt)*) => {
        ::std::format!("已启用的默认{}责任人 {owner_user_id} 不可用或缺少完整执行权限，请维护财务责任配置后重新生成", $($args)*)
    };
    (position_not_found, $($args:tt)*) => {
        ::std::format!("岗位账号 {account} 不存在、已停用或不是后台账号", $($args)*)
    };
    (position_permission_invalid, $($args:tt)*) => {
        ::std::format!("未声明演示岗位 {} 的必要权限", $($args)*)
    };
    (position_template_invalid, $($args:tt)*) => {
        ::std::format!("未登记的演示岗位模板：{}", $($args)*)
    };
    (previous_get_key_invalid, $($args:tt)*) => {
        ::std::format!("演示种子引用未定义或种类不匹配：{key}", $($args)*)
    };
    (procurement_unavailable, $($args:tt)*) => {
        ::std::format!("采购账号 {login} 不可用", $($args)*)
    };
    (product_configuration_not_configured, $($args:tt)*) => {
        ::std::format!("演示商品未配置图片：{product_no}", $($args)*)
    };
    (product_image_failed, $($args:tt)*) => {
        ::std::format!("演示商品图片保存失败：{error}", $($args)*)
    };
    (product_image_invalid, $($args:tt)*) => {
        ::std::format!("演示商品图片无效：{product_no}", $($args)*)
    };
    (product_specification_not_found, $($args:tt)*) => {
        ::std::format!("演示供给找不到对应商品规格：{}，请联系支持人员核对清单", $($args)*)
    };
    (relationships_insert_row_invalid, $($args:tt)*) => {
        ::std::format!("演示供给关系重复：{} / {}", $($args)*)
    };
    (scope_invalid, $($args:tt)*) => {
        ::std::format!("范围账号 {login} 未定义", $($args)*)
    };
    (scope_missing, $($args:tt)*) => {
        ::std::format!("演示范围 {resource} 缺少维度", $($args)*)
    };
    (sku_missing, $($args:tt)*) => {
        ::std::format!("演示 SKU {sku_no} 缺少供给", $($args)*)
    };
    (sku_must_be_positive, $($args:tt)*) => {
        ::std::format!("演示 SKU {} 的{label}必须为正数", $($args)*)
    };
    (sku_not_found, $($args:tt)*) => {
        ::std::format!("演示 SKU {} 不存在", $($args)*)
    };
    (sku_number_duplicate, $($args:tt)*) => {
        ::std::format!("演示 SKU 编号重复：{}", $($args)*)
    };
    (submission_not_found, $($args:tt)*) => {
        ::std::format!("提交人 {} 尚未建号", $($args)*)
    };
    (supplier_not_found, $($args:tt)*) => {
        ::std::format!("演示供给找不到对应供应商：{}，请联系支持人员核对清单", $($args)*)
    };
    (supplier_product_missing, $($args:tt)*) => {
        ::std::format!("演示供应商 {} 缺少商品所需供给能力：{}", $($args)*)
    };
    (unit_enabled_kind_invalid, $($args:tt)*) => {
        ::std::format!("部门 {} 已停用或类型不匹配", $($args)*)
    };
    (validate_demo_permissions_not_found, $($args:tt)*) => {
        ::std::format!("演示账号 {} 未准备", $($args)*)
    };
    (value_expected_invalid, $($args:tt)*) => {
        ::std::format!("演示种子运行时引用必须为 {expected}", $($args)*)
    };
    (warehouse_handler_unavailable, $($args:tt)*) => {
        ::std::format!("演示仓库 {} 的{}经办人不可用或缺少完整执行权限，请先调整仓库责任或账号权限后重试", $($args)*)
    };
    (warehouse_invalid, $($args:tt)*) => {
        ::std::format!("演示仓库 {} 未就绪：{error}", $($args)*)
    };
}

pub(crate) use demo_master_data;

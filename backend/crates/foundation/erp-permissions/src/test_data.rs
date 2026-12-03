//! 测试单据隔离的权限目录。
use crate::{Permission, PermissionDef, groups, resources};

pub const READ: Permission = Permission::new(resources::TEST_DATA, "read");
pub const MANAGE: Permission = Permission::new(resources::TEST_DATA, "manage");

pub const ENTRIES: &[(&str, PermissionDef)] = &[
    (
        "READ",
        PermissionDef {
            permission: &READ,
            group: groups::TEST_DATA,
            description: "查看测试数据预览与隔离记录",
        },
    ),
    (
        "MANAGE",
        PermissionDef {
            permission: &MANAGE, group: groups::TEST_DATA, description: "隔离与恢复测试单据"
        },
    ),
];

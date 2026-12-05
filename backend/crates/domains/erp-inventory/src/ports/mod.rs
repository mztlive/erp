//! 库存命令和权限模型使用的授权接口。

mod authorization;

pub use authorization::{
    AuthorizationPort, InventoryAction, InventoryAuthorization, InventoryQuery, InventoryScopeMeta,
    WarehouseAvailability,
};

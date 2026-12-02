# 权限目录维护合同

## 权威来源

- `crates/foundation/erp-permissions/src/` 使用普通 Rust 常量定义权限代码、展示说明和分组（`PermissionDef` / `PermissionGroupDef`）。
- 路由通过 `permission_route(route, &permissions::<module>::<ACTION>)` 关联公共权限目录元数据（运行时原样返回路由；HTTP 统一执行 JWT 认证，业务授权由用例通过 `AuthorizationService` 执行）。
- 构建生成器（`apps/erp-server/build.rs`）与运行时共同编译目录；处理函数不承担权限元数据声明。
- 非 HTTP 政策权限由 `crates/foundation/erp-permissions/src/policy_permission.rs` 定义，构建目录通过 `build_permissions.rs::append_policy_permissions` 引用该来源。

## 新增或修改接口

1. 在 `crates/foundation/erp-permissions/src/<module>.rs` 定义 `Permission` 常量与 `PermissionDef`，并将符号名与常量加入该模块 `ENTRIES`。权限代码保持 `resource:action` 格式。
2. 新模块在 `crates/foundation/erp-permissions/src/lib.rs` 通过 `catalog_modules!` 注册（生成 `MODULES`）。新展示分组在 `crates/foundation/erp-permissions/src/groups.rs` 定义。
3. 同一权限的复用引用直接引用既有常量；需要独立接口说明、分组或目录展示权限时，在 `apps/erp-server/route_descriptions.rs` 与 `apps/erp-server/build_route_overrides.rs` 显式覆盖，不得重复声明权限代码。
4. 路由使用完整的 `permissions::<module>::<ACTION>` 引用，HTTP 方法和路径保持显式。新管理端路由模块必须登记到 `apps/erp-server/build_permissions.rs` 的 `DOMAIN_MODULES`。
5. 管理端路由接入统一认证链路；公开入口和已有仅登录目录保留独立认证规则。
6. 运行受影响库测试和生成物漂移门禁；前端生成文件不得手工修改。

```rust
use crate::http::routes::permission_route;
use erp_permissions as permissions;

.route(
    "/purchase-orders/{id}/submit",
    permission_route(
        post(purchase_order::purchase_order_submit),
        &permissions::purchase_order::SUBMIT,
    ),
)
```

## 复用与独立校验

多个接口可以共享权限代码，但必须保留各自的展示说明和分组。目录代码去重不得合并 HTTP 路由或减少既有权限检查层。

`permission_route` 仅提供公共目录元数据；嵌套或历史入口权限合同在 `guards` 中记录（`build_routes.rs` 解析），业务层授权由 `AuthorizationService` 统一执行。

供应商连接治理命令等需要入口与目录展示分离时，在 `apps/erp-server/build_route_overrides.rs` 的 `CATALOG_PERMISSIONS` 显式映射目标展示权限。此类展示映射不授予权限，也不替代业务动作的权限检查；新增分离必须明确入口权限及业务层动作校验责任，并补齐行为测试。

## 生成物

编译 `erp-server`（或独立运行 `python3 -B scripts/generate-permissions.py`）时生成：

- `erp-client/lib/permissions.generated.ts`（以及 `erp-client/lib/audit-actions.generated.ts`）：前端展示及权限选择目录，包含 HTTP 方法、路径、分组、说明和权限代码。
- `OUT_DIR/policy_permissions.rs`：授权文件可配置权限白名单。
- `OUT_DIR/permission_routes.json`：路由、处理函数、入口权限检查和目录信息的可比对合同。
- `OUT_DIR/permission_references.rs`（非 test 构建）：全量权限常量引用校验文件。

未知权限引用、重复模块或符号、非法代码、分组说明冲突、缺少权限绑定、无法解析的受保护路由必须使构建失败。构建失败时不得使用旧生成物发布。

## 验证

在 `backend/` 执行：

```bash
env -u ERP_TEST_MONGO_URI cargo test -p erp-server --lib --locked
./scripts/check-permissions-drift.sh
```

`apps/erp-server/testdata/permission-routes.json` 是迁移前冻结的 678 条 HTTP 权限合同。行为保持型重构必须逐项一致；产品明确修改接口或权限时，应同步更新合同数据并说明变更依据。该合同不替代真实权限中间件行为测试。

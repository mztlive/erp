# Casbin RBAC

项目使用一套 Casbin RBAC 模型：

- 主体：`user:{account_kind}:{account_id}`
- 角色：`role:{role_id}`
- 权限：`resource:action`
- 主体到角色：Casbin `g`
- 角色到权限：Casbin `p`

MongoDB 的 `roles` 集合保存角色展示信息与启用状态，`casbin_rules` 集合保存 `g`/`p`
policy，`casbin_policy_state` 的单例文档保存全局 policy revision。
[`erp_identity::PolicyStore`](../crates/domains/erp-identity/src/repository/policy_store.rs)
通过 `load_snapshot` 全量加载规则到轻量内存图 `PolicySnapshot`（替代重型外部规则引擎，沿用 `casbin_rules` 与 `casbin_policy_state` 集合结构），不提供过滤加载或绕过事务的通用自动保存。
需要在原事务快照内复核版本的调用方可直接使用 `PolicyStore::policy_revision(executor)`，
不读取内存策略缓存。

## 请求授权链路

1. `authenticate` 中间件验证 JWT，并为后台账号注入稳定的 RBAC 主体。
2. admin 路由通过 `permission_route` 绑定公共目录权限元数据；具体业务入口由用例调用 `AuthorizationService` 执行领域授权与对象/范围校验。
3. `erp_identity::RbacService` 使用内存 `PolicySnapshot` 按主体、资源和动作判定。
4. 未认证返回 `401`，无权限返回 `403`，授权引擎或存储异常返回不泄露内部细节的 `500`。

## 写入与事务边界

`RbacService` 统一编排角色和账号角色绑定的策略事务。涉及角色实体、账号/Profile 与 policy
的业务事务由 Service 开启，Adapter 和 Repository 复用调用方传入的事务 `Executor`：

- 创建或更新角色及其权限：角色实体与完整 `p` 规则在同一事务中写入。
- 删除角色：角色软删除、对应 `p` 规则及指向该角色的 `g` 绑定在同一事务中删除。
- 账号创建、更新或删除：账号/Profile 与 `g` 绑定在同一业务事务中变更。
- 事务内分配角色时，在同一个 session 中校验角色存在且启用，并 CAS touch 角色文档。
- 仅更新角色权限时同样 CAS touch 角色；它与角色删除共享 `id + version` 写入冲突边界。

角色 CAS touch 会递增角色的内部 `version` 与 `updated_at`。这样多实例同时绑定、更新权限
或删除同一角色时，不会因事务快照的旧读而提交指向已删除角色的 `g`/`p` 规则。角色版本是
内部持久化元数据，不属于 HTTP 响应契约。

角色和账号的 Repository 负责领域实体，`PolicyStore` 的显式业务方法负责替换或清除
主体角色绑定、替换角色权限、删除角色规则和推进 revision。这些方法不自行开启或提交事务。
普通管理操作由 `RbacService::run_authorized_policy_transaction` 把授权快照 revision
与最终写事务绑定；内建角色初始化使用无操作人快照的 `run_system_policy_transaction`。
不得绕过业务事务直接修改 `casbin_rules` policy。

每个包含 policy 变更的事务都会在同一 MongoDB session 内递增全局 revision。全部实例写入
同一个 revision 文档，因此跨实例并发 policy 写会产生事务写冲突并向调用方返回 `409`，
而不会让两个基于不同快照的写同时提交。调用方收到并发冲突后可以基于最新数据重新发起
请求。

## 多实例策略缓存刷新与失败关闭

事务中的 policy 写入不会直接修改内存 `PolicySnapshot`。所有写入由
`RbacService` 的 policy 事务运行器在独立 Tokio 任务中持有事务与刷新流程：

- 提交成功后立即从 MongoDB 重新加载本实例的 policy。
- 每次授权判定和 policy 查询都会先读取数据库 revision；发现其他实例已经提交新版本时，
  当前实例会在继续读取缓存前重新加载。
- reload 前后再次读取 revision；只有两个值相同才发布为可用快照。连续三次遇到并发变更
  时本次请求失败关闭，后续请求继续重试，禁止发布不稳定快照。
- 业务事务已经提交但本实例 reload 失败时，写请求仍按已提交成功返回，避免调用方误重试；
  本实例保持 stale 并在后续授权前重试 reload。
- 提交结果为 `CommitOutcomeUnknown` 时将当前进程标记为 policy 一致性未知；Service 映射为
  独立的 `OutcomeUnknown`，Web API 返回稳定 `500` 和非敏感的查询后再重试提示。
- 明确回滚或提交失败时不把未提交 policy 加载到内存。
- HTTP 超时或客户端断开只会取消等待者，不会中断已经开始的提交重试和策略快照刷新。

刷新开始或失败时，当前进程的 `policy_stale` 保持为 `true`。后续授权和 policy 查询会先
重试加载；加载仍失败就返回错误，不继续使用旧授权缓存。这是当前进程内的 fail-closed
保障。提交结果未知时，单次 reload 无法证明稍后不会出现提交结果，因此普通 reload 不会
解除该状态；授权读取与后续 policy 写入会持续失败关闭，直到进程重启并重新加载。

进程内写锁仍只负责本实例串行化；跨实例协调由 MongoDB revision 文档承担，不依赖额外的
Redis、消息广播或变更流。revision 查询失败时授权请求直接失败，不回退到旧缓存。运维或
迁移脚本不得直接修改 `casbin_rules`；必须复用同一事务边界并递增 revision，否则运行中
实例无法感知该绕过写入。

## 内置角色与领域值对象

应用启动时确保 `role-root` 存在、未删除、启用、标记为系统角色且只包含直接 `*:*`
权限；历史错误元数据与 policy 会在同一 revision 事务中修复。即使历史数据把
`role-root.system` 错写为 `false`，普通接口仍按固定 root ID 禁止修改、删除或分配。
账号仍须显式绑定该角色才能获得对应能力。`*:*` 不能替代 DataScope：角色尚无任何生效
`data_scope` 时，启动流程会为 `role-root` 写入公司级范围，供工作台 `managed` 队列与
指定责任任务证明组织覆盖；管理员已配置或软删除的范围不覆盖、不重建。

### 业务岗位模板

HTTP 应用启动时在 `ensure_root_role` 之后执行 `ensure_identity_foundation`，仅准备组织基础与目录资格。
业务岗位必须由管理员通过“角色与权限 → 从内建岗位生成”显式创建，启动过程不创建、升级或补权业务岗位。

执行约定：

- 通过 `GET /admin/role-templates` 读取模板；通过 `POST /admin/role-templates/generate`
  提交模板 ID 和 `expected_policy_version`。操作者必须具有角色创建资格，并能授予所选模板的全部权限。
- 缺失角色在同一授权策略事务中写入角色、Casbin 权限和审计；策略版本变化时拒绝整批生成。
- 已有角色保持原配置，包括已改名、停用或软删除的角色；生成操作不补权、不恢复、不覆盖已有权限。
- 最终权限由 `builtin_role_templates()` 构造。管理层仅保留读取动作及 `work_item:manage`；
  系统管理员不自动取得 `approval_process` 或 `approval_instance` 权限，也不具有 `*:*`。
- 角色生成不配置人员数据范围、审批人、付款人或仓库经办人；人员开通时必须分别配置对应资格与责任。
- 业务状态机不得按岗位角色枚举硬编码；岗位模板仅提供可配置的权限集合。
- 演示基础初始化通过 `ensure_seeded_role` 显式维护 `role-demo-*` 角色，沿用操作人授权、策略版本和审计约束。
  该入口不接入应用启动。

在 `permission_tables.rs` 配置岗位推荐权限。共享权限引用 `erp-permissions` 的常量。
资源内动作通配使用 `Permission::new(resource, "*")`，岗位专用权限在表文件内定义为私有 `Permission` 常量。
最终模板构造位于同目录的 `templates.rs`，岗位权限边界由 `entity/role_template.rs` 约束。 [岗位权限表](../crates/domains/erp-identity/src/service/iam/predefined_roles/permission_tables.rs) · [共享权限库](../crates/foundation/erp-permissions/README.md)

系统超级管理员只能通过 `AdminService::initialize_super_admin` 创建或修复。该方法按包含软删除记录的全局
账号查找已有身份，并在同一事务中写入传入的名称和新 Argon2 密码、恢复账号、设置启用状态
并绑定 root；因此也可用于 root 凭证轮换。运维入口是 `apps/cli` 的 `init-admin`，不经过
`web-api`。只改已有管理员密码、不改角色时使用 `AdminService::reset_admin_password`
（CLI `reset-password`）。已绑定系统角色的账号不能通过普通账号更新、
删除或恢复入口操作。

普通角色创建、更新、删除和账号管理会使用同一个稳定策略快照比较权限范围：

- 新角色权限和待分配角色的隐式权限不得超过操作人的隐式权限。
- 更新或删除角色时，角色当前隐式权限也不得超过操作人权限。
- 更新、删除或恢复账号时，目标账号当前隐式权限不得超过操作人权限。
- 授权检查捕获的 revision 会在最终 MongoDB 事务内比较并递增；授权后 policy 已变化时，
  整个业务写入以并发冲突回滚，避免检查与写入之间的越权窗口。

`erp_identity::{RoleId, RoleIdSet}` 和 `erp_permissions::Permission` 负责角色 ID、集合去重及
`resource:action` 的解析与规范化。Handler 不重复实现这些规则。

修改权限模型后运行后端全仓门禁；若生成的前端权限定义或管理端代码发生变化，再运行前端
lint/typecheck。

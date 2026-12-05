# erp-resource-grants

应用启动时以共享数据库、授权服务和财务事实端口构造 `ResourceGrantRuntime`。Worker 调用 `tick` 领取事件并发布记录授权，调用 `reconcile` 按游标重排正式事件。发布事务须复核领取凭据、正式业务分派和目标单据。提交结果未知时保留租约，通过原事件恢复。

工作流域核对审批、工作项、回执与人员分派。启动组合根注入财务域的 [InvoiceGrantFacts](../../domains/erp-finance/src/repository/invoice_grants.rs)，通过 `InvoiceGrantFinance` 读取开票申请及应收账户事实。身份域保存来源、授权行和事件状态。查询就绪状态须在调用方的执行器内重验业务证据。

管理员使用 `backfill` 分页检查历史来源。默认预览，仅在显式关闭预览后追加验证通过的授权事件。维护和回填权限在事务内校验。[管理接口合同](../../../bin/http/README.md#记录读取授权装配)

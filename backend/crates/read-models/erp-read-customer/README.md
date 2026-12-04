# erp-read-customer

客户目录、详情和关联业务由本库提供。客户应收汇总由财务读模型提供。

- 读取客户列表、选项或简要详情时调用 `CustomerReadService`。主体名称检索、展示字段、授权范围和分页版本都在原快照内处理。[目录查询](src/directory/query.rs) · [范围复核](src/directory/scope.rs)

- 读取资料详情时，调用 `CustomerProfileReadService::detail`。在同一快照校验客户范围，读取账户、主体修订、归属和人员名称，按字段权限返回从属资料及敏感字段揭示令牌，交付前复验客户凭证。[资料详情](src/customer_center/profile/query.rs)
- 读取关联合同与销售单时，调用 `CustomerCenterReadService::related`。校验客户详情权限后，分别按合同和销售列表授权范围查询，每类最多返回最近五条。有效合同数和进行中销售单数按各自可见的全部记录计算，交付前在原快照复验范围。[关联查询](src/customer_center/service.rs) · [摘要与计数](src/customer_center/repository/related.rs)
- 读取应收汇总时，调用 `FundsAccess::customer_receivable`。同一事务内校验客户详情权限及应收来源范围，按可见子账计算余额、逾期金额、可开票额和最早逾期日。[资金授权与汇总](../erp-read-finance/src/finance/funds_scope/receivable.rs)

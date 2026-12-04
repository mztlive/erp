# erp-read-customer

客户中心的三个查询入口分别负责资料详情、关联业务和应收汇总。应用直接依赖本库。

- 读取资料详情时，调用 `CustomerProfileReadService::detail`。在同一快照校验客户范围，读取账户、主体修订、归属和人员名称，按字段权限返回从属资料及敏感字段揭示令牌，交付前复验客户凭证。[资料详情](src/customer_center/profile/query.rs)
- 读取关联合同与销售单时，调用 `CustomerCenterReadService::related`。校验客户详情权限后，分别按合同和销售列表授权范围查询，每类最多返回最近五条。有效合同数和进行中销售单数按各自可见的全部记录计算，交付前在原快照复验范围。[关联查询](src/customer_center/service.rs) · [摘要与计数](src/customer_center/repository/related.rs)
- 读取应收汇总时，调用 `CustomerCenterReadService::receivable`。同一事务内校验客户详情权限及应收来源范围，按可见子账计算余额、逾期金额、可开票额和最早逾期日。[资金授权与汇总](../erp-read-finance/src/finance/funds_scope/receivable.rs)

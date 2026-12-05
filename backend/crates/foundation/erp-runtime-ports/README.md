# erp-runtime-ports

组合根通过此 crate 注入退货财务同步能力。`ReturnFinancePort` 接收原命令的业务标识、操作人及 `Executor`，实现沿用当前事务。实际同步由逆向编排提供。

正式启动注入真实实现。测试或未接入退货同步能力的入口使用 `FailClosedReturnFinance`，请求同步时返回内部错误。

`invoice_grants::InvoiceGrantFinance` 提供工作流核验开票读取授权所需的申请、工作项与应收账户关联。财务领域在调用方执行器上读取这些事实，工作流核验审批、任务与指派状态。

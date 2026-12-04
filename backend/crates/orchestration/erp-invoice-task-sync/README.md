# erp-invoice-task-sync

本 crate 在应收额度变更事务内核对开票申请的额度占用，并按每张申请的剩余授权完成或更新销项开票执行任务。财务过账和销售变更共用 `sync_sales_invoice_task`。开票申请提交和批准流程也可复用当前应收子账的额度占用读取。

所有查询和写入复用调用方的 `Executor`。开票申请、审批及发票登记仍由 [erp-finance-posting](../erp-finance-posting/README.md) 组织事务。

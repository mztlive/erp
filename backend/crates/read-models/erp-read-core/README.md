# erp-read-core

跨域读模型使用本库的 `Error`、`Result` 和查询辅助函数。各业务查询及仓储由对应的读模型 crate 实现。

- 读取任务关联的财务或供应商单据时，通过[工作项授权端口](src/ports/work_item_authorization.rs)在原快照核对任务责任，交付前复验凭证。
- 将领域、持久化和授权错误转换为 [Error](src/errors.rs) 时，保留字段路径、稳定错误码、事务恢复分类和已有错误来源。
- 对要求范围版本的分页调用 `ensure_deep_page`。后续页必须提供非空版本。
- 销售与采购订单行通过 `OrderLineReturnQuantityView::new` 计算退货后的有效数量。使用原数量精度，结果最低为零。

验证按[后端开发规则](../../../AGENTS.md#验证)执行。

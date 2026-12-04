# erp-flow-wiring

逆向命令端口和审批领域动作注册表。

`erp-app` 只保存这些端口的 trait object。销售退货读模型变化时，HTTP 内核和其他不调用逆向命令的 HTTP crate 不必重编。

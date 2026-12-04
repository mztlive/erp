# erp-flow-wiring

装配退货财务和逆向履约命令端口。审批动作注册表归 [erp-approval-dispatch](../approval-dispatch/README.md)。

`erp-app` 只保存这些端口的 trait object。销售退货读模型变化时，HTTP 内核和其他不调用逆向命令的 HTTP crate 不必重编。

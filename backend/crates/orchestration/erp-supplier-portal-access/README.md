# erp-supplier-portal-access

供应商门户和工作项共用的申请材料授权。按持久化的供给申请、新品草稿或合作申请确定对象和权限，读取、审核和绑定材料事实均沿用调用方的执行器。

门户命令使用 `RequestTarget` 和 `require_request_review`。工作流使用 `request_readable` 和 `request_reviewable`。授权组合根通过 `material_facts_port` 注册材料事实。

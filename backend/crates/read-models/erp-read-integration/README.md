# erp-read-integration

集成异常和对账差异的列表与详情通过 [IntegrationCenterReadService](src/integration_center/mod.rs) 读取。在原授权快照内加载业务关联、责任人和权威证据。任务与差异的对象名称通过集成领域端口在原执行器内查询。对外展示错误摘要时使用集成领域的脱敏提示。

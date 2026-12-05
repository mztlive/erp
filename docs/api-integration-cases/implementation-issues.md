# API 集成用例对应的实现问题

以下发现来自对业务契约和 `94e74203b` 后端写入、查询路径的静态核对。本次修改的是 CSV 验收清单。每项列出可用来验证修复的业务结果，实际接口执行结果待验证。

### 导入批次只按批次号判断重放

同一批次号先用于来源行 1，再用于来源行 2 时，创建服务在比较明细之前直接返回旧批次。第二份输入没有进入明细，调用方却可能收到成功。原请求重发应返回原任务。同号改变来源行，或在同一来源行替换有效载荷，都应明确报告冲突，原批次、行和任务均保留。本清单将冲突响应约定为 HTTP 409。[TC_2405](legacy_import.csv#L31) · [TC_3489](legacy_import.csv#L80) · [导入行的身份与结果](../../backend/crates/domains/erp-import/README.md#L9-L12) · [重复批次处理](../../backend/crates/orchestration/erp-data-import/src/import_apply/create_batch.rs#L79-L93)

### 导入材料校验通过后没有保存到批次

创建服务会校验成功包、清单及失败诊断包三个资产 ID。批次构造函数未接收这些 ID，实体将三个字段都初始化为空。创建后独立读取批次详情时，三个字段应逐一等于提交值，以便追查对应材料。[TC_2404](legacy_import.csv#L30) · [材料保留要求](../erp-phase-1.md#L509-L512) · [构造批次](../../backend/crates/orchestration/erp-data-import/src/import_apply/create_batch.rs#L177-L198) · [初始化资产字段](../../backend/crates/domains/erp-import/src/entity/legacy_import/legacy_import_batch.rs#L195-L205)

### 采购应付创建未复核批准来源

采购应付应由最终批准的采购单派生。独立创建入口先使用请求提供的供应商、金额和来源修订构建分录。事务内只查询采购单是否存在便尝试写账。未批准的采购单和不匹配的商业事实都应被拦住。按真实流程通过末审后，回查本来源应恰有一笔与正式采购事实相符的原始应付。[TC_732](payable.csv#L4) · [TC_3430 至 TC_3433](payable.csv#L29-L32) · [采购应付规则](../erp-phase-1.md#L1472-L1475) · [入口校验与写入](../../backend/crates/orchestration/erp-finance-posting/src/finance_posting/payable/account.rs#L48-L74) · [分录金额及来源](../../backend/crates/domains/erp-finance/src/service/payable/account.rs#L23-L54)

### 供应商履约子单同号异载荷回读旧单

原单存在时，旧履约提交入口按单号找到订单，重验访问和入口资格后返回旧单，未比较本次商品数量。调用方首次订 1 件、第二次同号改订 2 件，会有将旧单误认为新请求已受理的风险。原样重放应只回读 1 件。同号改量应报冲突，原订单不变，供应商创建调用总数仍为一次。本清单以 HTTP 409 表达这一冲突。[TC_1383](supplier_fulfillment.csv#L4) · [TC_3467](supplier_fulfillment.csv#L47) · [原命令查证约定](../../backend/crates/orchestration/erp-fulfillment-execution/README.md#L38) · [获取旧单分支](../../backend/crates/orchestration/erp-fulfillment-execution/src/supply_execution/place/intent.rs#L49-L65)

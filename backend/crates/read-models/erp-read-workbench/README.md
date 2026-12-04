# erp-read-workbench

审批与工作项 HTTP 入口直接依赖本库。读取审批列表时，通过 `ApprovalInstanceReadPort` 取得运行服务已授权的实例页。[审批实例读取接口](src/ports/approval_instance.rs)

| 用例 | 入口与读取要求 |
| --- | --- |
| 审批跟踪列表 | `WorkbenchReadService::approval_instance_list` 复用审批运行时的授权列表和游标，按对象和提交版本批量装配单据简报。历史版本无法匹配时，摘要留空。[审批列表](src/workbench/approval_list.rs) |
| 审批工作台检索 | `WorkbenchReadService::approval_workspace_list` 在同一快照内读取指定视图的完整授权集，根据关键词和结构化条件计算匹配总数，再返回指定页。[检索](src/workbench/search/approvals.rs) |
| 审批资料和抄送 | 通过[审批资料入口](src/workbench/document_materials.rs)校验实例或抄送权限，再读取对应版本的销售提交和来源资料。销售修订材料通过装配的领域读取接口沿冻结版本链核对合同、附件和文件治理状态。 |
| 开票核对 | `invoice_approval_review` 先验证当前账号对审批实例的材料读取资格，再沿同一快照读取该次申请关联的应收、销售来源和票款记录。[开票核对](src/workbench/invoice_review.rs) |
| 履约责任队列 | `WorkbenchReadService::fulfillment_queue_list` 先取得当前账号的任务列表授权，再按本人负责的开放履约作业聚合分页和跨页指标。后续页须传回范围版本，交付前复验授权。[履约队列](src/workbench/fulfillment_queue.rs) |

工作项授权装配通过本库的 `WorkItemFactsReader` 读取权威事实。启动审批时，编排库调用材料转授校验和快照采集入口，在原事务保存冻结结果。创建任务或切换业务版本时调用 `work_item_links::capture` 冻结关联链路。列表、详情和统计读取已冻结的链路。[事实与快照入口](src/workbench/mod.rs) · [工作项查询合同](../../domains/erp-workflow/README.md#任务查询与关联链路)

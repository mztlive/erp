# erp-read-workbench

审批与工作项 HTTP 入口直接依赖本库。读取审批列表时，通过 `ApprovalInstanceReadPort` 取得运行服务已授权的实例页。[审批实例读取接口](src/ports/approval_instance.rs)

| 用例 | 入口与读取要求 |
| --- | --- |
| 审批跟踪列表 | `WorkbenchReadService::approval_instance_list` 复用审批运行时的授权列表和游标，按对象和提交版本批量装配单据简报。历史版本无法匹配时，摘要留空。[审批列表](src/workbench/approval_list.rs) |
| 审批工作台检索 | `WorkbenchReadService::approval_workspace_list` 在同一快照内读取指定视图的完整授权集，根据关键词和结构化条件计算匹配总数，再返回指定页。[检索](src/workbench/search/approvals.rs) |
| 审批资料和抄送 | 通过[审批资料入口](src/workbench/document_materials.rs)校验实例或抄送权限，再读取对应版本的销售提交和来源资料。销售修订材料按销售域的版本链向合同、工作流和文件所属域核对冻结资料。 |
| 开票核对 | `invoice_approval_review` 先验证当前账号对审批实例的材料读取资格，再沿同一快照读取该次申请关联的应收、销售来源和票款记录。[开票核对](src/workbench/invoice_review.rs) |
| 工作项列表与统计 | `TaskQueue` 先读取工作流已授权的任务批次，按冻结版本、来源父单和任务关联单补齐往来方，再筛选、计数和分页，交付前复验授权。[任务队列](src/workbench/task_queue/mod.rs) |
| 履约责任队列 | `WorkbenchReadService::fulfillment_queue_list` 先取得当前账号的任务列表授权，再按本人负责的开放履约作业聚合分页和跨页指标。后续页须传回范围版本，交付前复验授权。[履约队列](src/workbench/fulfillment_queue.rs) |

审批编排通过本库读取指定提交的单据简报、销售来源和文件引用，在原事务核对转授资格并保存不可变快照。工作项命令通过工作流端口读取所属领域的有效版本和责任行。创建任务或切换业务版本时，通过 `work_item_links::capture` 读取关联链路并随任务保存。列表、详情和统计使用任务保存的链路。[审批资料投影](src/workbench/approval_materials.rs) · [工作项查询合同](../../domains/erp-workflow/README.md#任务查询与关联链路)

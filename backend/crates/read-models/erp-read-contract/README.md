# erp-read-contract

[ContractListReadService](src/directory/mod.rs) 查询合同列表，在同一授权快照中读取合同行、当前修订、客户编号和负责销售名称，并在交付前复核权限及分页版本。

[ContractDetailReadService](src/detail.rs) 在同一授权快照中查询合同、不可变修订时间线与负责销售名称，交付前复核原凭证。合同命令也通过该服务在原写入事务中装配已授权的结果。

合同附件元数据与预览须通过 [ContractAttachmentReadService](src/contract_attachment/mod.rs) 读取。沿同一快照校验合同详情权限、文件与不可变修订的关联，读取资产元数据，并在交付前复验原凭证。预览须记录审计，调用方在事务结束后读取文件内容。

# erp-read-contract

合同附件元数据与预览须通过 [ContractAttachmentReadService](src/contract_attachment/mod.rs) 读取。沿同一快照校验合同详情权限、文件与不可变修订的关联，读取资产元数据，并在交付前复验原凭证。预览须记录审计，调用方在事务结束后读取文件内容。

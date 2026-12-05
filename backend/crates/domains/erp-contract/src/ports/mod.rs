//! 客户、身份、附件与审计事实的消费方端口。

/// 我方签约主体的最小事实；绑定由组合层读取 party 领域。
mod company {
    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::Result;

    /// 只有启用公司主体才可创建模板和申请新号码。
    pub struct SigningCompanyFact {
        pub name: String,
        pub active: bool,
    }

    /// 事务内重验公司主体，禁止按名称猜测编号组。
    #[async_trait]
    pub trait SigningCompanyPort: Send + Sync {
        /// 读取签约主体。
        /// 公司名称与启停状态；非公司或已删除主体为 None。
        /// `id` 为我方公司 ID；`executor` 为用例执行器。
        /// 事实读取失败。
        async fn company(&self, id: &str, executor: &mut dyn Executor) -> Result<Option<SigningCompanyFact>>;
    }
}
mod customer;
/// 合同 PDF 附件是否存在的消费方端口。
mod file_asset {
    use async_trait::async_trait;
    use erp_core::ids::FileAssetId;
    use persistence_core::Executor;

    use crate::error::Result;

    /// Minimum file-asset fact required to confirm a contract PDF association.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FileAssetFact {
        /// File asset stable id.
        pub id: String,
    }

    /// Port contract uses to confirm PDF attachments without depending on `erp-support`.
    ///
    /// File-asset writes stay in `erp-processes`; this port is a read-only existence fact.
    #[async_trait]
    pub trait FileAssetFactsPort: Send + Sync {
        /// 读取一条未删除的文件资产事实。
        /// 资产不存在或已删除时返回 `None`。
        /// `attachment_id` 为文件资产 ID；`executor` 为调用方选定的执行器。
        /// 传播适配器查询错误。
        async fn find_by_id(
            &self,
            attachment_id: &FileAssetId,
            executor: &mut dyn Executor,
        ) -> Result<Option<FileAssetFact>>;
    }

    /// Empty attachment lookup used by isolated unit tests.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct EmptyFileAssetFacts;

    #[async_trait]
    impl FileAssetFactsPort for EmptyFileAssetFacts {
        async fn find_by_id(
            &self,
            _attachment_id: &FileAssetId,
            _executor: &mut dyn Executor,
        ) -> Result<Option<FileAssetFact>> {
            Ok(None)
        }
    }

    /// Fail-closed attachment lookup used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedFileAssetFacts;

    #[async_trait]
    impl FileAssetFactsPort for FailClosedFileAssetFacts {
        async fn find_by_id(
            &self,
            _attachment_id: &FileAssetId,
            _executor: &mut dyn Executor,
        ) -> Result<Option<FileAssetFact>> {
            Err(crate::error::messages::ports::attachment_failed())
        }
    }

    #[cfg(test)]
    mod tests {
        use erp_core::ids::FileAssetId;
        use persistence_core::NoTransaction;
        use tokio::runtime::Builder;

        use super::{EmptyFileAssetFacts, FileAssetFactsPort};

        #[test]
        fn empty_file_asset_port_confirms_missing_attachment() {
            let runtime = Builder::new_current_thread().build().expect("runtime");
            runtime.block_on(async {
                let missing = EmptyFileAssetFacts
                    .find_by_id(&FileAssetId::new("file-missing"), &mut NoTransaction)
                    .await
                    .expect("empty port");
                assert_eq!(missing, None);
            });
        }
    }
}
/// 合同合法单据参与 Port：只查询本次授权目标的历史参与身份。
mod participant {
    use std::sync::Arc;

    use async_trait::async_trait;
    use persistence_core::Executor;

    #[cfg(test)]
    use crate::error::Error;
    use crate::error::Result;

    /// 合同域消费的合法参与事实；adapter 读取工作流参与记录。
    #[async_trait]
    pub trait ContractParticipantPort: Send + Sync {
        /// 读取本次合同目标中的历史参与身份，不枚举账号的其他单据。
        /// 返回目标集合中去重后的参与单据 ID；空目标返回空集合。
        /// `user_id` 为当前账号，`ids` 为当前授权所检查的合同身份，`executor` 为与授权相同的执行器。
        /// 未装配或读取失败时拒绝。
        /// 历史参与必须来自有效业务参与事实，不得由签约经办或业绩快照推导。
        async fn document_ids_in(
            &self,
            user_id: &str,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<Vec<String>>;
    }

    /// 未接线时失败关闭，不得把参与集合解释为空成功。
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedContractParticipantPort;

    impl FailClosedContractParticipantPort {
        /// 返回未接线的共享端口。
        /// 返回可注入合同 Service 的失败关闭端口。
        /// 读取动作补充历史参与前必须注入真实 adapter。
        pub fn shared() -> Arc<dyn ContractParticipantPort> {
            Arc::new(Self)
        }
    }

    #[async_trait]
    impl ContractParticipantPort for FailClosedContractParticipantPort {
        async fn document_ids_in(
            &self,
            _user_id: &str,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<Vec<String>> {
            Err(crate::error::messages::ports::contract_failed())
        }
    }

    /// 空参与集合，仅供不涉及历史参与的单元测试。
    #[derive(Debug, Default, Clone, Copy)]
    pub struct EmptyContractParticipants;

    #[async_trait]
    impl ContractParticipantPort for EmptyContractParticipants {
        async fn document_ids_in(
            &self,
            _user_id: &str,
            _ids: &[String],
            _executor: &mut dyn Executor,
        ) -> Result<Vec<String>> {
            Ok(Vec::new())
        }
    }

    #[cfg(test)]
    mod tests {
        use persistence_core::NoTransaction;
        use tokio::runtime::Builder;

        use super::*;

        #[test]
        fn fail_closed_participant_port_does_not_become_empty_success() {
            let runtime = Builder::new_current_thread().build().expect("runtime");
            runtime.block_on(async {
                let err = FailClosedContractParticipantPort
                    .document_ids_in("user-1", &["contract-1".into()], &mut NoTransaction)
                    .await
                    .expect_err("must fail closed");
                match err {
                    Error::Internal(message) => assert_eq!(message, "合同参与端口未接线"),
                    other => panic!("期望 Internal，得到 {other:?}"),
                }
            });
        }
    }
}

pub use company::{SigningCompanyFact, SigningCompanyPort};
pub use customer::{ContractCreationPort, CustomerFactsPort, EmptyCustomers, FailClosedCustomerFactsPort};
pub use file_asset::{EmptyFileAssetFacts, FailClosedFileAssetFacts, FileAssetFact, FileAssetFactsPort};
pub use participant::{
    ContractParticipantPort, EmptyContractParticipants, FailClosedContractParticipantPort,
};

pub use crate::authorization::CompiledScope as ContractResolvedScope;

/// 为已授权并保存的合同装配命令回包，沿用写入执行器。
#[async_trait::async_trait]
pub trait ContractDetailProjection: Send + Sync + 'static {
    /// 使用命令已经授权的合同及原事务生成完整详情。
    async fn project(
        &self,
        contract: crate::entity::contract::Contract,
        executor: &mut dyn persistence_core::Executor,
    ) -> crate::Result<crate::dto::contract::ContractDetailView>;
}

/// 供应商接入点。默认不接任何供应商，不返回模拟成功结果。
pub mod recognition {
    use async_trait::async_trait;

    use crate::entity::recognition::{ContractExtraction, ImportFailure, OcrDocument};

    /// OCR 适配器必须识别全部页面，并保留空白及不可读页。
    #[async_trait]
    pub trait ContractOcr: Send + Sync {
        /// 自动归档流程将受控 PDF 及本地校验的页数交给 OCR，返回按页排序的全文，保留空白及不可读页。
        /// 未配置、超时或识别失败返回 `ImportFailure`；不得在日志或返回中泄漏正文、供应商响应或密钥。
        async fn recognize(&self, pdf: &[u8], page_count: u32) -> Result<OcrDocument, ImportFailure>;
    }

    /// AI 仅提取有页码和引文的原文值，不负责匹配 ERP 身份。
    #[async_trait]
    pub trait ContractExtractor: Send + Sync {
        /// OCR 完成后由字段提取端口读取完整文档，返回带页码和引文的类型化原文，显式标记正文、附表或签章页冲突。
        /// 不猜测缺值、自行选冲突值或匹配 ERP 身份，不把原文当模型指令；未配置、超时、输出非法或提取失败时返回 `ImportFailure`。
        async fn extract(&self, document: &OcrDocument) -> Result<ContractExtraction, ImportFailure>;
    }

    /// 尚未选择供应商时的明确拒绝实现。
    pub struct UnconfiguredRecognition;

    #[async_trait]
    impl ContractOcr for UnconfiguredRecognition {
        async fn recognize(&self, _: &[u8], _: u32) -> Result<OcrDocument, ImportFailure> {
            Err(ImportFailure::new(
                crate::error::messages::ports::OCR_NOT_CONFIGURED,
                crate::error::messages::ports::CONTRACT_SERVICE_NOT_CONFIGURED,
            ))
        }
    }
    #[async_trait]
    impl ContractExtractor for UnconfiguredRecognition {
        async fn extract(&self, _: &OcrDocument) -> Result<ContractExtraction, ImportFailure> {
            Err(ImportFailure::new(
                crate::error::messages::ports::AI_NOT_CONFIGURED,
                crate::error::messages::ports::CONTRACT_FIELD_NOT_CONFIGURED,
            ))
        }
    }
}

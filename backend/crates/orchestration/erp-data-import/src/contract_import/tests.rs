use super::progress::RecognitionProgress;
use super::*;
use crate::Error;

mod authorization {
    use async_trait::async_trait;
    use erp_contract::Result as ContractResult;
    use erp_contract::ports::{
        ContractCreationPort, EmptyCustomers, FailClosedAuditPort, SigningCompanyFact, SigningCompanyPort,
    };
    use erp_core::AccountKind;
    use erp_identity::entity::authorization::ObjectFacts;
    use erp_identity::testing::unavailable_authorization;
    use mongodb::Client;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::super::*;
    use crate::Error;

    struct UnusedFacts;
    #[async_trait]
    impl ContractCreationPort for UnusedFacts {
        async fn candidate(
            &self,
            _: &AuditActor,
            _: &str,
            _: &mut dyn Executor,
        ) -> ContractResult<ObjectFacts> {
            panic!("未授权的识别任务不得读取归档候选");
        }
    }
    #[async_trait]
    impl SigningCompanyPort for UnusedFacts {
        async fn company(&self, _: &str, _: &mut dyn Executor) -> ContractResult<Option<SigningCompanyFact>> {
            panic!("未授权的识别任务不得读取签约主体");
        }
    }

    #[tokio::test]
    async fn import_reads_and_claims_reject_before_task_loading_or_version_updates() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1").await.unwrap().database("import_access");
        let authorization = unavailable_authorization();
        let access = ContractAccess::new(db.clone(), authorization.clone(), Arc::new(UnusedFacts));
        let contracts = ContractService::new(
            db.clone(),
            Arc::new(FailClosedAuditPort),
            Arc::new(EmptyCustomers),
            Arc::new(UnusedFacts),
            access.clone(),
        );
        let process = ContractImportProcess::new(
            db.clone(),
            ContractImportServices {
                contracts: Arc::new(contracts),
                contract_access: access,
                customer_access: CustomerAccess::new(db, authorization),
            },
            RecognitionProviders::default(),
        );
        let actor = AuditActor::new("user".into(), "user".into(), AccountKind::Admin);
        for executor in [&mut ReadExecutor::default() as &mut dyn Executor, &mut SnapshotExecutor::default()]
        {
            let snapshot = executor.boundary().is_some_and(|boundary| boundary.is_snapshot());
            for error in [
                process.task_stage("task", &actor, executor).await.err().unwrap(),
                process.claim_stage("task", &actor, executor).await.err().unwrap(),
            ] {
                if snapshot {
                    assert!(matches!(error, Error::Internal(message) if message == "测试授权设施不可用"));
                } else {
                    assert!(
                        matches!(error, Error::ValidationError(message) if message == "写入授权必须使用快照事务")
                    );
                }
            }
        }
    }
}
#[tokio::test]
async fn missing_provider_never_fabricates_success() {
    let attempt =
        RecognitionProviders::default().run(b"%PDF-1.7", 1, &mut TestProgress(|_| Ok(()))).await.unwrap();
    assert_eq!(attempt.failure.unwrap().code, "OCR_NOT_CONFIGURED");
    assert!(attempt.ocr.is_none());
    assert!(attempt.extraction.is_none());
}

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use erp_contract::entity::recognition::{
    ContractExtraction, ContractField, ExtractedField, ImportFailure, ImportStage, OcrDocument, OcrPage,
};
use erp_contract::ports::recognition::{ContractExtractor, ContractOcr};

struct TestProvider {
    calls: Arc<AtomicUsize>,
    missing_page: bool,
}
fn fields() -> BTreeMap<ContractField, ExtractedField> {
    use ContractField::*;
    [
        (ContractNo, "HT-1"),
        (CustomerName, "客户公司"),
        (CompanyName, "我方公司"),
        (SettlementName, "客户公司"),
        (PaymentTerms, "先款100%"),
        (InvoiceType, "增值税专用发票"),
        (TaxPoint, "13%"),
        (SignedAt, "2026-01-01"),
        (ValidFrom, "2026-01-01"),
        (ValidTo, "长期"),
        (BusinessScope, "年节礼包"),
    ]
    .into_iter()
    .map(|(field, value)| (field, ExtractedField { value: value.into(), quote: value.into(), page: 1 }))
    .collect()
}
#[async_trait]
impl ContractOcr for TestProvider {
    async fn recognize(&self, _: &[u8], _: u32) -> std::result::Result<OcrDocument, ImportFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(OcrDocument {
            provider: "unit-test".into(),
            version: "1".into(),
            pages: if self.missing_page {
                vec![]
            } else {
                vec![OcrPage {
                    number: 1,
                    text: fields().values().map(|f| f.value.as_str()).collect::<Vec<_>>().join("\n"),
                    blank: false,
                    readable: true,
                }]
            },
        })
    }
}
#[async_trait]
impl ContractExtractor for TestProvider {
    async fn extract(&self, _: &OcrDocument) -> std::result::Result<ContractExtraction, ImportFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ContractExtraction {
            provider: "unit-test".into(),
            version: "1".into(),
            fields: fields(),
            conflicts: vec![],
        })
    }
}
#[tokio::test]
async fn executes_real_pipeline_and_stops_before_ai_on_missing_page() {
    for missing_page in [false, true] {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(TestProvider { calls: calls.clone(), missing_page });
        let providers = RecognitionProviders { ocr: provider.clone(), extractor: provider };
        let mut stages = Vec::new();

        let result = providers
            .run(
                b"pdf",
                1,
                &mut TestProgress(|stage| {
                    stages.push((stage, calls.load(Ordering::SeqCst)));
                    Ok(())
                }),
            )
            .await
            .unwrap();

        let expected = if missing_page {
            vec![(ImportStage::Ocr, 0)]
        } else {
            vec![(ImportStage::Ocr, 0), (ImportStage::AiExtract, 1), (ImportStage::PreparingReview, 2)]
        };
        assert_eq!(stages, expected);
        assert_eq!(calls.load(Ordering::SeqCst), if missing_page { 1 } else { 2 });
        assert_eq!(result.failure.is_some(), missing_page);
        assert_eq!(result.extraction.is_some(), !missing_page);
        if missing_page {
            assert!(result.ocr.is_none());
        } else {
            let document = result.ocr.unwrap();
            assert_eq!(document.provider, "unit-test");
            assert_eq!(document.pages[0].number, 1);
            assert_eq!(
                document.pages[0].text,
                fields().values().map(|field| field.value.as_str()).collect::<Vec<_>>().join("\n")
            );
            assert_eq!(result.extraction.unwrap().fields, fields());
        }
    }
}
#[tokio::test]
async fn rejects_broken_pdf_before_provider_call() {
    assert!(inspect_pdf(b"%PDF-broken".to_vec()).await.is_err());
}

struct PartialExtractor;
#[async_trait]
impl ContractExtractor for PartialExtractor {
    async fn extract(&self, _: &OcrDocument) -> std::result::Result<ContractExtraction, ImportFailure> {
        let mut fields = fields();
        fields.remove(&ContractField::ContractNo);
        fields.remove(&ContractField::PaymentTerms);
        Ok(ContractExtraction {
            provider: "test".into(),
            version: "1".into(),
            fields,
            conflicts: vec!["payment_terms：第2页存在两种付款约定".into()],
        })
    }
}

#[tokio::test]
async fn partial_extraction_and_conflicts_do_not_fail_recognition() {
    let providers = RecognitionProviders {
        ocr: Arc::new(TestProvider { calls: Arc::new(AtomicUsize::new(0)), missing_page: false }),
        extractor: Arc::new(PartialExtractor),
    };
    let attempt = providers.run(b"pdf", 1, &mut TestProgress(|_| Ok(()))).await.unwrap();
    assert!(attempt.failure.is_none());

    let draft = attempt.extraction.unwrap().draft(&attempt.ocr.unwrap());
    assert!(draft.fields[&ContractField::ContractNo].is_none());
    assert!(draft.fields[&ContractField::PaymentTerms].is_none());
    assert_eq!(draft.fields[&ContractField::CustomerName].as_deref(), Some("客户公司"));
    assert_eq!(draft.warnings.len(), 1);
}

#[tokio::test]
async fn progress_write_failure_stops_before_next_provider() {
    for fail_at in [ImportStage::Ocr, ImportStage::AiExtract, ImportStage::PreparingReview] {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(TestProvider { calls: calls.clone(), missing_page: false });
        let providers = RecognitionProviders { ocr: provider.clone(), extractor: provider };

        let result = providers
            .run(
                b"pdf",
                1,
                &mut TestProgress(|stage| {
                    if stage == fail_at {
                        Err(Error::Internal("progress write failed".into()))
                    } else {
                        Ok(())
                    }
                }),
            )
            .await;

        assert!(matches!(result, Err(Error::Internal(message)) if message == "progress write failed"));
        let expected_calls = match fail_at {
            ImportStage::Ocr => 0,
            ImportStage::AiExtract => 1,
            ImportStage::PreparingReview => 2,
            ImportStage::ReadingFile => unreachable!(),
        };
        assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
    }
}

#[tokio::test]
async fn failed_extraction_keeps_ocr_and_does_not_report_preparing_review() {
    let providers = RecognitionProviders {
        ocr: Arc::new(TestProvider { calls: Arc::new(AtomicUsize::new(0)), missing_page: false }),
        ..RecognitionProviders::default()
    };
    let mut stages = Vec::new();

    let attempt = providers
        .run(
            b"pdf",
            1,
            &mut TestProgress(|stage| {
                stages.push(stage);
                Ok(())
            }),
        )
        .await
        .unwrap();

    assert_eq!(stages, vec![ImportStage::Ocr, ImportStage::AiExtract]);
    let document = attempt.ocr.unwrap();
    assert_eq!(document.provider, "unit-test");
    assert_eq!(document.pages[0].number, 1);
    assert!(attempt.extraction.is_none());
    assert_eq!(attempt.failure.unwrap().code, "AI_NOT_CONFIGURED");
}

struct TestProgress<F>(F);

#[async_trait]
impl<F> RecognitionProgress for TestProgress<F>
where
    F: FnMut(ImportStage) -> Result<()> + Send,
{
    async fn advance(&mut self, stage: ImportStage) -> Result<()> {
        (self.0)(stage)
    }
}

//! HTTP 和 worker 共用的导入装配，直接复用应用的数据库、授权和业务服务。

use erp_approval_runtime::supplier_catalog::{offering_access, scoped_offering_service};
use erp_master_data::customer_wiring::customer_access;

use std::sync::Arc;

use erp_app::Application;
use erp_approval_runtime::workflow::work_item_service;
use erp_contract_recognition::{AliyunContractOcr, OpenAiContractExtractor};
use erp_data_import::contract_import::{ContractImportProcess, ContractImportServices, RecognitionProviders};
use erp_data_import::product_import::ProductImportServices;
use erp_data_import::sales_inquiry_import::SalesInquiryImportProcess;
use erp_data_import::task_center::TaskCenterService;
use erp_master_data::contract_wiring::{contract_access, contract_service};
use erp_supplier_catalog::catalog_supply_query::MongoCatalogSupplyQuery;

mod data_transfer;

pub use data_transfer::data_transfer_process;

/// 装配持久化品牌导入流程。
/// 供 HTTP 与 worker 共用的流程。
/// 无；构造不执行 I/O。
pub fn brand_import_process(application: &Application) -> erp_data_import::BrandImportProcess {
    erp_data_import::BrandImportProcess::new(
        application.db(),
        erp_catalog::CatalogService::scoped(application.db(), application.authorization()),
        application.authorization(),
        application.storage().clone(),
        application.sensitive_data(),
    )
}

/// 装配 HTTP 和 worker 共用的客户导入流程。
pub fn customer_import_process(
    application: &Application,
) -> erp_data_import::customer_import::CustomerImportProcess {
    erp_data_import::customer_import::CustomerImportProcess::new(
        application.db(),
        erp_master_data::CustomerProfileProcess::scoped(
            application.db(),
            application.sensitive_data(),
            application.authorization(),
        ),
        application.authorization(),
        application.storage().clone(),
        application.sensitive_data(),
    )
}

/// 产品报价表异步导入流程。
/// 返回绑定当前数据库、对象存储与内容指纹密钥的导入流程。
pub fn product_import_process(application: &Application) -> erp_data_import::ProductImportProcess {
    let services = ProductImportServices {
        catalog: erp_catalog::CatalogService::scoped(application.db(), application.authorization()),
        scoped_catalog: erp_catalog::CatalogService::scoped(application.db(), application.authorization()),
        catalog_access: erp_catalog::CatalogAccess::new(application.db(), application.authorization()),
        offerings: Arc::new(scoped_offering_service(application.db(), application.authorization())),
        offering_access: offering_access(application.db(), application.authorization()),
    };
    erp_data_import::ProductImportProcess::new(
        application.db(),
        services,
        application.authorization(),
        application.storage().clone(),
        application.config_snapshot().app.secret.as_bytes(),
    )
}

/// 绑定供应商后台导入所需数据库、授权源、对象存储和密文编解码器。
/// 返回导入流程；不执行 I/O。
pub fn supplier_import_process(application: &Application) -> erp_data_import::SupplierImportProcess {
    erp_data_import::SupplierImportProcess::new(
        application.db(),
        Arc::new(erp_master_data::SupplierProfileProcess::scoped(
            application.db(),
            application.sensitive_data(),
            application.authorization(),
        )),
        application.authorization(),
        application.storage().clone(),
        application.sensitive_data(),
    )
}

/// 按当前配置快照装配阿里云 OCR 和 OpenAI 兼容提取端。
/// 供应商无关导入流程。
/// 无；配置缺省或识别失败由任务记录，不返回模拟识别结果。
pub fn contract_import_process(application: &Application) -> ContractImportProcess {
    let mut providers = RecognitionProviders::default();
    let snapshot = application.config_snapshot();
    if let Some(ocr) = snapshot.aliyun_ocr {
        providers.ocr = Arc::new(AliyunContractOcr::new(ocr.credentials, ocr.pdftoppm_path));
    }
    if let Some(ai) = snapshot.contract_ai {
        providers.extractor = Arc::new(OpenAiContractExtractor::new(
            ai.provider_id,
            ai.base_url,
            ai.api_key,
            ai.model,
            ai.timeout_seconds,
            ai.max_output_tokens,
        ));
    }
    let services = ContractImportServices {
        contracts: Arc::new(contract_service(application.db(), application.authorization())),
        contract_access: contract_access(application.db(), application.authorization()),
        customer_access: customer_access(application.db(), application.authorization()),
    };
    ContractImportProcess::new(application.db(), services, providers)
}

/// 装配导入确认查询及每次完成、重放时的当前资格重验。
/// 返回持有原跨域事务边界的导入流程。
pub fn import_apply_process(application: &Application) -> erp_data_import::ImportApplyProcess {
    erp_data_import::ImportApplyProcess::new(
        application.db(),
        Arc::new(work_item_service(application.db(), application.rbac(), application.authorization())),
        application.authorization(),
    )
}

/// 装配询价文件导入，沿用实时身份及精确可售 SKU 查询能力。
/// 未执行 I/O 的询价文件导入流程。
pub fn inquiry_import_process(application: &Application) -> SalesInquiryImportProcess {
    SalesInquiryImportProcess::new(
        application.db(),
        application.authorization(),
        Arc::new(MongoCatalogSupplyQuery::new(application.db())),
        Arc::new(erp_order_to_cash::sales_inquiry::SalesInquiryProcess::scoped(
            application.db(),
            application.rbac(),
            application.authorization(),
        )),
    )
}

/// 装配跨 Tier A 与 Tier B 的个人统一任务中心服务。
pub fn task_center_service(application: &Application) -> TaskCenterService {
    TaskCenterService::new(application.db(), data_transfer_process(application))
}

//! 模板是签约前资料；领号不会创建已签合同、审批或销售资格。

use std::sync::Arc;

use application_core::AuditActor;
use entity_core::BaseModel;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::contract;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use tokio::sync::Semaphore;

use crate::dto::template::{CreateTemplateRequest, TemplateStatusRequest, TemplateView};
use crate::entity::template::{CompanyNumbering, ContractTemplate, text};
use crate::entity::template_docx;
use crate::error::Result;
use crate::ports::{ContractAuditPort, SigningCompanyPort};
use crate::repository::templates::ContractTemplateExt;

mod application;
mod counter;
mod query;
pub use application::TemplateDownloadSource;

static DOCX_WORKERS: Semaphore = Semaphore::const_new(2);

/// 单域模板管理与领号服务，外域主体及审计通过窄 Port 接入。
#[derive(Clone)]
pub struct ContractTemplateService {
    db: Database,
    audit: Arc<dyn ContractAuditPort>,
    companies: Arc<dyn SigningCompanyPort>,
    authorization: Arc<AuthorizationService>,
}

impl ContractTemplateService {
    /// 装配模板服务。
    /// 服务实例。
    /// `db` 为合同领域数据库；`audit` 为审计写入 Port。
    /// `companies` 为公司主体事实 Port。
    pub fn new(
        db: Database,
        audit: Arc<dyn ContractAuditPort>,
        companies: Arc<dyn SigningCompanyPort>,
        authorization: Arc<AuthorizationService>,
    ) -> Self {
        Self { db, audit, companies, authorization }
    }

    /// 校验模板字段并生成不可覆盖的存储身份，尚未写入数据库。
    /// 待持久化模板。
    /// `request` 为名称、主体及编号组；`file_name` 为已验证为 DOCX 的展示文件名。
    /// 非启用公司或输入非法时拒绝。
    pub async fn prepare(
        &self,
        request: CreateTemplateRequest,
        file_name: &str,
        actor: &AuditActor,
    ) -> Result<ContractTemplate> {
        let service = self.clone();
        let actor = actor.clone();
        let file_name = file_name.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service
                        .authorization
                        .require(&actor, &contract::TEMPLATES_CREATE, AccessTarget::Operation, executor)
                        .await?;

                    let company_id = text(&request.company_id, "公司主体", true)?;
                    let company_name = service.active_company(&company_id, executor).await?;
                    Ok(ContractTemplate {
                        base: BaseModel::new(id_generator::next_id()),
                        name: text(&request.name, "模板名称", true)?,
                        company_id,
                        company_name,
                        group: request.group,
                        file_name: text(&file_name, "文件名", true)?,
                        enabled: true,
                    })
                })
            })
            .await
    }

    /// 文件写入完成后，原子登记主体编号组、模板及审计。
    /// 模板公开视图。
    /// `template` 为本服务规划的模板；`actor` 为当前已认证管理员。
    /// 主体停用、编号组冲突或事务失败；提交未知时调用方不得删除对象。
    pub async fn create(&self, template: ContractTemplate, actor: &AuditActor) -> Result<TemplateView> {
        let actor = actor.clone();
        let service = self.clone();
        let audit = self.audit.resource_log(
            actor.clone(),
            "contract_template.create",
            "contract_template",
            template.base.id.clone(),
        )?;

        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service
                        .authorization
                        .require(&actor, &contract::TEMPLATES_CREATE, AccessTarget::Operation, executor)
                        .await?;
                    service.active_company(&template.company_id, executor).await?;

                    service.bind_group(&template, executor).await?;
                    service.db.contract_templates().create(&template, executor).await?;
                    service.audit.persist(&audit, executor).await?;
                    Ok(template.into())
                })
            })
            .await
    }

    async fn bind_group(&self, template: &ContractTemplate, executor: &mut dyn Executor) -> Result<()> {
        let repository = self.db.contract_company_numbering();
        if let Some(existing) = repository.find_by_id(&template.company_id, executor).await? {
            if existing.group != template.group {
                return Err(crate::error::messages::template::binding_contract_conflict());
            }
        } else {
            repository
                .create(
                    &CompanyNumbering {
                        base: BaseModel::new(template.company_id.clone()),
                        group: template.group,
                    },
                    executor,
                )
                .await?;
        }
        Ok(())
    }

    /// 启停模板；文件与主体禁止覆盖，历史申请仍可下载。
    /// 更新后的模板。
    /// `id` 为模板 ID，`request` 为期望版本及启停状态，`actor` 为管理员。
    /// 版本不一致或模板不存在时拒绝。
    pub async fn set_status(
        &self,
        id: &str,
        request: TemplateStatusRequest,
        actor: &AuditActor,
    ) -> Result<TemplateView> {
        let actor = actor.clone();
        let service = self.clone();
        let id = id.to_string();
        let audit = self.audit.resource_log(
            actor.clone(),
            "contract_template.status",
            "contract_template",
            id.clone(),
        )?;

        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service
                        .authorization
                        .require(&actor, &contract::TEMPLATES_CREATE, AccessTarget::Operation, executor)
                        .await?;

                    let mut template = service.template(&id, executor).await?;
                    if template.base.version != request.version {
                        return Err(crate::error::messages::template::template_changed());
                    }

                    template.enabled = request.enabled;
                    service.db.contract_templates().update(&mut template, executor).await?;
                    service.audit.persist(&audit, executor).await?;
                    Ok(template.into())
                })
            })
            .await
    }

    /// 在阻塞线程处理 DOCX，不阻塞异步 HTTP 线程。
    /// 已填写合同号的 Word 文件。
    /// `bytes` 为原始模板；`number` 为合同号或明确标识的样张编号。
    /// 模板校验或 Word 处理失败。
    pub async fn render(bytes: Vec<u8>, number: String) -> Result<Vec<u8>> {
        let permit = DOCX_WORKERS
            .acquire()
            .await
            .map_err(|_| crate::error::messages::template::template_handle_unavailable())?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            template_docx::stamp(&bytes, &number)
        })
        .await
        .map_err(|_| crate::error::messages::template::template_handle_failed())?
    }

    async fn template(&self, id: &str, executor: &mut dyn Executor) -> Result<ContractTemplate> {
        self.db
            .contract_templates()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::template::contract_template_not_found)
    }

    async fn active_company(&self, id: &str, executor: &mut dyn Executor) -> Result<String> {
        match self.companies.company(id, executor).await? {
            Some(company) if company.active => Ok(company.name),
            _ => Err(crate::error::messages::template::selection_invalid()),
        }
    }
}

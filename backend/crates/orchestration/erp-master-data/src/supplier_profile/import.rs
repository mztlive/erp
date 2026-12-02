//! 逐行创建供应商。每行复用原子根命令，失败不影响其他完整行。
use application_core::AuditActor;
use erp_party::PartyExt;
use erp_party::repository::prelude::*;
use erp_supplier::SupplierExt;
use erp_supplier::dto::import::{SupplierImportRequest, SupplierImportResult, SupplierImportRow};
use erp_supplier::repository::prelude::*;
use persistence_core::{Executor, Transactional};

use super::SupplierProfileProcess;
use crate::errors::messages::supplier_profile::{
    IMPORT_ROW_ALREADY_COMPLETED, IMPORT_ROW_DUPLICATE_SUPPLIER,
};
use crate::{Error, Result};

impl SupplierProfileProcess {
    /// 批量供应商建档时按输入顺序逐行执行，隔离单行失败，不持久化上传中的敏感明文。
    ///
    /// 与输入行对应的导入结果。单行失败写入该行结果，不中断后续行。
    ///
    /// 批次为空或超过 500 行时拒绝整个请求；业务行错误在结果中返回。
    pub async fn import(
        &self,
        request: SupplierImportRequest,
        actor: &AuditActor,
    ) -> Result<Vec<SupplierImportResult>> {
        if request.rows.is_empty() || request.rows.len() > 500 {
            return Err(crate::errors::messages::supplier_profile::import_invalid());
        }

        let mut results = Vec::with_capacity(request.rows.len());
        for row in request.rows {
            let result = self.import_row(&row, actor).await;
            results.push(match result {
                Ok(value) => value,
                Err(error) => failed_row(&row, error),
            });
        }
        Ok(results)
    }

    // 首先回读去重记录，随后完成引用解析和根命令事务。
    async fn import_row(&self, row: &SupplierImportRow, actor: &AuditActor) -> Result<SupplierImportResult> {
        row.validate()?;
        if let Some(done) = self.imported_result(&row.command_key(), actor).await? {
            return Ok(row_result(
                row,
                "skipped",
                IMPORT_ROW_ALREADY_COMPLETED,
                Some(done.supplier_id),
                Some(done.supplier_no),
            ));
        }

        let this = self.clone();
        let row_owned = row.clone();
        let actor_owned = actor.clone();
        let reference = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.authorization
                        .access
                        .require_create(&actor_owned, actor_owned.id(), executor)
                        .await?;
                    if let Some(existing) = this.existing_import_supplier(row_owned.cell(1), executor).await?
                    {
                        return Ok::<_, Error>(Err(row_result(
                            &row_owned,
                            "skipped",
                            IMPORT_ROW_DUPLICATE_SUPPLIER,
                            Some(existing.base.id),
                            Some(existing.supplier_no),
                        )));
                    }

                    let (signing, payment) = row_owned.company_names();
                    let signing = this.import_company(signing, executor).await?;
                    let payment = this.import_company(payment, executor).await?;
                    Ok(Ok(row_owned.command(signing, payment, actor_owned.id())?))
                })
            })
            .await?;

        let command = match reference {
            Ok(command) => command,
            Err(result) => return Ok(result),
        };
        self.submit_import_row(row, command, actor).await
    }

    // 调用供应商根命令写入本行；写入失败后以原逐行幂等键查询回执，不按新命令重建供应商。
    async fn submit_import_row(
        &self,
        row: &SupplierImportRow,
        command: erp_supplier::SaveSupplierProfileRequest,
        actor: &AuditActor,
    ) -> Result<SupplierImportResult> {
        match self.create(command, actor).await {
            Ok(done) => Ok(row_result(
                row,
                "succeeded",
                "供应商已导入",
                Some(done.supplier_id),
                Some(done.supplier_no),
            )),
            Err(error) => {
                if let Some(done) = self.imported_result(&row.command_key(), actor).await? {
                    return Ok(row_result(
                        row,
                        "skipped",
                        IMPORT_ROW_ALREADY_COMPLETED,
                        Some(done.supplier_id),
                        Some(done.supplier_no),
                    ));
                }
                Err(error)
            },
        }
    }

    // 公司名称或别名只允许精确匹配已启用的我方公司。
    async fn import_company(
        &self,
        name: &str,
        executor: &mut dyn Executor,
    ) -> Result<erp_core::ids::PartyId> {
        let company = self.db.parties().company_by_name(name, executor).await?.ok_or_else(|| {
            Error::ValidationError(crate::errors::formatting::supplier_profile!(
                maintenance_invalid,
                name = name
            ))
        })?;
        Ok(erp_core::ids::PartyId::new(company.base.id))
    }

    // 精确匹配当前法定名称，不将其他企业主体自动转换成供应商。
    async fn existing_import_supplier(
        &self,
        name: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<erp_supplier::SupplierAccount>> {
        let parties = self.db.party().exact_current_party_ids_by_name(name, executor).await?;
        for party in parties {
            if let Some(supplier) = self.db.supplier_accounts().find_by_party(&party, executor).await? {
                return Ok(Some(supplier));
            }
        }
        Ok(None)
    }
}

// 结果响应只含业务定位与结果，拒绝返回原始请求。
fn row_result(
    row: &SupplierImportRow,
    status: &str,
    message: &str,
    supplier_id: Option<String>,
    supplier_no: Option<String>,
) -> SupplierImportResult {
    SupplierImportResult {
        row_number: row.row_number,
        name: row.cell(1).into(),
        status: status.into(),
        message: message.into(),
        supplier_id,
        supplier_no,
    }
}

// 对无法确认的提交保留独立状态，禁止误报为已回滚失败。
fn failed_row(row: &SupplierImportRow, error: Error) -> SupplierImportResult {
    let (status, message) = match error {
        Error::ValidationError(message)
        | Error::BusinessLogicError(message)
        | Error::ConflictError(message)
        | Error::NotFound(message) => ("failed", message),
        Error::Logic(erp_core::Error::LogicError(message)) => ("failed", message),
        Error::Logic(erp_core::Error::Validation { message, .. }) => ("failed", message),
        Error::Logic(erp_core::Error::InvalidStateTransition { .. }) => {
            ("failed", "当前供应商状态不允许导入，请核对供应商档案".into())
        },
        Error::OutcomeUnknown(_) => {
            ("uncertain", "提交结果暂无法确认，请使用同一文件重试核对，系统会检查已导入记录".into())
        },
        _ => ("uncertain", "暂无法确认导入结果，请重试核对".into()),
    };
    row_result(row, status, &message, None, None)
}

//! 退货逆向拥有的独立成功命令回执，保留原对象当前视图的恢复语义。

use std::collections::HashSet;

use application_core::{CommandReceipt, StructuredCommandReceipt, StructuredReceiptMatch};
use entity_core::BaseModel;
use entity_macros::Entity;
use erp_core::ids::{
    CustomerRefundId, PaymentReversalId, PurchaseReturnOrderId, ReceiptReversalId, SalesReturnCaseId,
    SupplierRefundId,
};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// 退货逆向命令的强类型已提交结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum ReturnsCommandResult {
    /// CustomerRefund 结果引用。
    CustomerRefund(CustomerRefundId),
    /// SupplierRefund 结果引用。
    SupplierRefund(SupplierRefundId),
    /// ReceiptReversal 结果引用。
    ReceiptReversal(ReceiptReversalId),
    /// PaymentReversal 结果引用。
    PaymentReversal(PaymentReversalId),
    /// SalesReturnCase 结果引用（创建、补发、仓储验收、结案、作废等幂等执行）。
    SalesReturnCase(SalesReturnCaseId),
    /// 销售售后批量创建结果，分单 ID 顺序与首次响应一致。
    SalesReturnCaseBatch(SalesReturnCaseBatchResult),
    /// PurchaseReturnOrder 结果引用（创建、退货出库、结案、作废等幂等执行）。
    PurchaseReturnOrder(PurchaseReturnOrderId),
}
impl ReturnsCommandResult {
    // 返回正式结果对象 ID。
    fn id(&self) -> Option<&str> {
        Some(match self {
            Self::CustomerRefund(id) => id.as_ref(),
            Self::SupplierRefund(id) => id.as_ref(),
            Self::ReceiptReversal(id) => id.as_ref(),
            Self::PaymentReversal(id) => id.as_ref(),
            Self::SalesReturnCase(id) => id.as_ref(),
            Self::PurchaseReturnOrder(id) => id.as_ref(),
            Self::SalesReturnCaseBatch(_) => return None,
        })
    }
}

/// 批量建单首次提交时冻结的完整、有序结果引用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalesReturnCaseBatchResult {
    pub application_batch_id: Option<String>,
    pub case_ids: Vec<SalesReturnCaseId>,
}

impl SalesReturnCaseBatchResult {
    fn validate(&self) -> Result<()> {
        let unique_ids = self.case_ids.iter().collect::<HashSet<_>>();
        if !(1..=50).contains(&self.case_ids.len())
            || unique_ids.len() != self.case_ids.len()
            || self.case_ids.iter().any(|id| id.as_ref().trim().is_empty())
            || (self.case_ids.len() > 1) != self.application_batch_id.is_some()
            || self.application_batch_id.as_ref().is_some_and(|id| id.trim().is_empty())
        {
            return Err(corrupted());
        }
        Ok(())
    }
}

/// 与正式事实及成功审计同事务保存的不可变命令回执。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Entity)]
pub struct ReturnsCommandReceipt {
    #[serde(flatten)]
    pub base: BaseModel,
    /// 结构化身份、作用域、幂等摘要及版本化载荷指纹。
    pub command: StructuredCommandReceipt,
    /// 本领域结果 schema 版本。
    pub result_schema_version: u16,
    /// 原正式结果引用。
    pub result: ReturnsCommandResult,
    /// 同事务关联成功审计 ID，不反查审计恢复命令。
    pub audit_event_id: String,
}
impl ReturnsCommandReceipt {
    /// 首次成功后将原命令身份和版本化载荷指纹绑定到已登记的退款和收付款冲正结果类型及成功审计 ID。
    /// 回执使用命令 ID 作为主键；动作目录、身份、结果模式版本或关联不合法时拒绝构造。
    pub fn resource(command: &CommandReceipt, resource_id: String, audit_event_id: String) -> Result<Self> {
        let value = Self {
            base: BaseModel::new(command.id().to_string()),
            command: StructuredCommandReceipt::from_command(command)?,
            result_schema_version: 1,
            result: result_for_command(command.action(), command.resource_type(), resource_id)?,
            audit_event_id,
        };
        value.validate()?;
        Ok(value)
    }

    /// 构造一条与全部分单同事务写入的批量回执。
    pub fn sales_return_batch(
        command: &CommandReceipt,
        result: SalesReturnCaseBatchResult,
        audit_event_id: String,
    ) -> Result<Self> {
        let receipt = Self {
            base: BaseModel::new(command.id().to_string()),
            command: StructuredCommandReceipt::from_command(command)?,
            result_schema_version: 1,
            result: ReturnsCommandResult::SalesReturnCaseBatch(result),
            audit_event_id,
        };
        receipt.validate()?;
        Ok(receipt)
    }

    /// 构造或回放时核对命令身份、结果模式版本、动作/资源/结果类型和审计关联。
    /// 有原单作用域时必须与结果身份一致，提交命令必须显式绑定原退款单或冲正单；软删除或关联损坏均按内部错误处理。
    pub fn validate(&self) -> Result<()> {
        self.command.validate().map_err(|_| corrupted())?;

        if self.result_schema_version != 1
            || self.base.id != self.command.command_id
            || self.base.is_deleted()
            || self.audit_event_id.trim().is_empty()
        {
            return Err(corrupted());
        }

        if let ReturnsCommandResult::SalesReturnCaseBatch(result) = &self.result {
            if self.command.action != "sales_return_case.create_batch"
                || self.command.resource_type != "sales_return_case"
                || self.command.scope_id.is_some()
            {
                return Err(corrupted());
            }
            return result.validate();
        }

        let result_id = self.result.id().ok_or_else(corrupted)?;
        if self.command.scope_id.as_deref().is_some_and(|id| id != result_id)
            || (matches!(
                self.command.action.as_str(),
                "customer_refund.submit"
                    | "supplier_refund.submit"
                    | "receipt_reversal.submit"
                    | "payment_reversal.submit"
                    | "sales_return_case.update"
                    | "sales_return_case.submit"
                    | "sales_return_case.cancel_approval"
                    | "sales_return_case.reship"
                    | "sales_return_case.warehouse_inspect"
                    | "sales_return_case.confirm_credit"
                    | "sales_return_case.waive_supplier_recovery"
                    | "sales_return_case.procurement_return"
                    | "sales_return_case.complete"
                    | "sales_return_case.void"
                    | "purchase_return_order.update"
                    | "purchase_return_order.submit"
                    | "purchase_return_order.cancel_approval"
                    | "purchase_return_order.outbound"
                    | "purchase_return_order.complete"
                    | "purchase_return_order.void"
            ) && self.command.scope_id.as_deref() != Some(result_id))
            || result_for_command(&self.command.action, &self.command.resource_type, result_id.to_string())?
                != self.result
        {
            return Err(corrupted());
        }
        Ok(())
    }

    /// 回放时先校验持久化回执，再与同一命令身份下的请求载荷比对。
    /// 匹配时只返回结果对象 ID，由调用方完成当前授权和视图读取；同键异载荷返回冲突，身份或结果损坏返回内部错误。
    pub fn resource_id(&self, command: &CommandReceipt) -> Result<String> {
        self.validate_replay(command)?;
        self.result.id().map(str::to_owned).ok_or_else(corrupted)
    }

    /// 校验同键载荷一致性后返回完整批量结果引用。
    pub fn batch_result(&self, command: &CommandReceipt) -> Result<SalesReturnCaseBatchResult> {
        self.validate_replay(command)?;
        match &self.result {
            ReturnsCommandResult::SalesReturnCaseBatch(result) => Ok(result.clone()),
            _ => Err(corrupted()),
        }
    }

    fn validate_replay(&self, command: &CommandReceipt) -> Result<()> {
        self.validate()?;
        match command.match_structured(&self.command) {
            StructuredReceiptMatch::SamePayload => Ok(()),
            StructuredReceiptMatch::DifferentPayload => {
                Err(crate::error::messages::command_receipt::submission_conflict())
            },
            StructuredReceiptMatch::Corrupted => Err(corrupted()),
        }
    }
}
// 按退款和收付款冲正的固定创建、提交动作识别强类型结果；未登记组合或空 ID 都视为回执损坏。
fn result_for_command(action: &str, resource_type: &str, id: String) -> Result<ReturnsCommandResult> {
    if id.trim().is_empty() {
        return Err(corrupted());
    }

    match (action, resource_type) {
        ("customer_refund.commit" | "customer_refund.submit", "customer_refund") => {
            Ok(ReturnsCommandResult::CustomerRefund(CustomerRefundId::new(id)))
        },
        ("supplier_refund.commit" | "supplier_refund.submit", "supplier_refund") => {
            Ok(ReturnsCommandResult::SupplierRefund(SupplierRefundId::new(id)))
        },
        ("receipt_reversal.commit", "receipt_reversal") => {
            Ok(ReturnsCommandResult::ReceiptReversal(ReceiptReversalId::new(id)))
        },
        ("payment_reversal.commit", "payment_reversal") => {
            Ok(ReturnsCommandResult::PaymentReversal(PaymentReversalId::new(id)))
        },
        ("receipt_reversal.submit", "receipt_reversal") => {
            Ok(ReturnsCommandResult::ReceiptReversal(ReceiptReversalId::new(id)))
        },
        ("payment_reversal.submit", "payment_reversal") => {
            Ok(ReturnsCommandResult::PaymentReversal(PaymentReversalId::new(id)))
        },
        (
            "sales_return_case.create"
            | "sales_return_case.update"
            | "sales_return_case.submit"
            | "sales_return_case.cancel_approval"
            | "sales_return_case.reship"
            | "sales_return_case.warehouse_inspect"
            | "sales_return_case.confirm_credit"
            | "sales_return_case.waive_supplier_recovery"
            | "sales_return_case.procurement_return"
            | "sales_return_case.complete"
            | "sales_return_case.void",
            "sales_return_case",
        ) => Ok(ReturnsCommandResult::SalesReturnCase(SalesReturnCaseId::new(id))),
        (
            "purchase_return_order.create"
            | "purchase_return_order.confirm_direct"
            | "purchase_return_order.update"
            | "purchase_return_order.submit"
            | "purchase_return_order.cancel_approval"
            | "purchase_return_order.outbound"
            | "purchase_return_order.complete"
            | "purchase_return_order.void",
            "purchase_return_order",
        ) => Ok(ReturnsCommandResult::PurchaseReturnOrder(PurchaseReturnOrderId::new(id))),
        _ => Err(corrupted()),
    }
}
// 回执损坏按内部错误暴露，不视为命令未执行，以免重试产生第二次业务效果。
fn corrupted() -> Error {
    crate::error::messages::command_receipt::command_invalid()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owned_results_bind_actions_payloads_and_fail_closed_on_damage() {
        for (action, resource_type) in [
            ("customer_refund.commit", "customer_refund"),
            ("supplier_refund.commit", "supplier_refund"),
            ("receipt_reversal.commit", "receipt_reversal"),
            ("payment_reversal.commit", "payment_reversal"),
            ("customer_refund.submit", "customer_refund"),
            ("supplier_refund.submit", "supplier_refund"),
            ("receipt_reversal.submit", "receipt_reversal"),
            ("payment_reversal.submit", "payment_reversal"),
        ] {
            let command = test_command(action, resource_type, 10);
            let mut receipt =
                ReturnsCommandReceipt::resource(&command, "result".to_string(), "audit".to_string()).unwrap();
            assert_eq!(receipt.resource_id(&command).unwrap(), "result");
            let changed = test_command(action, resource_type, 20);
            assert!(matches!(receipt.resource_id(&changed), Err(Error::ConflictError(_))));

            let encoded = serde_json::to_string(&receipt).unwrap();
            assert_eq!(serde_json::from_str::<ReturnsCommandReceipt>(&encoded).unwrap(), receipt);

            receipt.command.actor_id = "other".to_string();
            assert!(matches!(receipt.resource_id(&command), Err(Error::Internal(_))));
            receipt.command.actor_id = "actor".to_string();
            receipt.result_schema_version = 2;
            assert!(receipt.resource_id(&command).is_err());
        }

        let invalid =
            CommandReceipt::from_payload("receipt-", "actor", "unregistered", "other", "key", &10).unwrap();
        assert!(
            ReturnsCommandReceipt::resource(&invalid, "result".to_string(), "audit".to_string()).is_err()
        );
    }

    fn test_command(action: &str, resource_type: &str, version: u64) -> CommandReceipt {
        if action.ends_with(".submit") {
            CommandReceipt::from_resource_parts(
                "receipt-",
                "actor",
                action,
                resource_type,
                "result",
                "key",
                [version.to_string()],
            )
            .unwrap()
        } else {
            CommandReceipt::from_payload("receipt-", "actor", action, resource_type, "key", &version).unwrap()
        }
    }

    #[test]
    fn reversal_submission_results_require_the_exact_original_target() {
        let command = test_command("receipt_reversal.submit", "receipt_reversal", 7);
        assert!(ReturnsCommandReceipt::resource(&command, "wrong".to_string(), "audit".to_string()).is_err());

        let mut receipt =
            ReturnsCommandReceipt::resource(&command, "result".to_string(), "audit".to_string()).unwrap();
        receipt.result = ReturnsCommandResult::PaymentReversal(PaymentReversalId::new("result"));
        assert!(matches!(receipt.resource_id(&command), Err(Error::Internal(_))));
    }

    #[test]
    fn reship_command_receipt_roundtrips_for_sales_return_case() {
        let command = CommandReceipt::from_resource_parts(
            "src-reship-",
            "actor",
            "sales_return_case.reship",
            "sales_return_case",
            "src-1",
            "reship-key-1",
            ["2".to_string(), "srl-1:1".to_string()],
        )
        .unwrap();
        let receipt =
            ReturnsCommandReceipt::resource(&command, "src-1".to_string(), "audit-1".to_string()).unwrap();
        assert_eq!(receipt.resource_id(&command).unwrap(), "src-1");
        // 目标主键不匹配时必须拒绝构造（防止串单回放）。
        assert!(
            ReturnsCommandReceipt::resource(&command, "src-other".to_string(), "audit-1".to_string())
                .is_err()
        );
        let encoded = serde_json::to_string(&receipt).unwrap();
        assert_eq!(serde_json::from_str::<ReturnsCommandReceipt>(&encoded).unwrap(), receipt);
    }

    #[test]
    fn sales_and_purchase_return_command_receipts_roundtrip_and_enforce_scope() {
        for (action, resource_type) in [
            ("sales_return_case.create", "sales_return_case"),
            ("purchase_return_order.create", "purchase_return_order"),
        ] {
            let cmd = CommandReceipt::from_payload(
                "ret-create-",
                "actor",
                action,
                resource_type,
                "k-1",
                &vec!["parent-1".to_string(), "line-1:1".to_string()],
            )
            .unwrap();
            let receipt =
                ReturnsCommandReceipt::resource(&cmd, "created-id-1".to_string(), "audit-1".to_string())
                    .unwrap();
            assert_eq!(receipt.resource_id(&cmd).unwrap(), "created-id-1");
            let diff = CommandReceipt::from_payload(
                "ret-create-",
                "actor",
                action,
                resource_type,
                "k-1",
                &vec!["parent-1".to_string(), "line-1:2".to_string()],
            )
            .unwrap();
            assert!(matches!(receipt.resource_id(&diff), Err(Error::ConflictError(_))));
        }

        for (action, resource_type) in [
            ("sales_return_case.update", "sales_return_case"),
            ("sales_return_case.submit", "sales_return_case"),
            ("sales_return_case.cancel_approval", "sales_return_case"),
            ("sales_return_case.reship", "sales_return_case"),
            ("sales_return_case.warehouse_inspect", "sales_return_case"),
            ("sales_return_case.confirm_credit", "sales_return_case"),
            ("sales_return_case.waive_supplier_recovery", "sales_return_case"),
            ("sales_return_case.procurement_return", "sales_return_case"),
            ("sales_return_case.complete", "sales_return_case"),
            ("sales_return_case.void", "sales_return_case"),
            ("purchase_return_order.update", "purchase_return_order"),
            ("purchase_return_order.submit", "purchase_return_order"),
            ("purchase_return_order.cancel_approval", "purchase_return_order"),
            ("purchase_return_order.outbound", "purchase_return_order"),
            ("purchase_return_order.complete", "purchase_return_order"),
            ("purchase_return_order.void", "purchase_return_order"),
        ] {
            let cmd = CommandReceipt::from_resource_parts(
                "ret-op-",
                "actor",
                action,
                resource_type,
                "doc-1",
                "k-2",
                ["1".to_string(), "撤回原因".to_string()],
            )
            .unwrap();
            let receipt =
                ReturnsCommandReceipt::resource(&cmd, "doc-1".to_string(), "audit-2".to_string()).unwrap();
            assert_eq!(receipt.resource_id(&cmd).unwrap(), "doc-1");
            let encoded = serde_json::to_string(&receipt).unwrap();
            assert_eq!(serde_json::from_str::<ReturnsCommandReceipt>(&encoded).unwrap(), receipt);
            let diff = CommandReceipt::from_resource_parts(
                "ret-op-",
                "actor",
                action,
                resource_type,
                "doc-1",
                "k-2",
                ["2".to_string(), "其他原因".to_string()],
            )
            .unwrap();
            assert!(matches!(receipt.resource_id(&diff), Err(Error::ConflictError(_))));
            assert!(
                ReturnsCommandReceipt::resource(&cmd, "doc-other".to_string(), "audit-2".to_string())
                    .is_err()
            );
        }
    }
}

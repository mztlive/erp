use bpm::model::CommandPayloadField;
use erp_inventory::{
    StockAdjustmentLineUpdate, StockAdjustmentLineUpdateInput, SubmitStockAdjustmentRequest,
};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::service::approval::execution::idempotency::{
    PreparedCommandIdentity, normalize_idempotency_key, specialized_start_identity, start_scope_candidates,
};
use erp_workflow::service::approval::process_kind::process_kind_of;

use crate::{Error, Result};

const STOCK_ADJUSTMENT_START_VARIANT: &str = "STOCK_ADJUSTMENT_SUBMISSION";

// 返回库存调整启动命令的当前 V3 作用域。
//
// `adjustment_id` 为库存调整单主键；`target_subject_version` 为本次启动冻结的主题版本。返回仅含当前 V3 作用域的列表。
//
// 作用域构造失败时返回下层对应错误。
pub(super) fn stock_adjustment_start_scopes(
    adjustment_id: &str,
    target_subject_version: u32,
) -> Result<Vec<String>> {
    let kind = process_kind_of(DocumentType::StockAdjustment);
    start_scope_candidates(
        kind.as_str(),
        DocumentType::StockAdjustment.as_str(),
        adjustment_id,
        target_subject_version,
    )
    .map_err(Error::from)
}

// 构造库存调整完整提交载荷的当前 V3 身份。
//
// `adjustment_id` 为库存调整单主键；`req` 为库存调整提交载荷；`actor_id` 为提交人标识；`binding_id` 为冻结的审批定义标识；`definition_version`
// 为冻结的定义版本。返回当前 V3 身份。幂等键非法、明细无法规范化，或身份构造失败时返回对应错误。
pub(super) fn stock_adjustment_start_identity(
    adjustment_id: &str,
    req: &SubmitStockAdjustmentRequest,
    actor_id: &str,
    binding_id: &str,
    definition_version: u32,
) -> Result<PreparedCommandIdentity> {
    let key = normalize_idempotency_key(&req.idempotency_key)?;
    let process_kind = process_kind_of(DocumentType::StockAdjustment);
    let payload = StartPayload::new(req)?;
    specialized_start_identity(
        key,
        process_kind.as_str(),
        DocumentType::StockAdjustment.as_str(),
        adjustment_id,
        req.expected_subject_version,
        STOCK_ADJUSTMENT_START_VARIANT,
        payload.fields(req, actor_id, binding_id, definition_version),
    )
    .map_err(Error::from)
}

/// 规范化启动摘要所需的拥有数据；字段视图只负责序列化，不改变领域校验。
struct StartPayload {
    lines: Vec<(String, String, String)>,
    balances: Vec<(String, u64)>,
    occurred_at: String,
}

impl StartPayload {
    fn new(req: &SubmitStockAdjustmentRequest) -> Result<Self> {
        let mut lines = build_adjustment_line_updates(&req.lines)?
            .into_iter()
            .map(|line| {
                (
                    line.line_id,
                    line.quantity.to_decimal().normalize().to_string(),
                    line.direction.map(|value| value.as_str()).unwrap_or("").to_string(),
                )
            })
            .collect::<Vec<_>>();
        lines.sort();
        let mut balances = req
            .balances
            .iter()
            .map(|balance| (balance.balance_id.clone(), balance.expected_version))
            .collect::<Vec<_>>();
        balances.sort();
        let occurred_at = req.occurred_at.to_string();
        Ok(Self { lines, balances, occurred_at })
    }

    fn fields<'a>(
        &'a self,
        req: &'a SubmitStockAdjustmentRequest,
        actor_id: &'a str,
        binding_id: &'a str,
        definition_version: u32,
    ) -> Vec<CommandPayloadField<'a>> {
        let line_fields = self
            .lines
            .iter()
            .map(|(line_id, quantity, direction)| {
                CommandPayloadField::Sequence(vec![
                    CommandPayloadField::Text(line_id),
                    CommandPayloadField::Text(quantity),
                    CommandPayloadField::Text(direction),
                ])
            })
            .collect::<Vec<_>>();
        let balance_fields = self
            .balances
            .iter()
            .map(|(balance_id, expected_version)| {
                CommandPayloadField::Sequence(vec![
                    CommandPayloadField::Text(balance_id),
                    CommandPayloadField::U64(*expected_version),
                ])
            })
            .collect::<Vec<_>>();
        let mut fields = vec![
            CommandPayloadField::Text(binding_id),
            CommandPayloadField::U32(definition_version),
            CommandPayloadField::U64(req.expected_version),
            CommandPayloadField::U32(req.expected_subject_version),
            CommandPayloadField::Text(req.reason_type.as_str()),
            CommandPayloadField::Sequence(line_fields),
            CommandPayloadField::Sequence(balance_fields),
            CommandPayloadField::Text(req.note.trim()),
            CommandPayloadField::Text(&self.occurred_at),
            CommandPayloadField::Text(actor_id),
        ];
        if let Some(reason) = req.resubmission_reason.as_deref() {
            fields.push(CommandPayloadField::Text("resubmission_reason"));
            fields.push(CommandPayloadField::Text(reason.trim()));
        }
        fields
    }
}

// 未知结果查询仅接受当前 V3 作用域与 `v3:` 摘要配对。
//
// `scope_id` 为收据上的作用域；`payload_digest` 为收据上的载荷摘要；`scopes` 为当前 V3 作用域列表；长度不是 1 时一律拒绝。
//
// 当前作用域配 `v3:` 摘要时返回 `true`。
pub(super) fn is_supported_start_receipt_identity(
    scope_id: &str,
    payload_digest: &str,
    scopes: &[String],
) -> bool {
    let [current_scope] = scopes else {
        return false;
    };
    scope_id == current_scope && has_versioned_sha256(payload_digest, "v3:")
}

fn has_versioned_sha256(value: &str, prefix: &str) -> bool {
    value.strip_prefix(prefix).is_some_and(has_bare_sha256)
}

fn has_bare_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// 把服务输入转换为已解析的调整明细更新值对象。
///
/// `updates` 为客户端提交的明细更新。返回完成主键规范化与数量解析的值对象集合。行主键或数量非法时返回 `ValidationError`。
pub fn build_adjustment_line_updates(
    updates: &[StockAdjustmentLineUpdateInput],
) -> Result<Vec<StockAdjustmentLineUpdate>> {
    erp_inventory::build_adjustment_line_updates(updates).map_err(Error::from)
}

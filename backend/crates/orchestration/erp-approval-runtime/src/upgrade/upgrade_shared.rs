//! 审批升级共享校验：身份、单据类型与初始状态门禁。
//!
//! 本模块收拢 `build_facts` 与各 `ensure_*_state` 纯判定；`load` 与 Fresh
//! 门禁的按单据实现见 [`upgrade_documents`]，分类表与入口见 [`upgrade_subject`]。

use erp_query_error::{Error, Result};
use erp_sales::entity::sales_order::BusinessType;
use erp_workflow::entity::document_registry::DocumentType;

use super::sales_subject::document_type_of_sales_business;
use super::upgrade_subject::ApprovalUpgradeSubjectFacts;

// 审批绑定升级进入 Fresh 分支时，比对重读的业务主键和版本，防止在已变化的对象上使用先前事实。
//
// 调用参数：
// * `facts` - 先前加载的强业务事实。
// * `actual_id` - 本次重读到的主键。
// * `actual_version` - 本次重读到的版本。
//
// 主键与版本都一致时返回。
//
// 主键不一致时返回内部错误；版本变化时返回冲突。
pub(crate) fn ensure_fresh_subject_identity(
    facts: &ApprovalUpgradeSubjectFacts,
    actual_id: &str,
    actual_version: u64,
) -> Result<()> {
    if facts.document_id != actual_id {
        return Err(super::errors::fresh_subject_id_mismatch());
    }
    if facts.business_object_version != actual_version {
        return Err(super::errors::approval_upgrade_subject_changed());
    }
    Ok(())
}

// 核对审批升级主体校验边界时，拒绝空主键和未修剪主键，并要求能构成主体引用。
//
// 调用参数：
// * `document_type` - 单据类型。
// * `document_id` - 待校验主键。
//
// 主键可用时返回。
//
// 主键为空、含首尾空白，或主体引用构造失败时返回校验错误。
pub(crate) fn ensure_exact_document_id(document_type: DocumentType, document_id: &str) -> Result<()> {
    if document_id.is_empty() || document_id.trim() != document_id {
        return Err(super::errors::approval_document_id_invalid());
    }
    erp_workflow::service::approval::document_runtime::read_subject_ref(document_type, document_id)?;
    Ok(())
}

// 核对审批升级主体校验边界时，要求销售单业务性质映射出的单据类型与请求类型相同。
//
// 调用参数：
// * `requested` - 请求单据类型。
// * `actual` - 销售单上的业务性质。
//
// 两者一致时返回。
//
// 类型不一致时返回校验错误。
pub(crate) fn ensure_sales_document_type(requested: DocumentType, actual: BusinessType) -> Result<()> {
    let actual = document_type_of_sales_business(actual);
    if actual != requested {
        return Err(super::errors::sales_document_type_mismatch(requested.label(), actual.label()));
    }
    Ok(())
}

// 核对审批升级主体校验边界时，要求销售业务性质只映射到销售单或卡券销售单。
//
// 调用参数：
// * `actual` - 来源销售单业务性质。
//
// 映射为上述两种类型时返回。
//
// 映射到其他类型时返回内部错误。
pub(crate) fn ensure_known_sales_business_type(actual: BusinessType) -> Result<()> {
    match document_type_of_sales_business(actual) {
        DocumentType::SalesOrder | DocumentType::VoucherSalesOrder => Ok(()),
        _ => Err(super::errors::sales_business_type_unmapped()),
    }
}

// 核对审批升级主体校验边界时，要求来源销售单是实物及服务销售。
//
// 调用参数：
// * `actual` - 来源销售单业务性质。
// * `target` - 正在加载的目标单据类型，只用于错误文案。
//
// 来源为实物及服务时返回。
//
// 来源不是实物及服务时返回校验错误。
pub(crate) fn ensure_goods_service_source(actual: BusinessType, target: DocumentType) -> Result<()> {
    if actual != BusinessType::GoodsService {
        return Err(super::errors::purchase_source_requires_goods_or_service_sale(target.label()));
    }
    Ok(())
}

pub(super) fn require_initial_draft(initial: bool, kind: DocumentType) -> Result<()> {
    if !initial {
        return Err(super::errors::draft_approval_upgrade_blocked(kind));
    }
    Ok(())
}

// 生成审批升级主体校验视图时，用强实体字段组装升级事实，不读取注册投影。
//
// 调用参数：
// * `document_type` - 已核验的单据类型。
// * `requested_id` - 查询使用的主键。
// * `actual_id` - 实体主键。
// * `business_object_version` - 实体版本。
// * `document_no` - 正式单号；没有时为空字符串。
// * `responsible_org_id` - 责任组织，或固定父链给出的组织。
// * `creator_id` - 不可变创建人。
//
// 返回字段完整的强业务事实。
//
// 查询主键与实体主键不一致、版本为 0，或责任组织、创建人空白或未修剪时返回内部错误。
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_facts(
    document_type: DocumentType,
    requested_id: &str,
    actual_id: &str,
    business_object_version: u64,
    document_no: String,
    responsible_org_id: &str,
    creator_id: &str,
    source: (&str, &str),
) -> Result<ApprovalUpgradeSubjectFacts> {
    if requested_id != actual_id {
        return Err(super::errors::business_facts_query_id_mismatch());
    }
    if business_object_version == 0 {
        return Err(super::errors::business_facts_version_invalid());
    }
    ensure_exact_nonempty_fact(responsible_org_id, super::errors::approval_responsible_org_invalid)?;
    ensure_exact_nonempty_fact(creator_id, super::errors::approval_creator_invalid)?;
    ensure_exact_nonempty_fact(source.0, super::errors::approval_source_resource_invalid)?;
    ensure_exact_nonempty_fact(source.1, super::errors::approval_source_identity_invalid)?;

    Ok(ApprovalUpgradeSubjectFacts {
        document_type,
        document_id: actual_id.to_string(),
        business_object_version,
        document_no,
        responsible_org_id: responsible_org_id.to_string(),
        creator_id: creator_id.to_string(),
        source_resource: source.0.to_string(),
        source_id: source.1.to_string(),
    })
}

// 核对审批升级主体校验边界时，要求事实字段非空且不含首尾空白。
//
// 调用参数：
// * `value` - 待校验字段。
// * `error` - 失败时构造对应的内部错误。
//
// 字段可用时返回。
//
// 字段为空或含首尾空白时返回内部错误。
fn ensure_exact_nonempty_fact(value: &str, error: impl FnOnce() -> Error) -> Result<()> {
    if value.is_empty() || value.trim() != value {
        return Err(error());
    }
    Ok(())
}

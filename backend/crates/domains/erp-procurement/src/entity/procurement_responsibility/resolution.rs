//! 采购责任上下文与确定性规则优先级解析。

use std::collections::HashSet;

use erp_core::ids::{ProductCategoryId, SkuId};
use erp_core::validation::{normalize_required_text, normalize_required_text_ref};
use erp_core::{Error, Result};
use erp_identity::AccountSummary;

use super::rule::{ProcurementResponsibilityRule, ProcurementResponsibilityRuleType};
use crate::entity::facts::ProductKind;

const LINE_KEY_MAX_LEN: usize = 128;
const RESOLUTION_BATCH_MAX_LINES: usize = 200;

/// 单条采购责任解析输入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcurementResponsibilityResolutionLine {
    /// 调用方稳定行键。
    pub line_key: String,
    /// 精确 SKU。
    pub sku_id: SkuId,
}

impl ProcurementResponsibilityResolutionLine {
    /// 创建规范化的单行解析输入。
    ///
    /// 返回行键已规范化的解析输入。行键为空或过长时返回错误。
    ///
    /// `line_key` 为调用方稳定行键。
    pub fn new(line_key: String, sku_id: SkuId) -> Result<Self> {
        Ok(Self {
            line_key: normalize_required_text(
                line_key,
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_KEY_REQUIRED,
                LINE_KEY_MAX_LEN,
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_TOO_LONG,
            )?,
            sku_id,
        })
    }
}

/// 已校验行数与稳定行键唯一性的批量解析输入。
#[derive(Debug, Clone, Copy)]
pub struct ProcurementResponsibilityResolutionBatch<'a> {
    lines: &'a [ProcurementResponsibilityResolutionLine],
}

impl<'a> ProcurementResponsibilityResolutionBatch<'a> {
    /// 校验并借用一批采购责任解析行。
    ///
    /// 返回保持原始顺序的只读批量输入。行数不在 1 至 200、行键为空/过长或出现重复行键时返回错误。
    ///
    /// `lines` 为待解析的稳定业务行。
    pub fn new(lines: &'a [ProcurementResponsibilityResolutionLine]) -> Result<Self> {
        if lines.is_empty() || lines.len() > RESOLUTION_BATCH_MAX_LINES {
            return Err(Error::from(
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_REQUIRED,
            ));
        }

        let mut keys = HashSet::with_capacity(lines.len());
        for line in lines {
            let normalized = normalize_required_text_ref(
                &line.line_key,
                crate::error::messages::procurement_responsibility::PROCUREMENT_RESPONSIBILITY_PROCUREMENT_PARSE_REQUIRED,
                LINE_KEY_MAX_LEN,
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_KEY_TOO_LONG,
            )?;
            if normalized != line.line_key {
                return Err(Error::from(crate::error::messages::procurement_responsibility::RESOLUTION_LINE_KEY_REQUIRES_CANONICAL_VALUE));
            }
            if !keys.insert(line.line_key.as_str()) {
                return Err(Error::from(
                    crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_DISALLOWED,
                ));
            }
        }
        Ok(Self { lines })
    }

    /// 借用按请求顺序排列的采购责任解析行，方便调用方逐行匹配原输入。
    pub fn lines(self) -> &'a [ProcurementResponsibilityResolutionLine] {
        self.lines
    }
}

/// 已验证为可登录后台账号的具体采购负责人。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EligibleProcurementOwner {
    user_id: String,
    name: String,
}

impl EligibleProcurementOwner {
    /// 从统一账号事实形成采购负责人值对象。
    ///
    /// 身份域确认账号为启用后台账号时返回负责人身份与姓名。账号不可登录或不是后台管理员时返回 `LogicError`。
    ///
    /// `account` 为当前账号主数据。
    pub fn from_account(account: &AccountSummary) -> Result<Self> {
        if !account.is_active_backoffice() {
            return Err(Error::from(
                crate::error::messages::procurement_responsibility::PROCUREMENT_OWNER_LOGIN_REQUIRED,
            ));
        }
        Ok(Self { user_id: account.id.clone(), name: account.display_name.clone() })
    }

    /// 借用解析出的负责人账号 ID，供分配结果和后续责任校验使用。
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    /// 借用账号主数据里的当前姓名，供采购责任解析结果展示。
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// 采购责任解析结果的稳定身份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcurementResponsibilityResolutionIdentity {
    /// 调用方稳定行键。
    pub line_key: String,
    /// 具体负责人账号 ID。
    pub owner_user_id: String,
    /// 命中规则 ID。
    pub rule_id: String,
    /// 命中规则类型。
    pub rule_type: ProcurementResponsibilityRuleType,
}

impl ProcurementResponsibilityResolutionIdentity {
    /// 创建用于计划重验的稳定责任身份。
    ///
    /// 返回忽略展示姓名的稳定责任身份。行键、负责人或规则 ID 为空时返回错误。
    ///
    /// `line_key` 为调用方稳定行键。
    pub fn new(
        line_key: String,
        owner_user_id: String,
        rule_id: String,
        rule_type: ProcurementResponsibilityRuleType,
    ) -> Result<Self> {
        Ok(Self {
            line_key: normalize_required_text(
                line_key,
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_KEY_REQUIRED,
                LINE_KEY_MAX_LEN,
                crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_TOO_LONG,
            )?,
            owner_user_id: normalize_required_text(
                owner_user_id,
                crate::error::messages::procurement_responsibility::PROCUREMENT_RESPONSIBILITY_PROCUREMENT_OWNER_REQUIRED,
                128,
                crate::error::messages::procurement_responsibility::PROCUREMENT_OWNER_TOO_LONG,
            )?,
            rule_id: normalize_required_text(rule_id, crate::error::messages::procurement_responsibility::PROCUREMENT_REQUIRED, 128, crate::error::messages::procurement_responsibility::PROCUREMENT_TOO_LONG)?,
            rule_type,
        })
    }
}

/// 单条采购需求行的责任解析事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcurementResponsibilityContext {
    /// 精确 SKU。
    pub sku_id: SkuId,
    /// 从当前分类开始到根分类的有序链。
    pub category_chain: Vec<ProductCategoryId>,
    /// 商品业务类型。
    pub product_kind: ProductKind,
}

impl ProcurementResponsibilityContext {
    /// 创建规范化责任解析上下文。分类链为空或重复时返回错误。
    ///
    /// `category_chain` 为当前分类到根分类的有序链。
    pub fn new(
        sku_id: SkuId,
        category_chain: Vec<ProductCategoryId>,
        product_kind: ProductKind,
    ) -> Result<Self> {
        ensure_category_chain(&category_chain)?;
        Ok(Self { sku_id, category_chain, product_kind })
    }
}

/// 启用采购责任规则的确定性解析集合。
pub struct ProcurementResponsibilityRuleSet<'a> {
    rules: Vec<&'a ProcurementResponsibilityRule>,
}

impl<'a> ProcurementResponsibilityRuleSet<'a> {
    /// 从规则实体构造只包含启用规则的解析集合。返回保持输入顺序但解析结果不依赖该顺序的规则集合。
    ///
    /// `rules` 为当前可见规则实体。
    pub fn new(rules: &'a [ProcurementResponsibilityRule]) -> Self {
        Self { rules: rules.iter().filter(|rule| rule.is_active()).collect() }
    }

    /// 按合同优先级解析唯一具体责任规则。
    ///
    /// 返回唯一命中的规则引用。任一同层多命中、分类链非法或最终没有默认调度人时返回错误；高层零命中才继续低层。
    ///
    /// `context` 为 SKU、分类链与 ProductKind 事实。
    pub fn resolve(
        &self,
        context: &ProcurementResponsibilityContext,
    ) -> Result<&'a ProcurementResponsibilityRule> {
        if let Some(rule) = self.unique_match(ProcurementResponsibilityRuleType::Sku, |rule| {
            rule.sku_id.as_ref() == Some(&context.sku_id)
        })? {
            return Ok(rule);
        }

        if let Some(rule) = self.resolve_category_chain(&context.category_chain)? {
            return Ok(rule);
        }

        if let Some(rule) = self.unique_match(ProcurementResponsibilityRuleType::ProductKind, |rule| {
            rule.product_kind == Some(context.product_kind)
        })? {
            return Ok(rule);
        }

        self.unique_match(ProcurementResponsibilityRuleType::DefaultDispatcher, |_| true)?.ok_or_else(|| {
            Error::from(crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_FAILED)
        })
    }

    /// 询价整单优先选择询价池；未配置时沿用商品规则与通用兜底。
    ///
    /// 唯一启用询价规则，或常规规则解析结果。询价规则多命中或常规解析失败时拒绝。
    pub fn resolve_inquiry(
        &self,
        context: &ProcurementResponsibilityContext,
    ) -> Result<&'a ProcurementResponsibilityRule> {
        if let Some(rule) = self.unique_match(ProcurementResponsibilityRuleType::Inquiry, |_| true)? {
            return Ok(rule);
        }
        self.resolve(context)
    }

    // 按当前分类到父分类的顺序逐级解析分类规则。
    //
    // 返回首个层级的唯一命中；全链零命中返回 `None`。任一分类层多命中时返回错误。
    //
    // `category_chain` 为当前分类到根分类的有序链。
    fn resolve_category_chain(
        &self,
        category_chain: &[ProductCategoryId],
    ) -> Result<Option<&'a ProcurementResponsibilityRule>> {
        for category_id in category_chain {
            let matched = self.unique_match(ProcurementResponsibilityRuleType::Category, |rule| {
                rule.category_id.as_ref() == Some(category_id)
            })?;
            if matched.is_some() {
                return Ok(matched);
            }
        }
        Ok(None)
    }

    // 在一个规则层内要求零或唯一命中。
    //
    // 零命中返回 `None`，唯一命中返回规则。同层多命中时返回失败关闭错误。
    //
    // `rule_type` 为当前规则层。
    fn unique_match<F>(
        &self,
        rule_type: ProcurementResponsibilityRuleType,
        predicate: F,
    ) -> Result<Option<&'a ProcurementResponsibilityRule>>
    where
        F: Fn(&ProcurementResponsibilityRule) -> bool,
    {
        let mut matched =
            self.rules.iter().copied().filter(|rule| rule.rule_type == rule_type && predicate(rule));
        let first = matched.next();
        if first.is_some() && matched.next().is_some() {
            let rule_label = match rule_type {
                ProcurementResponsibilityRuleType::Inquiry => "询价",
                ProcurementResponsibilityRuleType::Sku => "SKU",
                ProcurementResponsibilityRuleType::Category => "分类",
                ProcurementResponsibilityRuleType::ProductKind => "商品类型",
                ProcurementResponsibilityRuleType::DefaultDispatcher => "默认分配",
            };
            return Err(Error::from(crate::error::formatting::procurement_responsibility!(
                procurement_owner_failed,
                rule_label = rule_label
            )));
        }
        Ok(first)
    }
}

// 校验分类链非空且不重复。
//
// 分类链可用于父级回退时返回 `Ok(())`。分类链为空或出现重复节点时返回错误。
//
// `category_chain` 为当前分类到根分类的有序链。
fn ensure_category_chain(category_chain: &[ProductCategoryId]) -> Result<()> {
    if category_chain.is_empty() {
        return Err(Error::from(
            crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_MISSING,
        ));
    }
    let mut seen = HashSet::new();
    if category_chain.iter().any(|category| !seen.insert(category.as_ref())) {
        return Err(Error::from(
            crate::error::messages::procurement_responsibility::PROCUREMENT_PARSE_INVALID,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_core::ids::ProcurementResponsibilityRuleId;

    use super::*;
    use crate::entity::facts::ProductKind;
    use crate::entity::procurement_responsibility::{EnableStatus, ProcurementResponsibilityRuleData};

    fn rule(
        id: &str,
        rule_type: ProcurementResponsibilityRuleType,
        sku_id: Option<&str>,
        category_id: Option<&str>,
        product_kind: Option<ProductKind>,
        owner: &str,
    ) -> ProcurementResponsibilityRule {
        ProcurementResponsibilityRule::new(
            ProcurementResponsibilityRuleId::new(id),
            ProcurementResponsibilityRuleData {
                rule_type,
                sku_id: sku_id.map(SkuId::new),
                category_id: category_id.map(ProductCategoryId::new),
                product_kind,
                owner_user_ids: vec![owner.to_string()],
                strategy: Default::default(),
                status: EnableStatus::Active,
            },
            "admin-1",
        )
        .unwrap()
    }

    fn context() -> ProcurementResponsibilityContext {
        ProcurementResponsibilityContext::new(
            SkuId::new("sku-1"),
            vec![ProductCategoryId::new("cat-child"), ProductCategoryId::new("cat-parent")],
            ProductKind::Physical,
        )
        .unwrap()
    }

    fn owner_account(can_login: bool) -> AccountSummary {
        AccountSummary::new("owner-1", AccountKind::Admin, can_login).with_display_name("采购员")
    }

    #[test]
    fn resolution_batch_requires_unique_normalized_line_keys() {
        let first = ProcurementResponsibilityResolutionLine::new(" line-1 ".to_string(), SkuId::new("sku-1"))
            .unwrap();
        assert_eq!(first.line_key, "line-1");
        assert!(ProcurementResponsibilityResolutionBatch::new(std::slice::from_ref(&first)).is_ok());

        let duplicate = vec![first.clone(), first];
        assert!(ProcurementResponsibilityResolutionBatch::new(&duplicate).is_err());
        assert!(ProcurementResponsibilityResolutionBatch::new(&[]).is_err());
    }

    #[test]
    fn eligible_owner_accepts_only_active_backoffice_account() {
        let active = owner_account(true);
        let owner = EligibleProcurementOwner::from_account(&active).unwrap();
        assert_eq!(owner.user_id(), "owner-1");
        assert_eq!(owner.name(), "采购员");

        let suspended = owner_account(false);
        assert!(EligibleProcurementOwner::from_account(&suspended).is_err());
    }

    #[test]
    fn resolution_identity_ignores_display_name_by_construction() {
        let left = ProcurementResponsibilityResolutionIdentity::new(
            "line-1".to_string(),
            "owner-1".to_string(),
            "rule-1".to_string(),
            ProcurementResponsibilityRuleType::Sku,
        )
        .unwrap();
        let right = left.clone();
        assert_eq!(left, right);
        assert!(
            ProcurementResponsibilityResolutionIdentity::new(
                "line-1".to_string(),
                " ".to_string(),
                "rule-1".to_string(),
                ProcurementResponsibilityRuleType::Sku,
            )
            .is_err()
        );
    }

    #[test]
    fn resolver_obeys_priority_and_parent_fallback() {
        let rules = vec![
            rule(
                "default",
                ProcurementResponsibilityRuleType::DefaultDispatcher,
                None,
                None,
                None,
                "default-owner",
            ),
            rule(
                "kind",
                ProcurementResponsibilityRuleType::ProductKind,
                None,
                None,
                Some(ProductKind::Physical),
                "kind-owner",
            ),
            rule(
                "parent",
                ProcurementResponsibilityRuleType::Category,
                None,
                Some("cat-parent"),
                None,
                "parent-owner",
            ),
            rule("sku", ProcurementResponsibilityRuleType::Sku, Some("sku-1"), None, None, "sku-owner"),
        ];

        let set = ProcurementResponsibilityRuleSet::new(&rules);
        assert_eq!(set.resolve(&context()).unwrap().owner_user_ids[0], "sku-owner");

        let without_sku = ProcurementResponsibilityRuleSet::new(&rules[..3]);
        assert_eq!(without_sku.resolve(&context()).unwrap().owner_user_ids[0], "parent-owner");

        let kind_only = vec![rules[0].clone(), rules[1].clone()];
        assert_eq!(
            ProcurementResponsibilityRuleSet::new(&kind_only).resolve(&context()).unwrap().owner_user_ids[0],
            "kind-owner"
        );

        assert_eq!(
            ProcurementResponsibilityRuleSet::new(&rules[..1]).resolve(&context()).unwrap().owner_user_ids[0],
            "default-owner"
        );
    }

    #[test]
    fn resolver_fails_closed_for_conflicts_invalid_chain_and_missing_default() {
        let duplicate_defaults = vec![
            rule("d-1", ProcurementResponsibilityRuleType::DefaultDispatcher, None, None, None, "buyer-1"),
            rule("d-2", ProcurementResponsibilityRuleType::DefaultDispatcher, None, None, None, "buyer-2"),
        ];
        assert!(
            ProcurementResponsibilityRuleSet::new(&duplicate_defaults)
                .resolve(&context())
                .unwrap_err()
                .to_string()
                .contains("多条")
        );

        assert!(
            ProcurementResponsibilityRuleSet::new(&[])
                .resolve(&context())
                .unwrap_err()
                .to_string()
                .contains("默认调度人")
        );

        assert!(
            ProcurementResponsibilityContext::new(SkuId::new("sku-1"), Vec::new(), ProductKind::Physical,)
                .is_err()
        );
        assert!(
            ProcurementResponsibilityContext::new(
                SkuId::new("sku-1"),
                vec![ProductCategoryId::new("cat-1"), ProductCategoryId::new("cat-1")],
                ProductKind::Physical,
            )
            .is_err()
        );
    }
}

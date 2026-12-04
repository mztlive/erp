//! 商品和供给列表按现行采购责任规则筛选候选负责人。

use std::collections::HashSet;

use erp_core::ids::{ProductCategoryId, SkuId};

use super::{ProcurementResponsibilityContext, ProcurementResponsibilityRuleSet};
use crate::entity::facts::ProductKind;

const AUTHORIZED_ID_LIMIT: usize = 10_000;

/// 商品与供给查询共用的采购负责人候选数量上限。
pub fn ensure_authorized_count(count: usize) -> crate::Result<()> {
    if count > AUTHORIZED_ID_LIMIT {
        return Err(crate::error::messages::procurement_responsibility::owner_filter_limit());
    }
    Ok(())
}

// 应用商品采购负责人筛选时，以现行规则判定单个 SKU 的负责人是否命中，分类顺序由读取链保持。
//
// 调用参数：
// * `kind` - 商品类型
// * `sku_id` - SKU 身份
// * `chain` - 从当前分类到根的链，含读取时缺失的末节点
// * `rule_set` - 本次请求读取的采购责任规则
// * `wanted` - 请求的负责人集合
//
// 返回负责人是否命中；无规则或上下文非法时返回 `false`。
//
// 失败边界：
// 无；不改变列表对非法关联的跳过策略。
pub fn matches_procurement_owner(
    kind: ProductKind,
    sku_id: &str,
    chain: Vec<ProductCategoryId>,
    rule_set: &ProcurementResponsibilityRuleSet<'_>,
    wanted: &HashSet<&str>,
) -> bool {
    let Ok(context) = ProcurementResponsibilityContext::new(SkuId::new(sku_id), chain, kind) else {
        return false;
    };
    rule_set
        .resolve(&context)
        .is_ok_and(|rule| rule.owner_user_ids.iter().any(|owner| wanted.contains(owner.as_str())))
}

#[cfg(test)]
mod tests {
    use erp_core::ids::ProcurementResponsibilityRuleId;

    use super::*;
    use crate::entity::procurement_responsibility::{
        EnableStatus, ProcurementResponsibilityRule, ProcurementResponsibilityRuleData,
        ProcurementResponsibilityRuleType,
    };

    #[test]
    fn authorized_count_preserves_limit_and_validation_message() {
        for count in [0, 10_000] {
            assert!(ensure_authorized_count(count).is_ok());
        }
        for count in [10_001, usize::MAX] {
            assert!(matches!(
                ensure_authorized_count(count),
                Err(crate::Error::ValidationError(message))
                    if message == "采购负责人筛选超过上限，请收窄组织或维护人条件"
            ));
        }
    }

    // 处理商品采购负责人筛选时，创建用于实际负责人匹配的现行规则。
    fn rule(
        id: &str,
        rule_type: ProcurementResponsibilityRuleType,
        sku: Option<&str>,
        category: Option<&str>,
        kind: Option<ProductKind>,
        owner: &str,
    ) -> ProcurementResponsibilityRule {
        ProcurementResponsibilityRule::new(
            ProcurementResponsibilityRuleId::new(id),
            ProcurementResponsibilityRuleData {
                rule_type,
                sku_id: sku.map(SkuId::new),
                category_id: category.map(ProductCategoryId::new),
                product_kind: kind,
                owner_user_ids: vec![owner.to_string()],
                strategy: Default::default(),
                status: EnableStatus::Active,
            },
            "admin",
        )
        .unwrap()
    }

    // 处理商品采购负责人筛选时，生成当前分类与祖先分类顺序。
    fn chain() -> Vec<ProductCategoryId> {
        ["leaf", "parent"].map(ProductCategoryId::new).to_vec()
    }

    #[test]
    // 应用商品采购负责人筛选时，商品类型均保持对应的采购类型规则，防止跨类型命中。
    fn owner_filter_matches_each_product_kind() {
        for kind in
            [ProductKind::Physical, ProductKind::Virtual, ProductKind::OfflineService, ProductKind::Voucher]
        {
            let rules = [rule(
                "kind",
                ProcurementResponsibilityRuleType::ProductKind,
                None,
                None,
                Some(kind),
                "owner",
            )];
            let rule_set = ProcurementResponsibilityRuleSet::new(&rules);
            assert!(matches_procurement_owner(kind, "sku", chain(), &rule_set, &HashSet::from(["owner"])));
            assert!(!matches_procurement_owner(kind, "sku", chain(), &rule_set, &HashSet::from(["other"])));
        }
    }

    #[test]
    // 应用商品采购负责人筛选时，继续按 SKU、当前分类、父分类、类型、默认负责人优先级匹配。
    fn procurement_owner_matching_preserves_rule_priority_and_nearest_category() {
        let rules = [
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
                Some("parent"),
                None,
                "parent-owner",
            ),
            rule("leaf", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "leaf-owner"),
            rule("sku", ProcurementResponsibilityRuleType::Sku, Some("sku"), None, None, "sku-owner"),
        ];

        for (length, expected_owner) in [
            (5, "sku-owner"),
            (4, "leaf-owner"),
            (3, "parent-owner"),
            (2, "kind-owner"),
            (1, "default-owner"),
        ] {
            let rule_set = ProcurementResponsibilityRuleSet::new(&rules[..length]);
            assert!(matches_procurement_owner(
                ProductKind::Physical,
                "sku",
                chain(),
                &rule_set,
                &HashSet::from([expected_owner])
            ));
        }

        let rule_set = ProcurementResponsibilityRuleSet::new(&rules[..4]);
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            chain(),
            &rule_set,
            &HashSet::from(["parent-owner"])
        ));
    }

    #[test]
    // 应用商品采购负责人筛选时，缺失规则、同层歧义和非法上下文仍跳过，不扩大负责人匹配范围。
    fn procurement_owner_matching_skips_missing_ambiguous_or_invalid_rules() {
        let wanted = HashSet::from(["owner"]);
        let empty = ProcurementResponsibilityRuleSet::new(&[]);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", chain(), &empty, &wanted));

        let rules = [
            rule("first", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "owner"),
            rule("second", ProcurementResponsibilityRuleType::Category, None, Some("leaf"), None, "owner"),
        ];
        let ambiguous = ProcurementResponsibilityRuleSet::new(&rules);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", chain(), &ambiguous, &wanted));

        let single = ProcurementResponsibilityRuleSet::new(&rules[..1]);
        assert!(!matches_procurement_owner(ProductKind::Physical, "sku", Vec::new(), &single, &wanted));
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            ["leaf", "leaf"].map(ProductCategoryId::new).to_vec(),
            &single,
            &wanted
        ));
    }
    #[test]
    fn owner_filter_matches_all_pool_members_and_ignores_inquiry_pool() {
        let mut sku = rule("sku", ProcurementResponsibilityRuleType::Sku, Some("sku"), None, None, "buyer-a");
        sku.owner_user_ids.push("buyer-b".into());
        let inquiry =
            rule("inquiry", ProcurementResponsibilityRuleType::Inquiry, None, None, None, "inquiry-buyer");
        let rules = [sku, inquiry];
        let set = ProcurementResponsibilityRuleSet::new(&rules);

        for owner in ["buyer-a", "buyer-b"] {
            assert!(matches_procurement_owner(
                ProductKind::Physical,
                "sku",
                chain(),
                &set,
                &HashSet::from([owner])
            ));
        }
        assert!(!matches_procurement_owner(
            ProductKind::Physical,
            "sku",
            chain(),
            &set,
            &HashSet::from(["inquiry-buyer"])
        ));
    }
}

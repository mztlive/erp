//! 根据资金授权和业务筛选组合各拥有域的来源投影。
use erp_procurement::repository::purchase_order::funds_scope as purchase;
use erp_sales::repository::sales_order::funds_scope as sales;
use erp_supply::repository::supplier_settlement::funds_scope as settlement;
use mongodb::bson::{Bson, Document, doc};

use super::super::{FundsAuthorization, FundsLinkedCondition};
use super::source_access::SourceQuery;

impl FundsAuthorization {
    pub(super) fn sales_lookup(
        &self,
        reference: Bson,
        output: &str,
        condition: Option<&FundsLinkedCondition>,
    ) -> Vec<Document> {
        let mut allowed = self
            .sales
            .as_ref()
            .map_or_else(|| vec![doc! { "$match": { "$expr": false } }], |scope| scope.stages().to_vec());
        let filter = condition.map_or_else(Document::new, |condition| {
            sales::responsibility_filter(
                condition.owner_user_ids.as_deref(),
                condition.org_unit_ids.as_deref(),
            )
        });
        allowed.push(doc! { "$match": filter });
        sales::lookup(reference, output, allowed)
    }

    pub(super) fn purchase_lookup(
        &self,
        reference: Bson,
        output: &str,
        condition: Option<&FundsLinkedCondition>,
    ) -> Vec<Document> {
        let filter = condition.map(|condition| {
            purchase::responsibility_filter(
                condition.owner_user_ids.as_deref(),
                condition.org_unit_ids.as_deref(),
            )
        });
        purchase::lookup(reference, output, payable_stages(self.purchase_scope.as_ref(), filter))
    }

    pub(super) fn settlement_lookup(
        &self,
        reference: Bson,
        output: &str,
        condition: Option<&FundsLinkedCondition>,
    ) -> Vec<Document> {
        let filter = condition.map(|condition| {
            settlement::responsibility_filter(
                condition.owner_user_ids.as_deref(),
                condition.org_unit_ids.as_deref(),
            )
        });
        settlement::lookup(reference, output, payable_stages(self.settlement.as_ref(), filter))
    }
}

// 实际采购或结算来源独立授权，先保留凭证阶段，再将来源资格与可选业务条件求交。
fn payable_stages(scope: Option<&SourceQuery>, filter: Option<Document>) -> Vec<Document> {
    let mut allowed = scope.map_or_else(Vec::new, |scope| scope.stages().to_vec());
    let scope_filter = scope.map_or_else(|| doc! { "$expr": false }, |_| doc! {});
    let condition = match filter {
        Some(filter) => doc! { "$and": [scope_filter, filter] },
        None => scope_filter,
    };
    allowed.push(doc! { "$match": condition });
    allowed
}

#[cfg(test)]
mod tests {
    use super::super::tests::authorization;
    use super::*;

    #[test]
    fn each_payable_source_keeps_its_own_responsibility_filter_and_projection() {
        let authorization = authorization();
        let condition = FundsLinkedCondition {
            owner_user_ids: Some(vec!["user".into()]),
            org_unit_ids: Some(vec!["org".into()]),
            ..Default::default()
        };

        for (stages, collection, owner, number) in [
            (
                authorization.purchase_lookup("$ref".into(), "source", Some(&condition)),
                "purchase_orders",
                "owner_user_id",
                "$purchase_no",
            ),
            (
                authorization.settlement_lookup("$ref".into(), "source", Some(&condition)),
                "supplier_settlement_statements",
                "prepared_by",
                "$statement_no",
            ),
        ] {
            let lookup = stages[0].get_document("$lookup").unwrap();
            assert_eq!(lookup.get_str("from").unwrap(), collection);
            let pipeline = lookup.get_array("pipeline").unwrap();
            let facet = pipeline[1].as_document().unwrap().get_document("$facet").unwrap();
            let filter = &facet.get_array("allowed").unwrap()[0];
            assert_eq!(
                filter,
                &Bson::Document(doc! { "$match": { "$and": [
                    { "$expr": false }, { owner: { "$in": ["user"] }, "business_org_unit_id": { "$in": ["org"] } }
                ] } })
            );
            let projection =
                facet.get_array("facts").unwrap()[0].as_document().unwrap().get_document("$project").unwrap();
            assert_eq!(projection.get_str("document_no").unwrap(), number);
        }
    }
}

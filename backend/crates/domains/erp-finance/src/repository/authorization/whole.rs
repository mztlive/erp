//! 整笔资金资格在已选定的财务根上应用同一凭证的完整对象计划。
use erp_identity::CompiledAccess;
use mongodb::bson::{Document, doc};

use super::FundsRoot;

impl FundsRoot {
    /// 对每条记录标记整笔金额的可见性，缺少有效的完整计划时仅可交付可见份额。
    pub fn whole_stages(access: Option<&CompiledAccess>) -> Vec<Document> {
        let denied = || vec![doc! { "$set": { "scope_whole": false } }];
        let Some(access) = access else { return denied() };
        let (Ok(root), Ok(plan)) = (Self::for_access(access), access.whole_stages()) else {
            return denied();
        };
        vec![
            root.whole_lookup(plan),
            doc! { "$set": { "scope_whole": { "$gt": [{ "$size": "$__funds_whole_view" }, 0] } } },
            doc! { "$unset": "__funds_whole_view" },
        ]
    }

    fn whole_lookup(self, authorized: &[Document]) -> Document {
        let mut bindings = doc! { "root_id": "$id", "sources_valid": "$__funds_sources_valid" };
        let mut fields = doc! { "__funds_sources_valid": "$$sources_valid" };
        let sources = ["__funds_sales_ids", "__funds_purchase_ids", "__funds_settlement_ids"];
        for (index, field) in sources.iter().enumerate() {
            let variable = format!("source_ids_{index}");
            bindings.insert(&variable, format!("${field}"));
            fields.insert(*field, format!("$${variable}"));
        }

        let mut pipeline =
            vec![doc! { "$match": { "$expr": { "$eq": ["$id", "$$root_id"] } } }, doc! { "$set": fields }];
        pipeline.extend_from_slice(authorized);
        doc! { "$lookup": { "from": self.collection(), "let": bindings, "pipeline": pipeline, "as": "__funds_whole_view" } }
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::Bson;

    use super::*;

    #[test]
    fn whole_plan_runs_on_the_same_root_and_uses_its_projected_sources() {
        let scope = doc! { "$match": { "__funds_sources_valid": true } };
        let stage = FundsRoot::Receipt.whole_lookup(std::slice::from_ref(&scope));
        let lookup = stage.get_document("$lookup").unwrap();
        assert_eq!(lookup.get_str("from").unwrap(), FundsRoot::Receipt.collection());
        let bindings = lookup.get_document("let").unwrap();
        assert_eq!(bindings.get_str("root_id").unwrap(), "$id");
        assert_eq!(bindings.get_str("sources_valid").unwrap(), "$__funds_sources_valid");
        let pipeline = lookup.get_array("pipeline").unwrap();
        assert_eq!(
            pipeline[0],
            Bson::Document(doc! { "$match": { "$expr": { "$eq": ["$id", "$$root_id"] } } })
        );
        let projected = pipeline[1].as_document().unwrap().get_document("$set").unwrap();
        for (index, source) in
            ["__funds_sales_ids", "__funds_purchase_ids", "__funds_settlement_ids"].iter().enumerate()
        {
            assert_eq!(bindings.get_str(format!("source_ids_{index}")).unwrap(), format!("${source}"));
            assert_eq!(projected.get_str(*source).unwrap(), format!("$$source_ids_{index}"));
        }
        assert_eq!(pipeline[2], Bson::Document(scope));
    }
}

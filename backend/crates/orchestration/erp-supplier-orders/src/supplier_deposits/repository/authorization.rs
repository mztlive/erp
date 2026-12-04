//! 预存款账户的事实适配；范围规则由 identity 解析和执行。
use std::sync::Arc;

use async_trait::async_trait;
use erp_finance::ports::supplier_deposit_scope::DepositScopeSources;
use erp_identity::entity::authorization::{
    AccessContext, AccessFact, FactKind, QueryModel, QueryModelKey, QueryOutput, RelationKey,
};
use erp_identity::ports::{QueryFragment, RelationMapping};
use erp_identity::{AccessFactsPort, AccessMapping, Error as IdentityError, Result as IdentityResult};
use erp_party::{PartyExt, PartyStatus};
use erp_supplier::SupplierExt;
use mongodb::Database;
use mongodb::bson::{Bson, doc};

/// 绑定持久化账户事实和固定查询映射。
///
/// db 为账户及来源数据所在数据库。
///
/// 可供组合根按资源和查询权限复用的事实与映射。
///
/// 构造不执行读取。
pub fn deposit_bindings(db: Database) -> (Arc<dyn AccessFactsPort>, Arc<dyn AccessMapping>) {
    (scope_sources().account_facts(db), Arc::new(DepositMapping::new()))
}

pub(in crate::supplier_deposits) fn scope_sources() -> DepositScopeSources {
    DepositScopeSources {
        payer_version: |db, payer, executor| {
            Box::pin(erp_party::repository::party::company::deposit_payer_version(db, payer, executor))
        },
        supplier_scope: |db, supplier, executor| {
            Box::pin(erp_supplier::authorization::deposit_supplier_scope(db, supplier, executor))
        },
    }
}

struct DepositMapping {
    model: QueryModel,
}

impl DepositMapping {
    fn new() -> Self {
        Self {
            model: QueryModel {
                key: QueryModelKey::parse("supplier_deposit_accounts").expect("固定模型标识"),
                resource: "supplier_deposit".into(),
                collection: "supplier_deposit_accounts".into(),
                id_field: "id".into(),
                output: QueryOutput::Object,
                facts: [
                    FactKind::Owner,
                    FactKind::Organization,
                    FactKind::SettlementParty,
                    FactKind::Collaborators,
                ]
                .into(),
            },
        }
    }
}

#[async_trait]
impl AccessMapping for DepositMapping {
    fn model(&self) -> &QueryModel {
        &self.model
    }
    fn key(&self, _: &AccessContext) -> IdentityResult<Bson> {
        Ok("$id".into())
    }
    fn records(&self, _: &AccessContext) -> IdentityResult<QueryFragment> {
        Ok(QueryFragment::Exists {
            collection: Database::PARTIES.into(),
            bindings: doc! {
                "payer": "$identity.payer_party_id",
                "supplier": "$identity.supplier_id",
                "account_deleted": "$deleted_at",
            },
            pipeline: vec![
                doc! {"$match": {
                    "deleted_at": 0_i64,
                    "status": PartyStatus::Active.as_str(),
                    "company_profile": {"$type": "object"},
                    "$expr": {"$and": [
                        {"$eq": ["$id", "$$payer"]},
                        {"$eq": ["$$account_deleted", 0_i64]},
                    ]},
                }},
                doc! {"$lookup": {
                    "from": Database::SUPPLIER_ACCOUNTS,
                    "let": {"supplier_id": "$$supplier"},
                    "pipeline": [{"$match": {
                        "deleted_at": 0_i64,
                        "$expr": {"$eq": ["$id", "$$supplier_id"]},
                    }}],
                    "as": "__deposit_supplier",
                }},
                doc! {"$match": {"__deposit_supplier.0": {"$exists": true}}},
            ],
        })
    }
    fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> IdentityResult<QueryFragment> {
        match fact {
            AccessFact::Owned => Ok(QueryFragment::Exists {
                collection: Database::SUPPLIER_ACCOUNTS.into(),
                bindings: doc! {"supplier": "$identity.supplier_id"},
                pipeline: vec![
                    doc! {"$match": {"deleted_at": 0_i64, "maintainer_user_id": context.actor.id(), "$expr": {"$eq": ["$id", "$$supplier"]}}},
                ],
            }),
            AccessFact::Collaborating => Ok(QueryFragment::Match(doc! {"$expr": false})),
            AccessFact::SettlementPartyIn(ids) => Ok(QueryFragment::Match(
                doc! {"identity.payer_party_id": {"$in": ids.iter().cloned().collect::<Vec<_>>()}},
            )),
            AccessFact::OrganizationIn(ids) => Ok(QueryFragment::Exists {
                collection: Database::SUPPLIER_ACCOUNTS.into(),
                bindings: doc! {"supplier": "$identity.supplier_id"},
                pipeline: vec![
                    doc! {"$match": {"deleted_at": 0_i64, "business_org_unit_id": {"$in": ids.iter().cloned().collect::<Vec<_>>()}, "$expr": {"$eq": ["$id", "$$supplier"]}}},
                ],
            }),
            _ => Err(IdentityError::ValidationError(
                crate::errors::messages::supplier_deposits::PREDICATE_INVALID.into(),
            )),
        }
    }
    fn relation(&self, _: &RelationKey, _: &AccessContext) -> IdentityResult<RelationMapping> {
        Err(IdentityError::ValidationError(
            crate::errors::messages::supplier_deposits::ACCOUNT_SOURCE_INVALID.into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_core::common::time::Instant;
    use erp_permissions::supplier_deposit;

    use super::*;

    fn context() -> AccessContext {
        AccessContext {
            actor: AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin),
            permission: supplier_deposit::LIST,
            resource: "supplier_deposit".into(),
            model: None,
            as_of: Instant::from_unix_secs(1),
        }
    }

    #[test]
    fn payer_and_supplier_organization_use_their_actual_foreign_keys() {
        let mapping = DepositMapping::new();
        let payer =
            mapping.predicate(&AccessFact::SettlementPartyIn(["payer".into()].into()), &context()).unwrap();
        assert!(
            matches!(payer, QueryFragment::Match(filter) if filter == doc! {"identity.payer_party_id": {"$in": ["payer"]}})
        );

        let organization =
            mapping.predicate(&AccessFact::OrganizationIn(["org".into()].into()), &context()).unwrap();
        let QueryFragment::Exists { collection, bindings, pipeline } = organization else {
            panic!("组织事实必须从实际供应商读取")
        };
        assert_eq!(collection, Database::SUPPLIER_ACCOUNTS);
        assert_eq!(bindings, doc! {"supplier": "$identity.supplier_id"});
        assert_eq!(
            pipeline,
            vec![
                doc! {"$match": {"deleted_at": 0_i64, "business_org_unit_id": {"$in": ["org"]}, "$expr": {"$eq": ["$id", "$$supplier"]}}}
            ]
        );
    }

    #[test]
    fn unsupported_fact_and_relation_fail_closed() {
        let mapping = DepositMapping::new();
        assert!(matches!(
            mapping.predicate(&AccessFact::AssignedTo, &context()),
            Err(IdentityError::ValidationError(_))
        ));
        assert!(mapping.relation(&RelationKey::parse("sales").unwrap(), &context()).is_err());
        assert!(mapping.model().validate().is_ok());
    }

    #[test]
    fn record_eligibility_requires_the_same_actual_payer_and_supplier_as_object_facts() {
        let fragment = DepositMapping::new().records(&context()).unwrap();
        let QueryFragment::Exists { collection, bindings, pipeline } = fragment else {
            panic!("资金账户必须校验真实来源资料");
        };
        assert_eq!(collection, Database::PARTIES);
        assert_eq!(bindings.get_str("payer").unwrap(), "$identity.payer_party_id");
        assert_eq!(bindings.get_str("supplier").unwrap(), "$identity.supplier_id");
        assert_eq!(bindings.get_str("account_deleted").unwrap(), "$deleted_at");

        let payer = pipeline[0].get_document("$match").unwrap();
        assert_eq!(payer.get_i64("deleted_at").unwrap(), 0);
        assert_eq!(payer.get_str("status").unwrap(), PartyStatus::Active.as_str());
        assert_eq!(payer.get_document("company_profile").unwrap(), &doc! {"$type": "object"});

        let supplier = pipeline[1].get_document("$lookup").unwrap();
        assert_eq!(supplier.get_str("from").unwrap(), Database::SUPPLIER_ACCOUNTS);
        assert_eq!(supplier.get_document("let").unwrap(), &doc! {"supplier_id": "$$supplier"});
        assert_eq!(
            supplier.get_array("pipeline").unwrap(),
            &vec![Bson::Document(
                doc! {"$match": {"deleted_at": 0_i64, "$expr": {"$eq": ["$id", "$$supplier_id"]}}}
            )]
        );
        assert_eq!(pipeline[2], doc! {"$match": {"__deposit_supplier.0": {"$exists": true}}});
    }
}

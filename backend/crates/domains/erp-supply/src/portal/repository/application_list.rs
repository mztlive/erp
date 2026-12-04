//! 供应商联合申请列表的根查询，分页及计数始终使用相同的可见身份和筛选。
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Result, aggregate};
use serde::Deserialize;

use super::PortalSupplyExt;

pub struct ApplicationSearch<'a> {
    pub supplier_id: &'a str,
    /// 各申请拥有域提供的集合及可见性条件；标签用于区分相同时间、身份的记录。
    pub sources: [(&'static str, &'static str, Document); 2],
    pub filter: Document,
}
impl ApplicationSearch<'_> {
    fn stages(&self) -> Vec<Document> {
        let mut stages = vec![
            doc! {"$match":{"supplier_id":self.supplier_id,"deleted_at":entity_core::NOT_DELETED_TIMESTAMP_BSON}},
            project("offering"),
        ];
        for (domain, collection, scope) in &self.sources {
            stages.push(doc! {"$unionWith":{"coll":*collection,"pipeline":[{"$match":scope.clone()},project(domain)]}});
        }
        let mut filter = self.filter.clone();
        filter.insert("record.supplier_id", self.supplier_id);
        filter.insert("record.deleted_at", entity_core::NOT_DELETED_TIMESTAMP_BSON);
        stages.push(doc! {"$match":filter});
        stages
    }

    /// 读取待逐项授权的身份，至多多取一个以区分完整与超限结果。
    pub async fn candidate_ids(&self, db: &Database, executor: &mut dyn Executor) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let mut stages = self.stages();
        stages.extend([doc! {"$project":{"_id":0,"id":"$record.id"}}, doc! {"$limit":10_001}]);
        let rows =
            aggregate::rows(&db.portal_applications().collection().clone_with_type::<Id>(), stages, executor)
                .await?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }
    /// 在已授权集合内按创建时间、身份及来源排序；总数包含全部匹配记录。
    pub async fn page(
        &self,
        db: &Database,
        allowed: Option<&[String]>,
        skip: i64,
        limit: u32,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<Document>> {
        let mut stages = self.stages();
        if let Some(ids) = allowed {
            stages.push(doc! {"$match":{"record.id":{"$in":ids}}});
        }
        aggregate::facet_page(
            &db.portal_applications().collection().clone_with_type::<Document>(),
            stages,
            doc! {"sort_at":-1,"sort_id":-1,"domain":1},
            skip,
            limit,
            executor,
        )
        .await
    }
}

fn project(domain: &str) -> Document {
    doc! {"$project":{"_id":0,"domain":{"$literal":domain},"record":"$$ROOT","sort_at":"$created_at","sort_id":"$id","status":{"$cond":[{"$eq":[{"$toUpper":"$status"},"PENDING"]},"SUBMITTED",{"$toUpper":"$status"}]}}}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_application_source_is_supplier_scoped_before_union_filtering() {
        let scope = doc! {"supplier_id":"s", "deleted_at":entity_core::NOT_DELETED_TIMESTAMP_BSON};
        let search = ApplicationSearch {
            supplier_id: "s",
            sources: [("draft", "drafts", scope.clone()), ("cooperation", "cooperations", scope.clone())],
            filter: doc! {"status":"SUBMITTED"},
        };
        let stages = search.stages();
        assert_eq!(stages[0].get_document("$match").unwrap(), &scope);
        for (stage, expected) in stages[2..4].iter().zip(["drafts", "cooperations"]) {
            let branch = stage.get_document("$unionWith").unwrap();
            assert_eq!(branch.get_str("coll").unwrap(), expected);
            let pipeline = branch.get_array("pipeline").unwrap();
            assert_eq!(pipeline[0].as_document().unwrap().get_document("$match").unwrap(), &scope);
        }
        let filter = stages.last().unwrap().get_document("$match").unwrap();
        assert_eq!(filter.get_str("record.supplier_id").unwrap(), "s");
        assert_eq!(filter.get_str("status").unwrap(), "SUBMITTED");
    }
}

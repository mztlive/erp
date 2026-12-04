//! 三域申请的固定供应商过滤、联合分页与领域根读取。

use erp_catalog::portal::{CatalogPortalExt, NewProductDraft, draft_list_scope};
use erp_supplier::portal::{CooperationApplication, CooperationRepository, cooperation_list_scope};
use erp_supply::portal::application_list::ApplicationSearch;
use erp_supply::portal::{OfferingApplication, PortalSupplyExt};
use mongodb::Database;
use mongodb::bson::{Document, deserialize_from_document, doc};
use persistence_core::Executor;
use serde::Deserialize;
use serde_json::Value;

use super::super::PortalApplicationView;
use super::super::views::value;
use super::query::PortalQuery;
use crate::{Error, Result, errors};

#[derive(Deserialize)]
struct ApplicationRecord {
    domain: String,
    record: Document,
}
pub(in crate::supplier_portal) enum Application {
    Offering(Box<OfferingApplication>),
    NewProduct(Box<NewProductDraft>),
    Cooperation(Box<CooperationApplication>),
}

/// 只读跨域仓储。
pub(in crate::supplier_portal) struct PortalApplicationRepository<'a> {
    db: &'a Database,
}
impl<'a> PortalApplicationRepository<'a> {
    // 装配门户供应商申请时，绑定数据库，不缓存账号或对象授权。
    //
    // 返回未缓存授权的仓储。
    pub(in crate::supplier_portal) fn new(db: &'a Database) -> Self {
        Self { db }
    }
    // 定位门户供应商申请关联时，有界取得待逐申请授权的身份，超限必须收窄。
    //
    // 调用参数：
    // * `supplier_id` - 已绑定的供应商。
    // * `query` - 已规范化的分页与筛选。
    //
    // 返回至多一万个申请身份。
    //
    // 超过一万个时返回 `ValidationError`。聚合或反序列化失败时返回对应错误。
    pub(in crate::supplier_portal) async fn application_ids(
        &self,
        supplier_id: &str,
        query: &PortalQuery,
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        let ids = application_search(supplier_id, query).candidate_ids(self.db, executor).await?;
        if ids.len() > 10_000 {
            return Err(errors::supplier_application_query_limit());
        }
        Ok(ids)
    }

    // 处理门户供应商申请时，固定供应商与申请身份，未命中各域均保持同一不可见语义。
    //
    // 调用参数：
    // * `supplier_id` - 供应商。
    // * `id` - 申请身份。
    //
    // 返回该供应商名下的报价、新品或合作申请。
    //
    // 三个域都未命中时返回 `NotFound`。仓储读取失败时返回对应错误。
    pub(in crate::supplier_portal) async fn scoped_application(
        &self,
        supplier_id: &str,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Application> {
        let filter = doc! {"id":id,"supplier_id":supplier_id};
        if let Some(app) = self.db.portal_applications().find_one(filter.clone(), executor).await? {
            return Ok(Application::Offering(Box::new(app)));
        }
        if let Some(app) = self.db.new_product_drafts().find_one(filter, executor).await? {
            return Ok(Application::NewProduct(Box::new(app)));
        }
        if let Some(app) = CooperationRepository::new(self.db).get(id, supplier_id, executor).await? {
            return Ok(Application::Cooperation(Box::new(app)));
        }
        Err(errors::supplier_application_not_visible())
    }

    // 处理门户供应商申请时，内部授权通过后才读取完整申请。
    //
    // 调用参数：
    // * `id` - 申请身份。
    //
    // 返回任一域中的申请，不按供应商预过滤。
    //
    // 三个域都未命中时返回 `None`。仓储读取失败时返回对应错误。
    pub(in crate::supplier_portal) async fn any_application(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<Application>> {
        if let Some(app) = self.db.portal_applications().find_by_id(id, executor).await? {
            return Ok(Some(Application::Offering(Box::new(app))));
        }
        if let Some(app) = self.db.new_product_drafts().find_by_id(id, executor).await? {
            return Ok(Some(Application::NewProduct(Box::new(app))));
        }
        if let Some(app) = CooperationRepository::new(self.db).find_any(id, executor).await? {
            return Ok(Some(Application::Cooperation(Box::new(app))));
        }
        Ok(None)
    }

    // 处理门户供应商申请时，同一阶段过滤集合再分页，授权后页总数保持一致。
    //
    // 调用参数：
    // * `supplier_id` - 供应商。
    // * `query` - 已规范化的分页与筛选。
    // * `allowed` - 已逐项授权的申请身份；`None` 表示不再按身份收窄。
    //
    // 返回当前页申请和同一筛选下的总数。空结果为 `0`。
    //
    // 聚合失败、记录无法反序列化或领域类型非法时返回对应错误。
    pub(in crate::supplier_portal) async fn application_page(
        &self,
        supplier_id: &str,
        query: &PortalQuery,
        allowed: Option<&[String]>,
        executor: &mut dyn Executor,
    ) -> Result<(Vec<Application>, i64)> {
        let page = application_search(supplier_id, query)
            .page(self.db, allowed, query.skip, query.page_size, executor)
            .await?;
        let items = page
            .items
            .into_iter()
            .map(|document| {
                let row = deserialize_from_document(document)
                    .map_err(|error| Error::Internal(error.to_string()))?;
                Application::from_record(row)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((items, page.total))
    }
}

impl Application {
    // 生成门户供应商申请视图时，将所属领域根记录还原为真实领域类型。
    fn from_record(row: ApplicationRecord) -> Result<Self> {
        match row.domain.as_str() {
            "offering" => deserialize_from_document(row.record).map(Self::Offering),
            "new_product" => deserialize_from_document(row.record).map(Self::NewProduct),
            "cooperation" => deserialize_from_document(row.record).map(Self::Cooperation),
            _ => return Err(errors::portal_application_type_invalid()),
        }
        .map_err(|error| Error::Internal(error.to_string()))
    }

    // 处理门户供应商申请时，外部仅序列化声明允许的字段。
    //
    // 返回对应申请种类的门户视图。
    //
    // 允许字段序列化失败时返回 `Internal`。
    pub(in crate::supplier_portal) fn external(&self) -> Result<PortalApplicationView> {
        match self {
            Self::Offering(app) => PortalApplicationView::from_offering(app),
            Self::NewProduct(app) => PortalApplicationView::from_new_product(app),
            Self::Cooperation(app) => PortalApplicationView::from_cooperation(app),
        }
    }

    // 处理门户供应商申请时，内部审核读取保留任务和规范化历史，并加入统一协议字段。
    //
    // 返回带 `kind`、`status`、`input` 和 `version` 的对象。新品与合作申请另写入任务身份。
    //
    // 序列化失败或领域根不是对象时返回 `Internal`。
    pub(in crate::supplier_portal) fn internal(&self) -> Result<Value> {
        let mut result = match self {
            Self::Offering(app) => value(app)?,
            Self::NewProduct(app) => value(app)?,
            Self::Cooperation(app) => value(app)?,
        };

        let external = self.external()?;
        let object = result.as_object_mut().ok_or_else(errors::application_record_not_object)?;
        object.insert("kind".into(), Value::String(external.kind));
        object.insert("status".into(), Value::String(external.status));
        object.insert("input".into(), external.input);
        object.insert("version".into(), Value::from(external.version));

        if let Self::NewProduct(app) = self {
            object.insert("work_item_id".into(), value(&app.task_id)?);
            object.insert("current_submission_id".into(), value(&app.current_submission_id)?);
        }
        if let Self::Cooperation(app) = self
            && let Some(submission) = app.submissions.last()
        {
            object.insert("work_item_id".into(), value(&submission.task_id)?);
            object.insert("handler_id".into(), value(&submission.procurement_owner_id)?);
        }
        if let Self::Offering(app) = self
            && let Some(submission) = app.submissions.last()
        {
            object.insert("work_item_id".into(), value(&submission.work_item_id)?);
            object.insert("work_item_version".into(), value(submission.work_item_version)?);
            object.insert("handler_id".into(), value(&submission.handler_id)?);
        }
        Ok(result)
    }
}

// 三个来源均固定供应商；搜索条件针对联合后的统一视图。
fn application_search<'a>(supplier_id: &'a str, query: &PortalQuery) -> ApplicationSearch<'a> {
    let (drafts, draft_scope) = draft_list_scope(supplier_id);
    let (cooperation, cooperation_scope) = cooperation_list_scope(supplier_id);
    let mut filter = Document::new();
    if let Some(status) = &query.status {
        filter.insert("status", status);
    }
    if let Some(q) = &query.q {
        let pattern = regex::escape(q);
        let fields = [
            "record.id",
            "record.reason",
            "record.draft.name",
            "record.proposal.reason",
            "record.snapshot.supplier_sku_code",
        ];
        let values =
            fields.iter().map(|field| doc! {*field:{"$regex":&pattern,"$options":"i"}}).collect::<Vec<_>>();
        filter.insert("$or", values);
    }
    ApplicationSearch {
        supplier_id,
        filter,
        sources: [("new_product", drafts, draft_scope), ("cooperation", cooperation, cooperation_scope)],
    }
}

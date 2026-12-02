//! 从当前正式版本准备变更工作副本；跨域绑定和根事务由组合流程持有。

use application_core::AuditActor;
use erp_core::ids::{
    SalesChangeOrderId, SalesOrderId, SalesOrderRevisionId, SalesOrderRevisionLineId, SalesOrderWorkingCopyId,
};
use id_generator::next_id;
use persistence_core::Executor;
use validator::Validate;

use super::SalesReviewService;
use crate::dto::sales_review::CreateSalesChangeOrderRequest;
use crate::entity::sales_order::{
    HeaderSnapshotData, SalesContentHash, SalesOrder, SalesOrderRevision, SalesOrderWorkingCopy,
    SalesOrderWorkingCopyData, SalesOrderWorkingCopyLine, SalesOrderWorkingCopyLineData, WorkingPurpose,
};
use crate::entity::sales_review::{SalesChangeOrder, SalesChangeOrderData};
use crate::repository::prelude::*;
use crate::repository::{SalesOrderExt, SalesReviewExt};
use crate::{Error, Result};

/// 创建变更所需的销售集合写入计划；不包含审批登记或审计。
pub struct CreatedChangeWrite {
    change_order: SalesChangeOrder,
    working_copy: crate::entity::sales_order::SalesOrderWorkingCopy,
    lines: Vec<crate::entity::sales_order::SalesOrderWorkingCopyLine>,
}
impl CreatedChangeWrite {
    /// 新变更单标识，供注册审批单据与审计使用。
    /// 返回新变更单稳定身份。
    pub fn change_id(&self) -> &str {
        &self.change_order.base.id
    }
    /// 绑定定义时冻结的变更单版本。
    /// 返回变更单当前版本号。
    pub fn version(&self) -> u64 {
        self.change_order.base.version
    }
    /// 从原销售单冻结的结算主体，供流程映射责任组织。
    /// 返回工作副本上的结算主体。
    pub fn settlement_party_id(&self) -> &erp_core::ids::PartyId {
        &self.working_copy.settlement_party_id
    }

    /// 来源销售单主键，供事务内沿原单范围重验。
    /// 返回原销售单稳定身份。
    /// 业务边界：变更单不得改写该来源身份。
    pub fn sales_order_id(&self) -> &str {
        self.change_order.sales_order_id.as_ref()
    }
    /// 在绑定登记成功后，按原序写入变更单、工作副本和行，不启动事务。
    /// 结果：变更单、工作副本和全部行都插入成功时返回 `Ok(())`。
    /// 失败条件：保留仓储唯一键与 CAS 冲突；错误交由调用方回滚。
    ///
    /// 输入约定：
    /// - `db`：销售集合所在数据库。
    pub async fn persist(&self, db: &mongodb::Database, executor: &mut dyn Executor) -> Result<()> {
        db.sales_change_orders().create(&self.change_order, executor).await?;
        db.sales_order_working_copies().create(&self.working_copy, executor).await?;
        for line in &self.lines {
            db.sales_order_working_copy_lines().create(line, executor).await?;
        }
        Ok(())
    }
}

impl SalesReviewService {
    /// 校验原销售单和基准版本，从当前正式快照准备草稿及变更工作副本。
    ///
    /// 客户端只提交变更意图；表头、合同和行事实均从冻结版本派生。
    /// 创建幂等键仅按原 DTO 校验，本方法不新增命令回执。
    /// 返回尚未持久化的变更单、变更工作副本和行。
    /// 失败条件：原销售单不可变更、基准版本漂移或已有进行中变更时保持原错误；销售单或当前版本不存在、请求校验失败、工作副本构造失败以及仓储读取失败时返回对应错误。
    ///
    /// # Panics
    /// `sales_change_start_blocker` 已通过后仍缺少当前版本时 panic；调用点依赖实体规则保证版本存在。
    ///
    /// 输入约定：
    /// - `req`：变更意图；表头、合同和行事实不从该请求派生。
    /// - `actor`：当前认证建单人。
    /// - `executor`：入口授权、准备读取和后续写入共用的事务执行器。
    pub async fn prepare_creation(
        &self,
        req: CreateSalesChangeOrderRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CreatedChangeWrite> {
        req.validate()?;
        let (order, base_revision) = self.creation_source(&req, executor).await?;
        let base_revision_id = SalesOrderRevisionId::new(base_revision.base.id.clone());

        let change_order = SalesChangeOrder::new(
            SalesChangeOrderId::new(next_id()),
            SalesChangeOrderData {
                sales_order_id: req.sales_order_id.clone(),
                base_revision_id: base_revision_id.clone(),
                change_type: req.change_type,
                reason: req.reason,
            },
            actor.id(),
        )?;

        let revision_lines =
            self.db.sales_order_revision_lines().list_lines_by_revision(&base_revision_id, executor).await?;
        let revision_line_ids = revision_lines
            .iter()
            .map(|line| SalesOrderRevisionLineId::new(line.base.id.clone()))
            .collect::<Vec<_>>();
        let goods_lines = self
            .db
            .sales_order_goods_service_line_revisions()
            .list_by_revision_line_ids(&revision_line_ids, executor)
            .await?;

        let working_copy_id = SalesOrderWorkingCopyId::new(next_id());
        let (line_datas, lines) =
            build_change_working_copy_lines_from_revision(&working_copy_id, &revision_lines, &goods_lines)?;
        let working_copy = change_working_copy(
            order,
            base_revision,
            &change_order,
            working_copy_id,
            line_datas,
            &lines,
            actor,
        )?;
        Ok(CreatedChangeWrite { change_order, working_copy, lines })
    }
    // 准备销售变更草稿时用原执行器检查来源状态、目标正式版本以及是否已有进行中变更，不提前加载草稿行。
    async fn creation_source(
        &self,
        req: &CreateSalesChangeOrderRequest,
        executor: &mut dyn Executor,
    ) -> Result<(SalesOrder, SalesOrderRevision)> {
        let order = self
            .db
            .sales_orders()
            .find_by_id(&req.sales_order_id, executor)
            .await?
            .ok_or_else(Error::order_not_found)?;
        if let Some(blocker) = order.sales_change_start_blocker() {
            return Err(Error::BusinessLogicError(blocker.to_string()));
        }

        let base_revision_id =
            SalesOrderRevisionId::new(order.current_revision_id().expect("实体规则已确认当前版本存在"));
        let base_revision = self
            .db
            .sales_order_revisions()
            .find_by_id(base_revision_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::error::messages::sales_review::sales_order_current_revision_not_found)?;
        if !base_revision.matches_revision_no(req.expected_base_revision_no) {
            return Err(Error::ConflictError(crate::error::formatting::sales_review!(
                sales_order_current_revision_changed,
                req.expected_base_revision_no,
                base_revision.revision.revision_no
            )));
        }

        if self.has_in_progress_change(&req.sales_order_id, &base_revision_id, executor).await? {
            return Err(crate::error::messages::sales_review::base_revision_sales_change_changed());
        }
        Ok((order, base_revision))
    }

    // 同一销售单同一基准版本是否已有进行中变更。
    // 仓储失败时返回错误。
    async fn has_in_progress_change(
        &self,
        sales_order_id: &SalesOrderId,
        base_revision_id: &SalesOrderRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        Ok(self
            .db
            .sales_change_orders()
            .has_in_progress_by_order_and_base(sales_order_id, base_revision_id, executor)
            .await?)
    }
}

// 发起变更时以已核验的正式版本表头、明细及合计构造新工作副本，而不是直接采用客户端提交的商业事实。
fn change_working_copy(
    order: SalesOrder,
    base_revision: SalesOrderRevision,
    change_order: &SalesChangeOrder,
    working_copy_id: SalesOrderWorkingCopyId,
    line_datas: Vec<SalesOrderWorkingCopyLineData>,
    lines: &[SalesOrderWorkingCopyLine],
    actor: &AuditActor,
) -> Result<SalesOrderWorkingCopy> {
    let (gross, net, tax) = SalesOrderWorkingCopyLine::amount_totals(lines);
    SalesOrderWorkingCopy::new(
        working_copy_id,
        SalesOrderWorkingCopyData {
            sales_order_id: change_order.sales_order_id.clone(),
            working_purpose: WorkingPurpose::SalesChange,
            sales_change_order_id: Some(change_order.base.id.clone().into()),
            base_revision_id: Some(SalesOrderRevisionId::new(base_revision.base.id.clone())),
            draft_version: 1,
            content_hash: SalesContentHash::change(&change_order.base.id, 1)?.into_wire(),
            editor_user_id: actor.id().to_string(),
            business_type: order.business_type,
            customer_id: order.customer_id,
            contract_id: order.contract_id,
            contract_revision_id: base_revision.contract_revision_id,
            settlement_party_id: order.settlement_party_id,
            snapshot: HeaderSnapshotData {
                customer_name: base_revision.customer_snapshot.customer_name,
                contract_no: base_revision.contract_snapshot.map(|snapshot| snapshot.contract_no),
                settlement_party_name: base_revision
                    .settlement_party_snapshot
                    .map(|snapshot| snapshot.settlement_party_name),
                payment_term_code: base_revision.payment_term_snapshot.payment_term_code,
                payment_term_name: base_revision.payment_term_snapshot.payment_term_name,
                invoice_type: base_revision.invoice_requirement_snapshot.invoice_type,
                tax_point: base_revision.invoice_requirement_snapshot.tax_point,
            },
            project_name: base_revision.project_name,
            business_remark: base_revision.business_remark,
            voucher_category_sku_id: base_revision.voucher_category_sku_id,
            voucher_expiry_at: base_revision.voucher_expiry_at,
            receivable_due_date: None,
            gross_amount: gross,
            net_amount: net,
            tax_amount: tax,
            lines: line_datas,
        },
        actor.id(),
    )
    .map_err(Into::into)
}

// 从当前生效销售版本构建变更工作副本行。
// 返回 `(行创建数据, 行实体清单)`。
// 版本为空、含非实物服务行或公共行缺少子行时返回错误。
//
// 输入约定：
// - `working_copy_id`：所属工作副本 ID
// - `revision_lines`：当前生效版本的公共行快照
// - `goods_lines`：当前生效版本的实物服务子行快照
fn build_change_working_copy_lines_from_revision(
    working_copy_id: &SalesOrderWorkingCopyId,
    revision_lines: &[crate::entity::sales_order::SalesOrderRevisionLine],
    goods_lines: &[crate::entity::sales_order::SalesOrderGoodsServiceLineRevision],
) -> Result<(Vec<SalesOrderWorkingCopyLineData>, Vec<crate::entity::sales_order::SalesOrderWorkingCopyLine>)>
{
    if revision_lines.is_empty() {
        return Err(crate::error::messages::sales_review::sales_order_current_revision_unavailable());
    }
    let mut datas = Vec::with_capacity(revision_lines.len());
    for line in revision_lines {
        let goods = goods_lines
            .iter()
            .find(|goods| goods.revision_line_id.as_ref() == line.base.id)
            .ok_or_else(|| {
                Error::ConflictError(crate::error::formatting::sales_review!(
                    sales_order_current_revision_missing,
                    line.line_no
                ))
            })?;
        datas.push(line.to_goods_working_copy_data(goods)?);
    }

    let mut built = Vec::with_capacity(datas.len());
    for data in &datas {
        built.push(crate::entity::sales_order::SalesOrderWorkingCopyLine::new(
            erp_core::ids::SalesOrderWorkingCopyLineId::new(next_id()),
            working_copy_id.clone(),
            data.clone(),
        )?);
    }
    Ok((datas, built))
}

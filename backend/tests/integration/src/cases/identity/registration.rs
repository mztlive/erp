//! 以显式注册核对场景与 CSV 中的验收说明。

use super::*;
use crate::spec::{CaseHandler, ScenarioFn};

pub(super) fn cases() -> Vec<RegisteredCase> {
    let mut cases = Vec::new();
    register(
        &mut cases,
        "account_profile",
        accounts::profile,
        &[
            (
                "TC_056",
                "success=true，data.userid、account、name 对应当前账号。role_ids、workbenches、permissions 与启用角色配置一致。返回 policy_version 和 organization_version",
            ),
            (
                "TC_057",
                "使用已启用且无角色绑定的管理员 JWT，success=true，data.userid 对应该账号，role_ids、workbenches、permissions 为空数组",
            ),
            (
                "TC_063",
                "success=true，data 为省市区数组。440000 的 parent_code=null，440305 的 parent_code=440300，各 code 为六位字符串",
            ),
            ("TC_1673", "success=false，code=INVALID_REQUEST，data=null，提示尚未设置所属组织"),
            (
                "TC_1680",
                "data 中省级 parent_code=null，其他项 parent_code 均可引用同一响应中的上一级 code，code 无重复",
            ),
        ],
    );
    register(
        &mut cases,
        "admin_accounts",
        accounts::admins,
        &[
            (
                "TC_064",
                "success=true，data 为数组，目标管理员的 id、account、name、status、role_ids、created_at 与夹具一致，响应无密码或密码哈希",
            ),
            (
                "TC_065",
                "success=false，code=PERMISSION_DENIED，使用已登录但缺少 admin:list 的账号，requiredPermission=admin:list",
            ),
            ("TC_066", "success=true，data=null，按 account 回查存在唯一启用管理员，role_ids 等于所选角色"),
            ("TC_067", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 account"),
            ("TC_068", "success=false，code=INVALID_REQUEST，fieldErrors 包含 password，回查无新增账号"),
            ("TC_069", "success=false，code=INVALID_REQUEST，fieldErrors 包含 role_ids，回查无新增账号"),
            ("TC_070", "success=false，code=CONFLICT，提示登录账号已占用，已有账号及角色绑定不变"),
            ("TC_071", "success=true，data=null，回查名称和状态已修改，原有角色绑定保留"),
            ("TC_072", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors 包含 status"),
            ("TC_073", "success=false，code=NOT_FOUND，提示管理员不存在"),
            (
                "TC_074",
                "success=false，code=PERMISSION_DENIED，登录身份与路径目标相同，提示不能停用当前登录账号，原状态仍为 active",
            ),
            ("TC_075", "success=true，data=null，目标为可管理的普通管理员，回查 role_ids 为新角色集合"),
            ("TC_076", "success=false，code=INVALID_REQUEST，fieldErrors 包含 role_ids，原角色绑定保留"),
            ("TC_077", "success=false，code=NOT_FOUND，提示管理员不存在"),
            ("TC_078", "success=true，data=null，管理员列表不再返回该账号，直接角色绑定已清除"),
            ("TC_079", "success=false，code=NOT_FOUND，提示管理员不存在"),
            (
                "TC_1683",
                "success=true，预置启用、停用、归档、软删除的后台账号及供应商账号，列表可见未删除的三种后台状态，软删除后台账号和供应商账号不在列表中",
            ),
            (
                "TC_1684",
                "success=true，预置裁剪前账号不超过32字符，回查账号和名称已裁剪，role_ids 只有单个规范 ID，审计日志有成功的 admin.create",
            ),
            (
                "TC_1685",
                "success=false，code=CONFLICT，预置已软删除的后台账号，拒绝创建同名账号，已有账号不被恢复",
            ),
            (
                "TC_1686",
                "success=false，code=BUSINESS_RULE_BLOCKED，提示角色不存在或已停用，列表及成功审计无新账号记录",
            ),
            (
                "TC_1688",
                "success=false，code=PERMISSION_DENIED，由有创建资格且覆盖全部权限的管理员操作，提示系统内置角色不能普通分配，无新账号",
            ),
            (
                "TC_1689",
                "success=false，code=PERMISSION_DENIED，使用缺少 admin:create 的有效后台账号，requiredPermission=admin:create，无新账号",
            ),
            (
                "TC_1690",
                "success=true，目标为可管理的启用普通管理员，名称被裁剪、角色集合被完整替换，新密码可登录，旧密码及已签发 JWT 失效，仅新增一条成功的 admin.update",
            ),
            (
                "TC_1691",
                "success=true，预置可管理的停用账号，回查 status=active，使用原密码可取得新 JWT，停用前的旧 JWT 保持失效",
            ),
            ("TC_1692", "success=false，code=INVALID_REQUEST，fieldErrors 包含 password，已有密码仍可登录"),
            (
                "TC_1693",
                "success=false，code=PERMISSION_DENIED，操作者有 admin:update 但其有效角色不覆盖目标现有权限，提示不能管理权限范围高于自身的账号或角色，名称不变",
            ),
            (
                "TC_1694",
                "success=false，code=BUSINESS_RULE_BLOCKED，提示角色不存在或已停用，原角色集合保持完整",
            ),
            (
                "TC_1695",
                "success=true，操作者持有 admin:update 且授予范围覆盖目标和替换角色，但没有 admin:update_role，综合编辑成功，回查角色绑定已改变",
            ),
            (
                "TC_1696",
                "success=false，code=PERMISSION_DENIED，使用缺少 admin:update_role 的有效后台账号，requiredPermission=admin:update_role，角色绑定不变",
            ),
            (
                "TC_1697",
                "success=false，code=PERMISSION_DENIED，操作者持有删除资格且其权限覆盖目标，目标绑定受保护角色，提示已绑定系统内置角色的账号不支持修改，回查账号与角色仍存在",
            ),
            (
                "TC_1698",
                "success=true，先由目标取得 JWT，再由另一可管理账号执行删除，目标 JWT 此后访问账号资料返回401，审计可查到目标 ID 的 admin.delete",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::simple,
        &[
            ("TC_094", "success=true，status=200，data.items=[]，data.total=0"),
            ("TC_107", "success=true，status=200，data=[]，Cache-Control=private, no-store"),
            ("TC_108", "code=INVALID_REQUEST，提示最多可读取 50 条引用"),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::multiple_nodes,
        &[
            (
                "TC_100",
                "success=true，status=200，有三条以上历史时 data.items 按执行序号降序且只含 2 条，data.next_cursor 非空",
            ),
            (
                "TC_121",
                "success=true，status=200，前置为人员资格原因受阻且账号有恢复权限，data.actions 含 RESUME_CURRENT_APPROVER，并返回当前命令版本提示",
            ),
            (
                "TC_124",
                "success=true，status=200，前置为当前审批人且有合格下一节点，data.instance_status=RUNNING，data.next_open_task 包含下一任务标识、版本与人员",
            ),
            (
                "TC_125",
                "前置为当前审批人仍合格、下一节点的指定审批人不再合格，success=true，data.instance_status=BLOCKED，data.outcome=BLOCKED，当前任务为 COMPLETED，历史保留本节点通过与下节点受阻两条事实",
            ),
            (
                "TC_131",
                "success=true，status=200，前置为受阻人员已恢复资格且版本匹配，原实例回到 RUNNING，next_open_task 为新开放任务",
            ),
            (
                "TC_132",
                "前置为受阻类型可恢复、审批人仍未具备资格、版本匹配，code=APPROVAL_CURRENT_APPROVER_NOT_RECOVERED，实例保持 BLOCKED",
            ),
            (
                "TC_135",
                "前置为人员资格原因受阻、权限与版本匹配，code=CONFLICT，提示当前受阻原因不支持此恢复操作",
            ),
            ("TC_1738", "前置为可恢复受阻实例、其他恢复令牌均为当前值，code=CONFLICT，未创建新执行或任务"),
            (
                "TC_1739",
                "前置为同一账号已用相同载荷成功恢复且权限仍有效，data.outcome=IDEMPOTENT_REPLAY，未额外创建执行或待办",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::post_once,
        &[(
            "TC_1742",
            "前置为具有库存调整终审资格且有待办，使用盘盈数量 2 的夹具，审批后调整为 POSTED，原余额增加 2，新增一条与调整单关联的 STOCK_GAIN 正式流水，相同审批请求重放后余额和流水数量不再增加",
        )],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::restricted_batch,
        &[(
            "TC_1727",
            "前置为第一引用不可读且第二引用可读，data 第一条为 unavailable、第二条为 available，输出顺序与请求一致",
        )],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::any_one_approves,
        &[(
            "TC_1737",
            "前置为同节点一人已经通过，当前为被关闭待办的另一审批人并使用新幂等键，code=APPROVAL_TASK_NOT_OPEN，未重复创建下一节点",
        )],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::started_unread_owner,
        &[(
            "TC_117",
            "success=true，status=200，存在不同发起人实例时 data.unread_count 只按本人发起单据计数",
        )],
    );
    register(
        &mut cases,
        "approval_instance",
        approval_scopes::managed,
        &[(
            "TC_1720",
            "前置为有管理读取资格且存在两个组织的实例，data.items 只含可管理组织内实例，按游标口径分页",
        )],
    );
    register(
        &mut cases,
        "work_item",
        approval_scopes::managed,
        &[("TC_3389", "使用配置了组织管理范围的账号，结果仅含范围内的 OPEN 任务，其他组织任务不计入 total")],
    );
    register(
        &mut cases,
        "approval_instance",
        approval_scopes::blocked,
        &[("TC_1721", "前置为范围内同时存在受阻及运行中实例，data.items 只含有权的 BLOCKED 实例")],
    );
    register(
        &mut cases,
        "work_item",
        assignment::mutations,
        &[
            (
                "TC_1541",
                "success=true，status=200，候选具有当前任务完整资格且排除现任负责人，含 user_id、display_name、account",
            ),
            (
                "TC_1543",
                "success=true，status=200，前置为本人有管理范围且目标可承接，返回原任务 ID 和新版本，回读负责人已替换",
            ),
            (
                "TC_1544",
                "前置为任务版本大于 1 且操作人仍有管理范围，code=WORK_ITEM_VERSION_CONFLICT，retryable=true，原负责人不变",
            ),
            (
                "TC_3394",
                "先查询可转交候选并停用其中目标账号，再用原任务版本提交，code=PERMISSION_DENIED，负责人、任务版本和成功转交审计保持原值",
            ),
            (
                "TC_3395",
                "前置为同一账号已成功转交，当前仍具有任务管理权且未有其他操作，返回相同任务和当前版本，只留一条成功转交审计",
            ),
            (
                "TC_3396",
                "前置为同账号和原版本下已成功转交且仍有管理权限，code=CONFLICT，任务仍由首次指定的责任人处理",
            ),
            (
                "TC_3398",
                "选择当前可管理但非 W29 的开放任务，版本匹配，code=BUSINESS_RULE_BLOCKED，原任务仍开放",
            ),
        ],
    );
    register(
        &mut cases,
        "work_item",
        assignment::ownership,
        &[
            (
                "TC_1527",
                "仅预置一条关联销售单、未删除且分配给本人的 OPEN 业务任务。账号具备 work_item:list，其工作项数据范围覆盖本人；没有来源销售单读取权限。data.total=1，data.items 仅有该任务，ID 与夹具相同，responsibility_kind=PERSONAL_BUSINESS_TASK；返回 queue_context_id 和 scope_version。",
            ),
            (
                "TC_1534",
                "仅预置一条关联销售单、未删除且分配给本人的 OPEN 业务任务。账号具备 work_item:list，其工作项数据范围覆盖本人；没有来源销售单读取权限。data.total=1，data.assigned=1，返回 due_today、overdue、family_counts 和 as_of。同一会话查询 GET /admin/work-items?scope=mine 时仅有该任务。",
            ),
            (
                "TC_1539",
                "success=true，status=200，data.timeline.items 按时间倒序，sales_orders 只含账号可独立读取的来源销售单",
            ),
            (
                "TC_3490",
                "仅预置一条分配给本人的 OPEN 业务任务，未删除。账号具备 work_item:list，但该动作的范围只覆盖其他部门；任务及本人均在范围外。账号另外获准读取任务来源销售单，先以本人 GET /admin/sales-orders/${sales_order_id} 确认为 200。查询待办返回 data.items=[]、data.total=0。",
            ),
            (
                "TC_3491",
                "仅预置一条分配给本人的 OPEN 业务任务，未删除。账号具备 work_item:list，但该动作的范围只覆盖其他部门；任务及本人均在范围外。该账号读取来源销售单详情为 200。data.total=0，data.assigned=0，同一会话查询 GET /admin/work-items?scope=mine 得空页。",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        boundaries::sales,
        &[
            (
                "TC_031",
                "success=true，前置操作者可以检查目标人员且具备对应对象的检查范围，data.steps 返回逐层结论和原因，包含当前 scope_version 与 checked_at",
            ),
            (
                "TC_1595",
                "success=true，检查人与目标人员均在该销售单授权范围，单据状态层 passed，保存内容层 review",
            ),
            (
                "TC_1596",
                "success=true，预置目标人员具备 update 记录资格，单据状态层 blocked，销售单内容未改动",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        boundaries::organization,
        &[
            (
                "TC_1576",
                "success=true，预置跨部门组织树及有效成员，使用已授予单个部门配置范围的账号，仅返回授权内节点和相关关系",
            ),
            (
                "TC_1581",
                "success=false，code=PERMISSION_DENIED，账号有组织变更资格，但只能管理其他部门，边界外部门和版本保持原值",
            ),
            (
                "TC_1582",
                "success=false，code=PERMISSION_DENIED，预置操作者有人员资格管理动作及限定组织范围，目标账号在范围外，返回权限拒绝",
            ),
            (
                "TC_1614",
                "success=false，code=PERMISSION_DENIED，预置操作者只有下级部门管理授权，未重排任何授权事件",
            ),
            (
                "TC_1615",
                "success=false，code=PERMISSION_DENIED，预置操作者只有下级部门管理授权，未追加授权事件",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        boundaries::binding,
        &[(
            "TC_1645",
            "success=false，code=PERMISSION_DENIED，前置操作者有授权文件应用权限及相应组织范围，但未获实际账号绑定维护权限或完整授权角色，绑定不产生",
        )],
    );
    register(
        &mut cases,
        "work_item",
        exceptions::close,
        &[
            (
                "TC_1546",
                "success=true，status=200，前置为可关闭且未完成的 W29 集成异常任务、授权和版本匹配，返回任务 ID 和新版本，回读状态为 CLOSED",
            ),
            (
                "TC_1547",
                "success=true，status=200，替代任务为同类型、同对象类别的开放任务并且符合领域关系校验，关闭原任务并保留替代任务开放",
            ),
            ("TC_1548", "code=INVALID_REQUEST，提示必须选择有效替代任务，原任务未关闭"),
            ("TC_3399", "前置为符合 W29 类型及版本，code=INVALID_REQUEST，提示替代任务不能引用自身"),
            (
                "TC_3400",
                "前置为同一可管理的开放异常任务已更新，code=WORK_ITEM_VERSION_CONFLICT，retryable=true，原任务仍开放",
            ),
        ],
    );
    register(
        &mut cases,
        "work_item",
        exceptions::completed_history,
        &[(
            "TC_3388",
            "前置为本人存在开放、完成和关闭任务且其他账号也有完成任务，data.items 仅含本人作为历史参与者的 COMPLETED 项",
        )],
    );
    register(
        &mut cases,
        "work_item",
        fulfillment_queue::run,
        &[
            (
                "TC_1532",
                "success=true，status=200，返回本人当前开放、匹配仓库的履约作业，含 total、metrics、visible_types、scope_version",
            ),
            (
                "TC_3391",
                "前置为使用同筛选条件第一页的令牌且未发生任务变更，返回第二页且无重复任务，跨页指标与第一页一致",
            ),
            (
                "TC_3392",
                "第一页后有工作项发生版本变化，回传其旧范围版本，code=DATA_SCOPE_CHANGED，提示刷新队列",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::finance_decision,
        &[(
            "TC_123",
            "预置一张实行岗位分离的财务单据，由经办人甲提交，独立审批人乙具备本单终审资格且持有唯一开放的最终节点任务。使用乙的会话和该任务的当前版本办理，data.instance_status=APPROVED，data.outcome=APPLIED，data.next_open_task=null。回查审批历史，本节点只有一条通过决定，办理人为乙，单据提交人仍为甲。",
        )],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::upgrade_binding,
        &[
            (
                "TC_136",
                "success=true，status=200，前置为未提交草稿仍绑定退役版本且有新发布版，成功换绑后单据详情展示新版本",
            ),
            (
                "TC_1741",
                "前置为从未提交的草稿已绑定当前发布版且版本匹配，code=CONFLICT，提示已经使用最新流程，绑定版本不增加",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        approvals::instance,
        &[
            (
                "TC_091",
                "success=true，status=200，有至少两条可见记录时 data.items 只有一项且 data.next_cursor 非空",
            ),
            ("TC_092", "success=true，status=200，前置为沿用上一页返回的游标，续页不重复上一页实例"),
            (
                "TC_093",
                "success=true，status=200，data.items 仅包含当前账号发起且匹配状态和类型的实例，返回 total",
            ),
            (
                "TC_098",
                "success=true，status=200，返回当前节点、责任及最多 20 条最近执行记录，有后续历史时提供 history_next_cursor",
            ),
            (
                "TC_102",
                "success=true，status=200，data.timeline 含按时间倒序的事件，sales_orders 仅含有独立详情资格的销售单",
            ),
            (
                "TC_104",
                "success=true，status=200，返回对应提交版本的冻结资料，响应 Cache-Control=private, no-store",
            ),
            (
                "TC_106",
                "success=true，status=200，前置为引用实例和材料可读，data 按请求顺序返回 available、reference_mismatch，Cache-Control=private, no-store",
            ),
            ("TC_114", "账号对实例有读权，文件不在该实例允许清单中，code=NOT_FOUND"),
            (
                "TC_118",
                "success=true，status=200，前置为本人发起且存在该版本的未读进展，data=null，未读数量减少一",
            ),
            (
                "TC_119",
                "success=true，status=200，在实例已有更高版本未读进展时返回 data=null，该最新进展仍未读",
            ),
            ("TC_122", "success=true，status=200，前置为有读取权且实例 RUNNING，data.actions=[]"),
            (
                "TC_126",
                "success=true，status=200，前置为当前指定审批人和开放任务，data.instance_status=REJECTED，返回驳回原因",
            ),
            ("TC_127", "code=APPROVAL_REJECT_REASON_REQUIRED，任务仍开放"),
            (
                "TC_128",
                "前置为同一开放任务的版本已大于 1，code=CONFLICT，retryable=false，data.correlation_id 非空，任务仍开放",
            ),
            (
                "TC_129",
                "success=true，status=200，先完成一次同账号同载荷请求，再发送完全相同请求，data.outcome=IDEMPOTENT_REPLAY，历史无重复写入",
            ),
            (
                "TC_1724",
                "使用有入口资格但没有实例读取范围的内部账号，code=NOT_FOUND，data=null，与不存在实例的信封相同",
            ),
            ("TC_1726", "前置为有权读取且具备动态来源的实例，code=INVALID_REQUEST，提示时间线位置无效"),
            (
                "TC_1728",
                "前置为可见的库存调整审批实例，code=INVALID_REQUEST，提示当前审批不是开票申请，data=null",
            ),
            ("TC_1732", "前置为发起人传入大于当前版本的合法正整数串，code=INVALID_REQUEST，当前进展仍未读"),
            ("TC_1733", "使用有发起列表权限但不是发起人的账号，code=NOT_FOUND，原发起人未读进展记录未改变"),
            (
                "TC_1734",
                "使用具有审批动作入口资格但非当前审批人的账号，版本匹配，code=PERMISSION_DENIED，原任务保持 OPEN",
            ),
            (
                "TC_1735",
                "前置为账号刚完成本任务且仍具有办理资格，code=APPROVAL_TASK_NOT_OPEN，审批历史无重复记录",
            ),
            (
                "TC_1736",
                "前置为原审批人用相同任务、版本和幂等键提交 APPROVE 并成功，code=APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT，已通过状态不变",
            ),
        ],
    );
    register(
        &mut cases,
        "authentication",
        authentication::run,
        &[
            ("TC_166", "success=true，data.token 为非空 JWT，用其访问 GET /account/profile 得到同一账号资料"),
            ("TC_167", "预置长度 3 至 30 的账号，success=true，data.token 可读取该账号的资料"),
            (
                "TC_168",
                "success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_169",
                "success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_170",
                "success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_171",
                "success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            ("TC_172", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.account_kind 存在"),
            ("TC_173", "success=false，code=INVALID_REQUEST，fieldErrors.account 存在"),
            ("TC_174", "success=false，code=INVALID_REQUEST，fieldErrors.password 存在"),
            ("TC_175", "以 application/json 发送原始正文，success=false，code=REQUEST_BODY_INVALID"),
            ("TC_176", "使用 Content-Type: text/plain，success=false，code=REQUEST_CONTENT_TYPE_INVALID"),
            (
                "TC_177",
                "以 application/json 发送超过 4096 字节的 JSON 正文，success=false，code=REQUEST_BODY_UNAVAILABLE",
            ),
            (
                "TC_178",
                "从独立测试来源在 60 秒内先串行提交 20 次，再发本请求，success=false，code=RATE_LIMITED，retryable=true，Retry-After 为正数",
            ),
            (
                "TC_179",
                "success=true，data=null。新密码可登录，原密码和改密前签发的 JWT 均返回 401。成功审计记录 auth.change_password",
            ),
            (
                "TC_180",
                "success=false，code=BUSINESS_RULE_BLOCKED，errorMessage=原密码不正确，请核对后重新输入。原密码和原会话仍有效",
            ),
            (
                "TC_181",
                "success=false，code=INVALID_REQUEST，fieldErrors.new_password=新密码不能与原密码相同",
            ),
            ("TC_182", "success=false，code=INVALID_REQUEST，fieldErrors.new_password 存在"),
            ("TC_183", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.old_password 存在"),
            ("TC_184", "预置启用管理员当前密码恰好为 6 个字符，success=true，data.token 可读取该账号资料"),
            (
                "TC_185",
                "用独立账号在 60 秒内先串行提交 10 次长度合规的错误原密码，随后发本请求。code=RATE_LIMITED，Retry-After 为正数",
            ),
            (
                "TC_186",
                "省略 Authorization 请求头，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_188",
                "Authorization: Basic dGVzdDp0ZXN0，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_189",
                "先完成自助改密，本次请求使用改密前取得的合法 JWT，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_190",
                "使用供应商登录正常签发的门户 JWT，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_191",
                "登录后通过测试夹具停用该账号，使用停用前取得的 JWT，success=false，code=UNAUTHENTICATED，errorMessage=登录状态已失效，请重新登录，data=null",
            ),
            (
                "TC_1788",
                "只预置小写登录账号，传其大写形式及正确密码。success=false，code=UNAUTHENTICATED，retryable=false，data=null",
            ),
            (
                "TC_1789",
                "预置启用管理员的账号和有效密码各为 32 个 ASCII 字符。success=true，data.token 可用于读取该账号资料",
            ),
            ("TC_1790", "success=false，code=INVALID_REQUEST，data=null，fieldErrors.account 存在"),
            ("TC_1791", "success=false，code=INVALID_REQUEST，data=null，fieldErrors.password 存在"),
            ("TC_1792", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.account_kind 存在"),
            ("TC_1793", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.password 存在"),
            (
                "TC_1794",
                "发送 Content-Type=application/vnd.erp+json，使用正确的后台凭证。success=true，data.token 非空",
            ),
            (
                "TC_1798",
                "使用独立账号登录。success=true，随后查询审计，按 auth.login 及账号核对成功记录、管理员类型和资源类型 auth",
            ),
            (
                "TC_1800",
                "Authorization 值为 Bearer invalid-test-token。success=false，code=UNAUTHENTICATED，retryable=false，data=null",
            ),
            (
                "TC_1801",
                "Authorization 方案使用小写 bearer，令牌由正常登录取得。success=true，data.userid 对应原账号",
            ),
            (
                "TC_1802",
                "Authorization 值包含有效 Bearer 令牌及由空格分隔的额外文本。success=false，code=UNAUTHENTICATED，retryable=false，data=null",
            ),
            (
                "TC_1803",
                "先正常登录，再使用测试夹具软删除该账号。用原令牌请求。success=false，code=UNAUTHENTICATED，retryable=false，data=null",
            ),
            ("TC_1805", "success=false，code=INVALID_REQUEST，data=null，fieldErrors.old_password 存在"),
            ("TC_1806", "success=false，code=INVALID_REQUEST，data=null，fieldErrors.new_password 存在"),
            ("TC_1807", "success=false，code=REQUEST_FIELD_INVALID，使用字段格式校验错误信封"),
            (
                "TC_1808",
                "为专用夹具账号改密。success=true，新密码带尾部空格时可登录，裁掉尾部空格的密码返回 401",
            ),
            (
                "TC_1809",
                "持有效后台 JWT，发送 application/json 原始正文超过 4096 字节。code=REQUEST_BODY_UNAVAILABLE，凭证和版本与提交前一致",
            ),
        ],
    );
    register(
        &mut cases,
        "companies",
        companies::run,
        &[
            (
                "TC_326",
                "success=true，data 含 items、total、page、page_size，仅返回符合条件的我方公司，包含已停用公司夹具",
            ),
            ("TC_327", "success=true，data.page=1、data.page_size=100"),
            (
                "TC_328",
                "success=true，data 含新公司 id、party_no、legal_name、aliases、version、status，详情可回查",
            ),
            (
                "TC_329",
                "success=true，先以相同资料创建公司，返回相同 id、version，公司列表中仅有一条该编号记录",
            ),
            ("TC_330", "success=false，code=CONFLICT，先以原资料创建该编号公司，提示编号冲突，原资料不变"),
            ("TC_331", "success=false，code=INVALID_REQUEST，提示公司全称不符合校验，未创建记录"),
            (
                "TC_332",
                "success=true，目标为已停用我方公司，data 含 id、party_no、legal_name、aliases、version，status=disabled",
            ),
            ("TC_333", "success=false，code=NOT_FOUND，目标存在但没有公司档案"),
            (
                "TC_334",
                "success=true，用版本 1 的目标公司，data.id 与原 id 相同，legal_name 更新、status=disabled，version 递增",
            ),
            (
                "TC_335",
                "success=true，先成功提交相同资料且公司版本已递增，重试返回当前 data.version，未追加重复修订",
            ),
            ("TC_336", "success=false，code=INVALID_REQUEST，提示主体编号不可修改，回查编号不变"),
            ("TC_337", "success=false，code=INVALID_REQUEST，公司编号匹配且资料合法，提示缺少资料版本"),
            ("TC_338", "success=false，code=CONFLICT，目标公司当前版本为 2 且资料不同，回查公司资料未被覆盖"),
            (
                "TC_1984",
                "success=true，data.legal_name 去掉首尾空白，short_name=null，aliases 为排序去重后的 A-别名、Z-别名",
            ),
            ("TC_1985", "success=true，预置公司别名为 Sample（Name），结果包含该公司并按原展示保留别名"),
            (
                "TC_1986",
                "success=false，code=CONFLICT，预置另一公司别名 Sample（Name），新公司编号和全称均不冲突，由公司名称唯一约束拒绝，原公司资料不变",
            ),
            ("TC_1987", "success=false，code=INVALID_REQUEST，提示公司全称或别名数量限制，无新公司档案"),
            (
                "TC_1988",
                "success=false，code=CONFLICT，数据库预置同编号且其他资料相同的软删除公司，拒绝按同编号重建或恢复",
            ),
            (
                "TC_1989",
                "success=false，code=PERMISSION_DENIED，使用缺少 company:detail 的有效后台账号，requiredPermission=company:detail，使用只有结算主体目录访问资格或 company:list 的后台账号，响应无公司资料",
            ),
            (
                "TC_1990",
                "success=true，目标版本1且已有信用代码，data.unified_credit_code=null，原公司 ID 和编号不变，追加维护修订",
            ),
            (
                "TC_1991",
                "success=false，code=CONFLICT，目标版本1，另有公司使用规范化同名别名，回查目标公司版本和资料未变，主体修订数与原快照相同",
            ),
            ("TC_1992", "success=false，code=REQUEST_FIELD_INVALID，DTO 拒绝未知字段，无新公司档案"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        organization::management,
        &[
            (
                "TC_007",
                "success=true，使用具有组织查看资格且无有效范围的账号，data.units=[]，data.empty_reason=no_scope",
            ),
            (
                "TC_008",
                "success=true，前置当前组织版本为 1，data.before、data.after 展示新部门影响，随后读取当前组织树仍无新部门",
            ),
            (
                "TC_010",
                "success=true，前置当前组织版本为 1，返回审计回执和 before、after，随后 GET 可读取新部门和新组织版本",
            ),
            ("TC_011", "success=true，同一载荷已提交成功，返回原回执，新部门仅创建一次"),
            (
                "TC_012",
                "success=false，code=CONFLICT，前置当前组织版本大于 1 且该请求键未使用，拒绝更新，不增加部门",
            ),
            (
                "TC_1579",
                "success=false，code=CONFLICT，前置同一操作者已用该幂等键成功创建组织，原回执、原因和组织记录保持",
            ),
            (
                "TC_1617",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 org_unit:list，请求被拒绝",
            ),
            (
                "TC_1618",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 org_unit:manage，请求被拒绝",
            ),
            (
                "TC_1628",
                "success=true，前置组织版本 1，上级部门有效。回执 after.units 中新团队 parent_id 匹配",
            ),
            ("TC_1632", "success=true，前置组织版本 1，名称规范化为测试部门新名称，组织 ID 不变"),
            ("TC_1633", "success=true，预置组织版本 1 和有效人员，after 返回负责人账号及设置时间"),
            (
                "TC_1641",
                "success=true，前置版本 1 且部门无有效或未来成员、无开启子节点和未结业务，原节点保留且 enabled=false",
            ),
            (
                "TC_1643",
                "success=true，预置版本 1、姓名与 expected_name 一致且操作者有资料和组织配置资格，读取账号时姓名已变更，主属和角色保持原值",
            ),
            ("TC_1644", "success=false，code=CONFLICT，前置版本 1、账号实际姓名不同，拒绝写入姓名或组织版本"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        organization::memberships,
        &[
            ("TC_1577", "success=false，code=INVALID_REQUEST，提示人员重复，列表中的组织及归属无变化"),
            (
                "TC_1580",
                "success=false，code=CONFLICT，前置组织版本 1、组织内存在有效成员关系，节点状态保持启用",
            ),
            (
                "TC_1629",
                "success=false，code=INVALID_REQUEST，前置组织版本 1，父组织已停用，未形成计划也未写入",
            ),
            (
                "TC_1630",
                "success=true，前置组织版本 1，两个部门均启用且不成环，保留团队 ID 和成员，after 中上级变化",
            ),
            (
                "TC_1631",
                "success=false，code=INVALID_REQUEST，前置组织版本 1，部门与指定上级存在祖先关系，树、成员和组织版本保持原值",
            ),
            (
                "TC_1634",
                "success=true，预置组织版本 1 且已有负责人，after 对应节点负责人为 null，人员归属保持",
            ),
            (
                "TC_1635",
                "success=false，code=INVALID_REQUEST，前置组织版本 1，提示接收人不是有效后台账号，原负责人保持",
            ),
            (
                "TC_1636",
                "success=true，前置组织版本 1，原有效归属起点早于本次时间且不同于新部门，原关系截止时间等于新关系开始时间",
            ),
            (
                "TC_1637",
                "success=false，code=CONFLICT，前置组织版本 1，目标部门就是人员当前主属组织，关系和版本不变",
            ),
            (
                "TC_1638",
                "success=false，code=INVALID_REQUEST，前置组织版本 1，一个参与账号停用，两个归属及组织版本均不改变",
            ),
            ("TC_1639", "success=true，前置版本 1、两人有效且都未归属目标部门，新主属关系在同一时间生效"),
            (
                "TC_1640",
                "success=true，前置版本 1 且人员存在有效主属关系，回执 after.memberships 的原记录增加有效截止，无新主属关系",
            ),
        ],
    );
    register(
        &mut cases,
        "account_profile",
        organization::leader,
        &[
            (
                "TC_058",
                "预置本人主团队和同一启用角色同时具备审批读取与决定权限的负责人。data.name 和 organization_name 匹配，Cache-Control=private, no-store",
            ),
            (
                "TC_059",
                "预置本人主团队上级的合格部门负责人。data.name 和 organization_name 匹配部门配置，Cache-Control=private, no-store",
            ),
            (
                "TC_062",
                "预置有读取权限但缺决定权限的在职负责人，success=false，code=INVALID_REQUEST，提示审批负责人缺少审批读取或决定权限",
            ),
            (
                "TC_1675",
                "预置只有团队的有效路径。success=false，code=INVALID_REQUEST，data=null，提示所属路径没有部门",
            ),
            (
                "TC_1677",
                "团队负责人仍配置但该负责人账号已停用。success=false，code=INVALID_REQUEST，data=null，提示调整负责人",
            ),
            (
                "TC_1678",
                "负责人账号启用，两个启用角色各自只含审批读取或决定资格。success=false，code=INVALID_REQUEST，data=null，提示配置具有完整资格的角色",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_process",
        definitions::run,
        &[
            ("TC_140", "success=true，status=200，存在多个定义时返回对应类型的定义版本和状态"),
            ("TC_142", "success=true，status=200，data 为匹配检索且有资格的账号数组"),
            ("TC_143", "success=true，status=200，data 为符合定义期抄送资格的账号，长度不超过 50"),
            (
                "TC_146",
                "success=true，status=200，前置为存在发布版且无活动草稿，新草稿保留发布版的节点设置与抄送规则",
            ),
            (
                "TC_152",
                "success=true，status=200，前置为草稿且审批人合格，节点名称和排序与输入一致，服务端生成 node_id 和 node_key，锁版本增加",
            ),
            (
                "TC_154",
                "前置为草稿锁版本大于 1，code=APPROVAL_DEFINITION_VERSION_CONFLICT，retryable=true，节点未改写",
            ),
            ("TC_155", "前置为已发布版本，code=APPROVAL_DEFINITION_NOT_DRAFT，已发布节点保持原内容"),
            (
                "TC_156",
                "success=true，status=200，前置为节点及人员均有效的草稿，data.status=PUBLISHED，旧发布版变为 RETIRED",
            ),
            (
                "TC_160",
                "前置为当前已发布定义的锁版本大于 1，code=APPROVAL_DEFINITION_VERSION_CONFLICT，retryable=true",
            ),
            (
                "TC_1763",
                "前置为账号有定义目录操作权限但无目标单据类型的定义读取权，code=NOT_FOUND，data=null",
            ),
            (
                "TC_1764",
                "先从同一草稿版本准备两个不同幂等键的保存请求，先提交其中一个，本请求保留原锁版本，code=APPROVAL_DEFINITION_VERSION_CONFLICT，节点只保留先成功的变更",
            ),
            ("TC_1765", "前置为当前草稿和锁版本，code=APPROVAL_DEFINITION_INVALID，节点集合及锁版本保持原值"),
            (
                "TC_1766",
                "前置为有效内部接收账号，data.copy_rules 返回 APPROVED 规则及接收人，新锁版本可用于发布",
            ),
            (
                "TC_1767",
                "前置为草稿有两个原节点，删除被 NODE_APPROVED 抄送规则引用的节点并保留另一节点，省略 copy_rules 时 code=INVALID_REQUEST，提示同步更新抄送规则，节点及锁版本保持原值",
            ),
            (
                "TC_1769",
                "前置为已保存合法草稿后停用其中的指定审批人，使用匹配的锁版本，code=INVALID_REQUEST，草稿与当前发布版本保持原状态",
            ),
            (
                "TC_1770",
                "前置为同账号以相同请求体发布成功且仍有发布资格，回放返回原 definition_id，版本数量和发布审计数量保持原值",
            ),
            (
                "TC_1771",
                "前置为目标指向退役版或草稿，且该类型另有当前发布版，code=BUSINESS_RULE_BLOCKED，当前版本仍为 PUBLISHED",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_copies",
        copies::run,
        &[
            (
                "TC_080",
                "仅返回当前账号的未读收件记录，data.items、total、unread_count 和 document_type_counts 符合预置数据，Cache-Control=private, no-store",
            ),
            (
                "TC_082",
                "预置本人有效抄送且冻结快照完整，返回 receipt、instance_status、materials、history。打开详情后记录仍保持原已读状态",
            ),
            ("TC_085", "预置两条本人未读抄送，data=2，Cache-Control=private, no-store。两条均变为已读"),
            ("TC_086", "预置本人所选收件记录已读，data=0"),
            (
                "TC_1705",
                "预置本人少量的未读抄送。data.items=[]，total 与实际匹配未读总量相等，Cache-Control=private, no-store",
            ),
            ("TC_1709", "使用同组织且已登录的非收件人。success=false，code=NOT_FOUND，data=null"),
            (
                "TC_1710",
                "预置本人抄送记录与合法账号，但冻结快照已不存在。success=false，code=NOT_FOUND，data=null",
            ),
            ("TC_1711", "success=false，code=INVALID_REQUEST，data=null，已读数量与请求前一致"),
            ("TC_1713", "当前账号为收件人，文件未出现在冻结清单。success=false，code=NOT_FOUND，data=null"),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        copies::run,
        &[(
            "TC_115",
            "success=true，status=200，有抄送记录时返回实例可见的抄送记录及分页信息，Cache-Control=private, no-store",
        )],
    );
    register(
        &mut cases,
        "approval_copies",
        copies::filters,
        &[(
            "TC_1704",
            "预置本人多种单据和收件状态。data.items 仅含命中已读条件、业务类型和关键字的本人记录，total 为命中数量",
        )],
    );
    register(
        &mut cases,
        "approval_copies",
        copies::history_page,
        &[(
            "TC_1708",
            "预置本人有效收件和序号 1 至 4 的已完成历史，data.history 回传游标后该页记录，冻结资料和 receipt 与第一页相同",
        )],
    );
    register(
        &mut cases,
        "approval_copies",
        materials::run,
        &[
            (
                "TC_088",
                "预置本人抄送冻结的合规 PDF，返回原始文件字节，Content-Type=application/pdf，Cache-Control=private, no-store，X-Content-Type-Options=nosniff",
            ),
            (
                "TC_089",
                "预置本人抄送冻结的文件，响应体字节与附件一致，Content-Disposition=attachment，Content-Type=application/octet-stream，Cache-Control=private, no-store",
            ),
            (
                "TC_090",
                "预置本人抄送冻结的非图片非 PDF 文件，success=false，code=BUSINESS_RULE_BLOCKED，提示下载查看",
            ),
            (
                "TC_1714",
                "冻结资料和授权均有效，由对象存储替身报告读取失败。success=false，code=INTERNAL_ERROR，响应为 JSON 错误信封",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        materials::run,
        &[
            (
                "TC_111",
                "返回原始字节，与冻结 PDF 内容一致，Content-Type=application/pdf，Content-Disposition=inline，Cache-Control=private, no-store，X-Content-Type-Options=nosniff",
            ),
            (
                "TC_112",
                "前置为授权冻结且已通过治理检查的非预览类型附件，code=BUSINESS_RULE_BLOCKED，提示下载查看",
            ),
            (
                "TC_113",
                "返回原始字节，与冻结附件内容一致，Content-Type=application/octet-stream，Content-Disposition=attachment，Cache-Control=private, no-store，X-Content-Type-Options=nosniff",
            ),
            (
                "TC_1729",
                "前置为授权冻结附件已发生扫描治理版本更新，code=CONFLICT，提示重新核对提交资料，不返回字节",
            ),
            (
                "TC_1730",
                "前置为隔离状态且当前资产指纹、版本仍与历史冻结引用一致，code=PERMISSION_DENIED，不返回文件字节",
            ),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        billing::invoice,
        &[(
            "TC_109",
            "success=true，status=200，前置为可见且来源匹配的当前开票审批，返回票款金额、预占申请、来源和风险提示，Cache-Control=private, no-store",
        )],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        billing::invoice,
        &[
            (
                "TC_2547",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后检查 CSV 里开票申请数据和授权字段。",
            ),
            (
                "TC_2548",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后用工作簿解析器校验其为 Excel，核对申请编号及可见字段。",
            ),
            (
                "TC_2557",
                "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置本人可办理且有读取资格的开票任务及正式应收依据，核对任务列表与导出内容相符。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        billing::payment,
        &[(
            "TC_2558",
            "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置本人待办付款任务和对应工作项、付款及收款户揭示资格，核对付款明细和敏感读取审计。",
        )],
    );
    register(
        &mut cases,
        "access_control",
        directory::run,
        &[
            (
                "TC_013",
                "success=true，前置存在有效资格，data 返回 sales 类别、账号及 status=active 和当前 version",
            ),
            ("TC_014", "success=true，前置账号存在且在管理范围内，data=null"),
            (
                "TC_016",
                "success=true，前置目标后台账号尚未获销售目录资格，返回 status=active、账号、类别和 version，目录可按该账号回显",
            ),
            (
                "TC_017",
                "success=true，前置销售资格版本为 1 且有效，返回 status=terminated，该账号从销售目录排除",
            ),
            ("TC_018", "success=false，code=CONFLICT，前置资格已存在且当前版本大于 1，原资格保持"),
            (
                "TC_019",
                "success=true，返回当前授权内符合销售目录资格的账号及页信息、scope_version，列表不含凭证",
            ),
            ("TC_021", "success=true，前置该销售人员可见，data.items 只包含一条匹配记录"),
            ("TC_025", "success=true，data.items 中返回指定采购人员及组织标签"),
            (
                "TC_027",
                "success=true，data.items 仅返回当前授权内符合关键词的后台人员，含账号、状态及组织标签",
            ),
            ("TC_029", "success=true，前置被选后台账号可见，仅返回存在且可见的指定人员"),
            (
                "TC_1583",
                "success=true，预置版本 2 的 terminated 资格，data.status=active、terminated_at=null，返回递增 version",
            ),
            (
                "TC_1584",
                "success=false，code=CONFLICT，预置目标账号存在且可管理，但没有采购目录资格，提示须先显式授予，未新建资格",
            ),
            ("TC_1585", "success=false，code=INVALID_REQUEST，维护原因不能为空，资格状态和版本保持"),
            ("TC_1589", "success=true，前置目标账号虽在可见组织内但无采购目录资格，data.items=[]"),
            ("TC_1591", "success=true，前置目标账号仍启用但岗位资格已终止，data.items=[]"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        directory::organization_pages,
        &[
            ("TC_023", "success=true，data.items 仅含所选组织内可见且具有采购资格的人员，返回范围和分页信息"),
            ("TC_1586", "success=true，沿用相同账号和搜索条件的第一页范围版本，data.page=2，条目无重复"),
            (
                "TC_1587",
                "success=false，code=DATA_SCOPE_CHANGED，第一页后调整有效授权范围或可见成员，要求从第一页重新查询",
            ),
            ("TC_1590", "success=true，预置请求组织存在但超出当前账号已配置的目录范围，结果为空"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        policy::run,
        &[
            (
                "TC_035",
                "success=true，前置 policy-it 角色尚未创建且操作者具有配置资格，返回规范化 document、changes、policy_version 和 review_hash，角色尚未生成",
            ),
            (
                "TC_037",
                "success=true，data.changes 包含拟新增角色和预期权限，返回审核摘要及策略版本，数据库尚未写入",
            ),
            ("TC_038", "success=true，data.changes=[]，返回规范化文件和 review_hash"),
            (
                "TC_039",
                "success=true，前置预览的策略版本为 1 且 review_hash、操作者和文档与预览一致，返回 command_id、变更数与新策略版本，可读取新角色",
            ),
            (
                "TC_040",
                "success=true，前置同操作者用相同键和载荷已应用，返回原命令回执，角色和审计不重复创建",
            ),
            (
                "TC_041",
                "success=false，code=CONFLICT，前置当前策略版本大于 1 且请求键未使用，提示重新预览，配置未写入",
            ),
            (
                "TC_042",
                "success=true，前置选中可导出的角色，data 返回文档及当前授权策略版本，范围仅含所选角色",
            ),
            (
                "TC_1602",
                "success=false，code=CONFLICT，使用原文件预览得到的有效 review_hash，当前版本仍为 1，文档变更使摘要不匹配，角色未写入",
            ),
            (
                "TC_1603",
                "success=false，code=CONFLICT，前置同一操作者已使用相同幂等键成功提交旧载荷，原配置与回执保持",
            ),
            (
                "TC_1604",
                "success=true，预置相同角色及直接权限，预览版本 1、changes=[]，提交同一摘要后 change_count=0，policy_version=1",
            ),
            ("TC_1606", "success=false，code=INVALID_REQUEST，目标选择重复，无导出文档"),
        ],
    );
    register(
        &mut cases,
        "audit_logs",
        platform::audit,
        &[
            (
                "TC_161",
                "success=true，先由该账号创建管理员，data.items 仅包含匹配操作人、动作及结果的日志，data.total 为命中总数",
            ),
            ("TC_162", "success=true，data.items=[]，data.total=0"),
            (
                "TC_165",
                "success=false，code=PERMISSION_DENIED，使用缺少 audit_log:list 的后台账号，requiredPermission=audit_log:list",
            ),
            (
                "TC_1781",
                "success=true，预置 3 条 resource_type=admin 审计并取得同筛选首页，第二页仅 1 条且与首页 ID 无重复，data.total=3",
            ),
            ("TC_1786", "success=true，预置该账号 admin.update 日志，结果与不带空白的同一筛选一致"),
        ],
    );
    register(
        &mut cases,
        "notifications",
        platform::empty_notifications,
        &[
            ("TC_679", "预置无消息的账号，data.items=[]，unread_count=0，has_more=false"),
            ("TC_684", "预置本人无未读消息，data.updated_count=0"),
        ],
    );
    register(
        &mut cases,
        "approval_process",
        platform::invalid_path,
        &[("TC_141", "Axum Path 拒绝非法单据类型")],
    );
    register(
        &mut cases,
        "personal_tasks",
        platform::invalid_path,
        &[("TC_771", "返回路径参数解析错误，Content-Type 为 text/plain")],
    );
    register(
        &mut cases,
        "approval_process",
        platform::approval_definition,
        &[
            ("TC_138", "success=true，status=200，data 为单据流程目录数组，含 stock_adjustment 及其配置状态"),
            ("TC_139", "code=PERMISSION_DENIED，data=null"),
            (
                "TC_145",
                "success=true，status=200，前置为此类型无活动草稿，data.status=DRAFT，data.nodes 为空",
            ),
            ("TC_147", "code=APPROVAL_DRAFT_SOURCE_NOT_AVAILABLE，data.correlation_id 非空"),
            ("TC_148", "使用新的幂等键，code=CONFLICT，同类型仍只有一份活动草稿"),
            ("TC_150", "success=true，status=200，返回定义标识、状态、锁版本、节点和抄送规则"),
            ("TC_157", "前置为空草稿，code=APPROVAL_DEFINITION_INVALID，原发布版继续生效"),
            ("TC_158", "code=INVALID_REQUEST，提示刷新页面"),
            (
                "TC_1760",
                "前置为同账号同请求已创建草稿且权限仍有效，data.definition_id 与首次相同，只存在一个草稿和一次创建审计",
            ),
            (
                "TC_1761",
                "前置为同账号已用相同幂等键成功创建该类型草稿，code=APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT，名称和草稿数量保持原值",
            ),
            ("TC_1762", "code=APPROVAL_DEFINITION_INVALID，未创建定义"),
            ("TC_1768", "前置为库存调整草稿且锁版本匹配，code=INVALID_REQUEST，提示此来源仅用于销售售后单"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        scope::person,
        &[
            (
                "TC_003",
                "success=true，前置策略版本为 1 且目标账号拥有 work_item:manage 资格，data=null，重新读取可见指定组织及新策略版本",
            ),
            ("TC_004", "success=false，code=INVALID_REQUEST，提示须选择要设置的动作，未修改人员配置"),
            (
                "TC_005",
                "success=true，前置策略版本为 1 且目标动作已配置附加范围，重新读取时目标动作的附加范围清除，其他动作的范围保留",
            ),
            (
                "TC_033",
                "success=true，前置已保存该操作者的范围变更审计，data.items 仅包含匹配条件且有权限读取的事件，按默认发生时间降序",
            ),
            ("TC_1571", "success=true，预置停用的后台账号及其历史范围，data.businesses=[]，历史配置仍可读取"),
            (
                "TC_1572",
                "success=false，code=INVALID_REQUEST，前置当前策略版本 1、目标人员缺少 work_item 对应操作资格，范围和审计未变",
            ),
            (
                "TC_1573",
                "success=false，code=INVALID_REQUEST，前置当前策略版本 1 和有效操作资格，目标部门停用，未保存任何附加授权",
            ),
            ("TC_1575", "success=false，code=CONFLICT，预置当前策略版本大于 1，配置记录保持原样"),
            (
                "TC_1616",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 data_scope:create，不写人员附加范围",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        scope::inspect,
        &[
            (
                "TC_1592",
                "success=true，目标人员操作资格正常，data.steps 包含待检查的实际业务条件，status=review",
            ),
            ("TC_1593", "success=true，检查人有配置检查资格，data.steps 的账号层为 blocked"),
            (
                "TC_1594",
                "success=true，前置目标账号启用但缺少 sales_order:detail，data.steps 的操作权限层为 blocked",
            ),
            ("TC_1597", "success=false，code=INVALID_REQUEST，具体对象检查只允许销售单 detail 或 update"),
        ],
    );
    register(
        &mut cases,
        "access_control",
        scope::grant_maintenance,
        &[
            ("TC_051", "success=true，使用全公司管理账号，返回下一位置游标，尚无候选记录时 data=null"),
            (
                "TC_053",
                "success=true，data.dry_run=true，返回 scanned、eligible、appended、existing、terminated、invalid 和 next_cursor，appended=0",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        transfers::run,
        &[
            (
                "TC_751",
                "预置本人文件任务、其他业务任务和其他人的文件任务。data.items 仅含本人 DATA_TRANSFER 任务且分页匹配。Cache-Control=private, no-store",
            ),
            ("TC_752", "success=false，code=INVALID_REQUEST"),
            (
                "TC_753",
                "使用具备客户目录导出资格且有数据范围的账号，success=true，data.id 可用于进度查询，domain_job_type=DATA_TRANSFER。私有对象存储已配置",
            ),
            ("TC_754", "同一账号先成功提交相同请求体，重试返回相同 data.id，任务列表仅有一条该任务"),
            (
                "TC_755",
                "先提交该请求号的客户目录导出，再发送本请求，success=false，code=CONFLICT，原任务保持不变",
            ),
            ("TC_756", "success=false，code=INVALID_REQUEST，提示操作号或任务输入无效"),
            ("TC_757", "success=false，code=INVALID_REQUEST，未创建任务"),
            ("TC_758", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.kind 存在"),
            (
                "TC_759",
                "返回同一 data.id、status、total_count、processed_count，进度值与测试任务一致，Cache-Control=private, no-store",
            ),
            (
                "TC_760",
                "以原提交人查询有效客户目录导出任务，data.kind=customers，含 context、resume_state、can_cancel、can_recover，Cache-Control=private, no-store",
            ),
            (
                "TC_762",
                "预置本人仍有有效源文件的客户导出任务，success=false，code=INVALID_REQUEST，提示该任务不支持批量结果核对",
            ),
            (
                "TC_763",
                "预置已完成且有当前业务权限的客户导出任务。data.file_name、content_type、content_base64、metadata 正确，Base64 解码后的文件内容与预置导出结果一致",
            ),
            (
                "TC_764",
                "使用原提交人查询 pending 导出任务，success=false，code=BUSINESS_RULE_BLOCKED，提示任务尚未完成或结果已过期",
            ),
            ("TC_2559", "使用具备付款导出资格的账号。code=INVALID_REQUEST，提示在待我处理队列导出。"),
            (
                "TC_2560",
                "具备导出资格且无匹配待付款任务。success=false，code=INVALID_REQUEST，提示当前筛选没有可导出的任务。",
            ),
            ("TC_2561", "具备商品池导出资格时，code=INVALID_REQUEST，提示支持对外版或对内版。"),
            ("TC_2564", "code=INVALID_REQUEST，提示该目录不支持后台导出。"),
            ("TC_2565", "使用具备应收导出资格的账号，code=INVALID_REQUEST，提示未知往来视图。"),
            ("TC_2569", "有权为夹具客户新建询价。code=INVALID_REQUEST，提示需要不超过 5 MiB 的 XLSX 文件。"),
            ("TC_2570", "有权为夹具客户新建询价。code=INVALID_REQUEST，提示重新选择文件。"),
            ("TC_2573", "code=INVALID_REQUEST，提示仅支持调价或更新可供情况。"),
            (
                "TC_2574",
                "使用合法后台身份。success=false，code=PERMISSION_DENIED，提示此任务仅供供应商门户账号使用。",
            ),
            (
                "TC_2575",
                "使用活动后台账号但未赋予客户目录导出资格。success=false，code=PERMISSION_DENIED，未登记任务。",
            ),
            (
                "TC_2577",
                "有经营盈亏导出资格，创建请求返回任务 ID。等待 Worker 执行后，进度接口的 data.status=failed，error_summary 说明起止日期顺序有效性错误。",
            ),
            ("TC_2578", "设置 request_id 为由 129 个普通 ASCII 字符组成的测试操作号，code=INVALID_REQUEST。"),
            (
                "TC_2579",
                "让有相同客户导出资格的账号 A 先以相同请求体登记，再以账号 B 发本请求。success=true，data.id 与 A 的任务 ID 不同。",
            ),
            (
                "TC_2580",
                "在尚有两个进程并发槽位时，同时提交完全相同的请求。两次均返回同一 data.id，后台任务和相应行记录各创建一次。",
            ),
            (
                "TC_2581",
                "持有效 JWT，发送 Content-Type=application/json、长度超过 76 MiB 的 JSON 正文。success=false，code=REQUEST_BODY_UNAVAILABLE。",
            ),
            (
                "TC_2584",
                "使用同业务权限的另一活动后台账号读该导出任务进度。success=false，code=PERMISSION_DENIED，data=null。",
            ),
            (
                "TC_2585",
                "以合法的非提交人读取支持共享的商品池导出任务。data.kind=product_pool_excel，context 只含持久化的 mode 等分类键。",
            ),
            (
                "TC_2597",
                "原提交人登录后提交并完成导出，再撤销业务导出权限并用仍可登录的有效后台会话访问。success=false，code=PERMISSION_DENIED。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        exports::run,
        &[
            (
                "TC_765",
                "使用原提交人查询已完成但 result_expires_at 已过期的任务，success=false，code=BUSINESS_RULE_BLOCKED",
            ),
            (
                "TC_2533",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后核对销售单号和过滤后的客户。",
            ),
            (
                "TC_2534",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后核对仅导出关键词命中且有权查看的采购单。",
            ),
            (
                "TC_2535",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后核对合同归属和客户过滤。",
            ),
            (
                "TC_2536",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后余额仅来自该仓库。",
            ),
            (
                "TC_2537",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后流水对应所选仓库。",
            ),
            (
                "TC_2538",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后仅含授权的库存调整单。",
            ),
            (
                "TC_2539",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后仅含该仓库的预占记录。",
            ),
            (
                "TC_2540",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后核对供应商来源及脱敏字段。",
            ),
            (
                "TC_2541",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应应收账项。",
            ),
            (
                "TC_2542",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应回款，核对回款号和金额。",
            ),
            (
                "TC_2543",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应销售发票。",
            ),
            (
                "TC_2544",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应应付账项。",
            ),
            (
                "TC_2545",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应供应商付款。",
            ),
            (
                "TC_2546",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后文件列对应采购发票分摊。",
            ),
            (
                "TC_2552",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后校验文件包含商品编号、名称、版本和生命周期。",
            ),
            (
                "TC_2553",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。完成后校验供应商编号、名称、状态和可见业务事实。",
            ),
            (
                "TC_2554",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置一个当前可售且有权查看的 SKU。完成后断言仅有该 SKU 且使用对内字段集。",
            ),
            (
                "TC_2555",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置一个当前可售且有权查看的 SKU。完成后断言仅有该 SKU 且列集符合对外版本。",
            ),
            ("TC_2562", "具备商品池导出资格时，code=INVALID_REQUEST，登记前拒绝重复的 SKU 勾选。"),
            ("TC_2563", "两个 ID 不同且账号具备商品池导出资格。code=CONFLICT，提示重新选择商品。"),
            (
                "TC_2576",
                "赋予所需功能权限，配置读取结果的 empty_reason=no_scope。success=false，code=PERMISSION_DENIED，提示无可导出范围。",
            ),
            (
                "TC_2583",
                "具备客户导出资格且可见客户，由对象存储替身让保存源失败。success=false，code=INTERNAL_ERROR，按操作号查询未生成正式任务。",
            ),
            (
                "TC_2599",
                "预置本人已完成且结果有效期未来的导出任务、有效源输入和空 result_file_asset_id。success=false，code=NOT_FOUND。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        report_files::run,
        &[
            (
                "TC_2549",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置同期间已入账收入和成本样本。完成后核对 CSV 明细与同口径报表。",
            ),
            (
                "TC_2550",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。文件按当前客户责任归集，核对与当前口径报表一致。",
            ),
            (
                "TC_2551",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。文件按销售单冻结归属归集，核对与历史口径报表一致。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        quote_files::run,
        &[
            (
                "TC_2556",
                "用具备该业务导出资格且覆盖目标记录的后台账号。success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置处于待采购或采购中的询价和可导出报价来源，使用实际询价及采购任务版本。完成后解包并核对供应商和询价明细匹配勾选项。",
            ),
            (
                "TC_2571",
                "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。用当前询价、采购任务版本和可读报价表，待完成后返回报价预览。通过原询价查询核对确认前的报价版本。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        supply_files::definite,
        &[
            (
                "TC_2572",
                "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置有权编辑的供给关联，使用可供投影实际版本，放行 Worker 后读取逐行结果并核对数量为 8。",
            ),
            (
                "TC_2594",
                "预置本人已完成、未过期且逐行结果均有明确状态的批量任务。success=false，code=CONFLICT，提示没有待核对操作。",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        grants::manual,
        &[
            (
                "TC_044",
                "接收人具备 sales_order:list 和 sales_order:detail，原范围不含该单且无其他来源。用唯一单号查询列表为空，详情为 404。全公司授权管理员提交后返回对应来源，targets 含该单且 terminated=false。切回接收人，GET /admin/sales-orders?order_no=${order_no} 仅返回该单，GET /admin/sales-orders/${sales_order_id} 返回 200 且 ID 匹配。",
            ),
            ("TC_045", "success=true，前置完全相同的命令已成功，data.key 和版本与原授权一致"),
            ("TC_046", "success=false，code=BUSINESS_RULE_BLOCKED，提示须填写管理原因，授权来源未创建"),
            ("TC_047", "success=true，管理账号可见该接收人的来源，data.items 最多 100 条，返回 next_cursor"),
            ("TC_050", "success=false，code=CONFLICT，前置来源版本大于 1，来源状态未变"),
            ("TC_1607", "success=false，code=CONFLICT，预置同来源已保存原目标，来源版本、目标和原审计保持"),
            ("TC_1608", "success=false，code=INVALID_REQUEST，接收账号停用，来源记录和授权均未写入"),
            ("TC_1609", "success=true，data.targets 只含一份目标记录，授权来源只保存一次"),
            ("TC_1610", "success=false，code=NOT_FOUND，来源不存在，不生成撤销记录"),
            (
                "TC_1611",
                "success=false，code=CONFLICT，预置同来源先前已终止，保持 terminated=true，不新增记录读取授权",
            ),
            (
                "TC_1612",
                "success=true，同接收账号预置超过 100 条来源，游标取第一页 next_cursor 并作 URL 编码，后页无重复",
            ),
            (
                "TC_1627",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 data_scope:create，未创建来源或授权",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        grants::permissions,
        &[
            (
                "TC_1619",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 sales_person:list，请求被拒绝",
            ),
            (
                "TC_1620",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 procurement_person:list，请求被拒绝",
            ),
            (
                "TC_1621",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 business_person:list，请求被拒绝",
            ),
            (
                "TC_1622",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 data_scope:list，请求被拒绝",
            ),
            (
                "TC_1623",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 audit_event:list，请求被拒绝",
            ),
            (
                "TC_1624",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 authorization_policy:preview，请求被拒绝",
            ),
            (
                "TC_1625",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 authorization_policy:apply，不写入角色和人员绑定",
            ),
            (
                "TC_1626",
                "success=false，code=PERMISSION_DENIED，使用正常登录、具备其它平台业务权限的后台账号，缺少 authorization_policy:export，请求被拒绝",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        grants::independent_sources,
        &[
            (
                "TC_049",
                "接收人有销售列表和详情资格，原范围不含目标单。为同一账号和销售单建立版本 1 的人工来源及已发布的销售审批分配来源，按唯一单号查询仅一条，详情返回 200。全公司授权管理员撤销人工来源后该来源 terminated=true，审批来源仍有效；接收人重新 GET /admin/sales-orders?order_no=${order_no} 仍仅有该单，GET /admin/sales-orders/${sales_order_id} 仍为 200 且 ID 匹配。",
            ),
            (
                "TC_1613",
                "全公司授权管理员在隔离夹具中按精确来源重算。目标销售单只曾有人工与审批分配两条来源，两者均已撤销。接收人保留销售列表、详情资格，原范围不含该单。预置该审批来源一条已处理的正式分配事件及另一来源的对照事件。响应返回目标事件的非空游标，仅目标事件重新排队。待 worker 完成本轮该事件后，来源仍 terminated=true；接收人重新 GET /admin/sales-orders?order_no=${order_no} 得空页且 total=0，GET /admin/sales-orders/${sales_order_id} 返回 404 NOT_FOUND。",
            ),
            (
                "TC_3492",
                "接收人有 sales_order:list 和 sales_order:detail，原范围不含目标单；同单的人工来源已终止，唯一有效的销售审批来源当前版本为 1。先以接收人按唯一单号查到该单，详情返回 200。全公司授权管理员撤销后回执 terminated=true。立即用接收人的原会话重新 GET /admin/sales-orders?order_no=${order_no} 得空页且 total=0，GET /admin/sales-orders/${sales_order_id} 返回 404 NOT_FOUND。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_data_transfers",
        previews::run,
        &[
            (
                "TC_2566",
                "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。使用有权为该客户创建询价的销售账号。完成后返回该客户预览凭据，询价在确认前尚未写入。",
            ),
            (
                "TC_2567",
                "success=true，data.id 非空且 domain_job_type=DATA_TRANSFER。预置本人的版本 1 可编辑询价。读取完成结果可见预览 ID 和校验统计，询价行与提交前一致。",
            ),
            ("TC_2568", "预置同一授权询价当前版本为 2。success=false，code=CONFLICT，未登记任务。"),
            (
                "TC_2586",
                "以具备同业务功能权限的非提交人读取有效询价导入预览。success=false，code=PERMISSION_DENIED，data=null。",
            ),
            (
                "TC_2587",
                "预置本人询价导入预览任务源未过期且 finished_at 为空。data.resume_state=pending，can_cancel 随任务是否仍待执行。",
            ),
            (
                "TC_2588",
                "使用原提交人，持久化源上下文过期，业务资格仍然有效。data.resume_state=expired，context 仅保留分类键。",
            ),
            (
                "TC_2589",
                "预置未过期的已完成有效预览，原询价版本与预期一致且无错误。data.resume_state=ready，preview_expires_at 取业务预览。",
            ),
            (
                "TC_2590",
                "预置本人已完成且尚未确认的询价预览，修改原询价使版本递增。data.resume_state=stale。",
            ),
            (
                "TC_2591",
                "预置未过期、版本一致但保存了行错误的询价预览。data.resume_state=invalid，提示修正文件。",
            ),
            (
                "TC_2592",
                "预置已完成并确认入账的预览及可读取的原询价。data.resume_state=confirmed，context.inquiry_id、inquiry_no 对应正式询价。",
            ),
            (
                "TC_2596",
                "使用非提交人但有同类导入资格的后台账号。success=false，code=PERMISSION_DENIED，data=null。",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::run,
        &[
            (
                "TC_767",
                "data.items=[]，total 为筛选后活跃任务数，active_count 和 attention_count 按本人全量任务计算",
            ),
            (
                "TC_769",
                "data.source=background_job，data.id 匹配，进度、状态与持久化任务一致。Cache-Control=private, no-store",
            ),
            (
                "TC_772",
                "预置本人版本 1 的 pending 可取消任务，data.status=cancelled，version 增加且写入取消审计。Cache-Control=private, no-store",
            ),
            ("TC_2607", "预置 101 条可见任务。data.items 长度为 100，page_size=100，total=101"),
            ("TC_2611", "预置任务少于 20 条。data.items=[]，total 保留匹配总数，page=99"),
            ("TC_2616", "success=false，code=NOT_FOUND，data=null，以任务原提交人查询，状态仍为 pending"),
            ("TC_2623", "success=false，code=NOT_FOUND，data=null"),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::source_details,
        &[
            ("TC_2612", "data.source=contract_import，data.id 对应本人任务，状态和处理结果与原导入记录一致"),
            ("TC_2614", "data.source=sales_selection_prepare，data.id 对应原任务，进度及状态与准备任务一致"),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::adoption,
        &[
            (
                "TC_2613",
                "data.source=catalog_adoption_batch，统计由该批次的行结果聚合，提供当前连接对应的任务上下文",
            ),
            (
                "TC_2615",
                "分别使用 background_job、contract_import、catalog_adoption_batch、sales_selection_prepare 及对应非本人记录。success=false，code=NOT_FOUND，data=null",
            ),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::checkpoints,
        &[
            ("TC_773", "预置本人可取消任务当前版本 2，success=false，code=CONFLICT，持久化状态未改变"),
            (
                "TC_775",
                "预置本人任务有成功与失败结果，data.items 仅含失败行，data.total 为失败行数。Cache-Control=private, no-store",
            ),
            (
                "TC_2617",
                "预置当前账号的 DATA_TRANSFER 导入任务已被领取为 running，提交领取后的实际版本。success=false，code=BUSINESS_RULE_BLOCKED，data=null，提示等待处理结果",
            ),
            (
                "TC_2618",
                "以当前版本请求本人的终态 succeeded 任务。success=false，code=BUSINESS_RULE_BLOCKED，data=null，状态仍为 succeeded",
            ),
            ("TC_2620", "预置任务有尚无结果和已完成的行。data.items 仅返回未处理行，total 为未处理行数"),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::export_attention,
        &[(
            "TC_2610",
            "混合预置运行中、完成无需关注和完成需关注任务。列表只含需关注的结束导出任务，active_count 和 attention_count 按本人全量计算",
        )],
    );
    register(
        &mut cases,
        "personal_tasks",
        tasks::mixed_sources,
        &[
            (
                "TC_766",
                "预置不同来源的本人任务及其他账号的任务。data.items 仅含本人任务，page=1，page_size=20，total 匹配。Cache-Control=private, no-store",
            ),
            (
                "TC_2606",
                "预置各来源创建时间相同及不同时点的本人任务，data.page=1，page_size=20。排序按 created_at 降序，同一时点按 id 降序",
            ),
        ],
    );
    register(
        &mut cases,
        "work_item",
        work_items::run,
        &[
            (
                "TC_1528",
                "success=true，status=200，前置为使用同查询第一页令牌，返回第 2 页且不重复上一页任务",
            ),
            (
                "TC_1536",
                "success=true，status=200，data.id 与任务匹配，返回字符串 task_version 和 responsibility_kind",
            ),
            (
                "TC_1537",
                "success=true，status=200，前置为当前账号可查看单据审批任务，data.responsibility_kind=PERSONAL_APPROVAL",
            ),
            ("TC_1542", "前置为账号具有精确任务管理范围，code=APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN"),
            (
                "TC_1549",
                "success=true，status=200，前置为本人开放的驳回处理任务且版本匹配，返回任务标识及新版本，任务为 CLOSED，原单据保持已驳回并可编辑重提",
            ),
            ("TC_1550", "code=INVALID_REQUEST，原任务仍开放"),
            (
                "TC_3390",
                "先按无关键词筛选读取第一页，沿用相同账号和原令牌但修改 q，code=DATA_SCOPE_CHANGED，提示从第一页刷新",
            ),
            ("TC_3401", "前置为原提交人操作且任务已被更新，code=CONFLICT，任务原有状态和关单审计保持"),
            (
                "TC_3402",
                "前置为原提交人已按同一请求成功放弃且仍有任务详情权限，重放返回同一任务及关闭后版本，只写入一次成功审计",
            ),
            (
                "TC_3403",
                "前置为原提交人已按相同任务版本及幂等键成功放弃，code=CONFLICT，已保存的关闭原因未变",
            ),
        ],
    );
    register(
        &mut cases,
        "roles",
        roles::run,
        &[
            (
                "TC_1051",
                "success=true，data 为角色数组，包含 id、name、system、permissions、workbenches、created_at",
            ),
            (
                "TC_1053",
                "success=false，code=PERMISSION_DENIED，使用缺少 role:assignable_list 的后台账号，requiredPermission=role:assignable_list",
            ),
            ("TC_1054", "success=true，data 为新角色 ID，回查名称、直接权限及工作台配置与请求一致"),
            ("TC_1055", "success=false，code=INVALID_REQUEST，fieldErrors 包含 name，回查无新增角色"),
            ("TC_1056", "success=true，data=null，回查新名称与空直接权限集合"),
            ("TC_1057", "success=true，data=null，回查角色名称、直接权限和工作台保持原值，产生更新审计"),
            (
                "TC_1058",
                "success=false，code=PERMISSION_DENIED，目标为 role-root，提示系统角色不能修改，角色配置不变",
            ),
            ("TC_1059", "success=false，code=NOT_FOUND，提示角色不存在"),
            ("TC_1060", "success=true，data=null，回查无该角色，关联权限策略及角色绑定已移除"),
            (
                "TC_1061",
                "success=false，code=PERMISSION_DENIED，目标为 role-root，提示系统角色不能删除，回查角色仍存在",
            ),
            ("TC_1062", "success=false，code=NOT_FOUND，提示角色不存在"),
            (
                "TC_1063",
                "success=true，data 含 policy_version、templates，模板项有固定 ID、permissions、state、can_generate。使用仅有 role:list 的后台账号时，所有 can_generate 均为 false",
            ),
            (
                "TC_1064",
                "success=true，expected_policy_version 使用本次预览返回的整数，初始模板状态为 missing，data 含 id=role-sales、created=true、state=existing，角色列表可回读",
            ),
            (
                "TC_1065",
                "success=true，expected_policy_version 使用最新预览返回的整数，岗位已存在，返回 created=false，保留现有名称及状态",
            ),
            (
                "TC_1066",
                "success=false，code=CONFLICT，expected_policy_version 使用过期整数，提示权限配置变化，选择的岗位整批无写入",
            ),
            (
                "TC_1067",
                "success=false，code=INVALID_REQUEST，expected_policy_version 使用整数，提示请选择有效的内建岗位",
            ),
            (
                "TC_1068",
                "success=false，code=INVALID_REQUEST，expected_policy_version 使用整数，提示内建岗位不能重复选择",
            ),
            (
                "TC_2851",
                "success=true，data 为新角色 ID，列表只有一个 admin:list 及一个 WB-01，绑定给纯该角色的用户后其有效权限不会因此新增销售工作台需要的权限",
            ),
            ("TC_2852", "success=false，code=REQUEST_FIELD_INVALID，请求反序列化失败，未创建角色"),
            ("TC_2853", "success=false，code=REQUEST_FIELD_INVALID，请求反序列化失败，原工作台集合保留"),
            (
                "TC_2854",
                "success=true，回查工作台集合仅含 WB-02，角色名称及直接权限保持原值，写入 role.update 成功审计",
            ),
            (
                "TC_2855",
                "success=false，code=PERMISSION_DENIED，操作者有 role:update 且覆盖目标原有权限，但无 audit_log:list，提示不能授予超出自身权限范围的角色或权限，回查原权限未变更",
            ),
            (
                "TC_2857",
                "success=false，code=INVALID_REQUEST，版本取最新预览整数，预置销售模板未生成，提示所选内建岗位不存在或已失效，销售角色也未创建",
            ),
            (
                "TC_2858",
                "success=false，code=PERMISSION_DENIED，操作者可创建角色并覆盖销售模板权限但不覆盖仓库模板的全部权限，预置两个角色均不存在，整批不产生角色或权限绑定",
            ),
            (
                "TC_2860",
                "success=true，预置 role-sales 已软删除并取得最新策略版本，返回 created=false、state=deleted，角色列表仍不显示该角色",
            ),
            (
                "TC_2861",
                "success=false，code=PERMISSION_DENIED，使用缺少 role:create 的有效后台账号，requiredPermission=role:create，版本取最新整数，模板预览所列 can_generate=false，未创建模板角色",
            ),
        ],
    );
    register(
        &mut cases,
        "access_control",
        platform::validation,
        &[
            ("TC_009", "success=false，code=INVALID_REQUEST，提示调整原因不能为空"),
            ("TC_015", "success=false，code=INVALID_REQUEST，该类别不使用销售或采购资格记录"),
            ("TC_020", "success=false，code=INVALID_REQUEST，后续页必须携带目录范围版本"),
            ("TC_022", "success=false，code=QUERY_INVALID，ids 为必填查询参数"),
            ("TC_024", "success=false，code=INVALID_REQUEST，提示分页大小必须在 1–100 之间"),
            ("TC_026", "success=false，code=QUERY_INVALID，ids 包含空片段"),
            ("TC_028", "success=false，code=QUERY_INVALID，页码应为无符号整数"),
            ("TC_030", "success=false，code=QUERY_INVALID，ids 不允许显式空值"),
            ("TC_032", "success=false，code=INVALID_REQUEST，提示选择要检查的人员"),
            ("TC_034", "success=false，code=QUERY_INVALID，created_before 必须是 Unix 秒整数"),
            ("TC_036", "success=false，code=REQUEST_FIELD_INVALID，配置文件仅支持已登记的版本"),
            ("TC_043", "success=false，code=INVALID_REQUEST，应至少明确选择一项，未生成全量导出"),
            ("TC_048", "success=false，code=QUERY_INVALID，recipient 为必填参数"),
            ("TC_052", "success=false，code=INVALID_REQUEST，续页游标无效，未执行任何授权重算"),
            ("TC_055", "success=false，code=REQUEST_FIELD_INVALID，kind 不受支持，不会写入授权事件"),
            ("TC_1570", "success=false，code=NOT_FOUND，使用具备公司级配置读取资格的账号，提示人员不存在"),
            ("TC_1578", "success=false，code=INVALID_REQUEST，幂等键仅允许固定 ASCII 字符集，未创建组织"),
            ("TC_1588", "success=false，code=INVALID_REQUEST，必须同时提供有效组织筛选"),
            (
                "TC_1600",
                "success=false，code=INVALID_REQUEST，动作代码形式正确但并未登记，无法通过权限目录校验",
            ),
            ("TC_1601", "success=false，code=INVALID_REQUEST，不可通过授权文件写入受保护的超管角色"),
            ("TC_1605", "success=false，code=NOT_FOUND，角色标识格式合法但记录不存在"),
        ],
    );
    register(
        &mut cases,
        "account_profile",
        platform::validation,
        &[
            ("TC_060", "success=false，code=QUERY_INVALID"),
            ("TC_061", "success=false，code=QUERY_INVALID"),
            ("TC_1679", "success=false，code=QUERY_INVALID，data=null"),
        ],
    );
    register(
        &mut cases,
        "approval_copies",
        platform::validation,
        &[
            ("TC_081", "success=false，code=INVALID_REQUEST，提示抄送查询条件无效"),
            ("TC_083", "success=false，code=NOT_FOUND，data=null"),
            ("TC_084", "success=false，code=QUERY_INVALID"),
            ("TC_087", "success=false，code=INVALID_REQUEST，提示请选择 1 至 100 条抄送记录"),
            ("TC_1706", "success=false，code=INVALID_REQUEST，data=null，提示抄送查询条件无效"),
            ("TC_1707", "success=false，code=INVALID_REQUEST，data=null，提示抄送查询条件无效"),
            ("TC_1712", "success=false，code=INVALID_REQUEST，data=null，在查找记录前拒绝超量选择"),
        ],
    );
    register(
        &mut cases,
        "approval_instance",
        platform::validation,
        &[
            ("TC_095", "code=BUSINESS_RULE_BLOCKED，retryable=false"),
            ("TC_096", "code=BUSINESS_RULE_BLOCKED，提示 limit 与 page_size 的取值冲突"),
            ("TC_097", "code=BUSINESS_RULE_BLOCKED，提示 cursor 不得跨 view 使用"),
            ("TC_099", "code=NOT_FOUND，data=null"),
            ("TC_101", "code=BUSINESS_RULE_BLOCKED，提示游标必须是执行序号"),
            ("TC_103", "code=QUERY_INVALID"),
            ("TC_105", "code=NOT_FOUND，data=null"),
            ("TC_110", "code=NOT_FOUND，data=null"),
            ("TC_116", "code=QUERY_INVALID"),
            ("TC_120", "code=INVALID_REQUEST，提示刷新页面"),
            ("TC_130", "code=REQUEST_FIELD_INVALID，fieldErrors.decision 非空"),
            ("TC_134", "code=BUSINESS_RULE_BLOCKED，提示填写原因"),
            ("TC_137", "code=BUSINESS_RULE_BLOCKED，提示填写原因"),
            ("TC_1722", "code=BUSINESS_RULE_BLOCKED，提示结构化筛选需要 page"),
            ("TC_1723", "code=BUSINESS_RULE_BLOCKED，retryable=false"),
            ("TC_1725", "code=BUSINESS_RULE_BLOCKED，提示 limit 范围为 1 至 100"),
            ("TC_1731", "code=INVALID_REQUEST，提示游标无效"),
        ],
    );
    register(
        &mut cases,
        "approval_process",
        platform::validation,
        &[
            ("TC_144", "code=BUSINESS_RULE_BLOCKED，提示 limit 必须在 1 到 50 之间"),
            ("TC_149", "code=REQUEST_FIELD_INVALID，fieldErrors.draft_source 非空"),
            ("TC_151", "code=NOT_FOUND，data=null"),
            ("TC_153", "code=REQUEST_FIELD_INVALID，fieldErrors 含 nodes[0].display_order"),
        ],
    );
    register(
        &mut cases,
        "audit_logs",
        platform::validation,
        &[
            ("TC_163", "success=false，code=INVALID_REQUEST，fieldErrors 包含 page_size"),
            ("TC_164", "success=false，code=QUERY_INVALID"),
            ("TC_1785", "success=false，code=QUERY_INVALID，拒绝无法解析的结构化事件结果"),
        ],
    );
    register(
        &mut cases,
        "notifications",
        platform::validation,
        &[
            ("TC_678", "success=false，code=INVALID_REQUEST，提示分页条件无效"),
            ("TC_682", "success=false，code=NOT_FOUND，提示消息不存在"),
            ("TC_2454", "success=false，code=INVALID_REQUEST，data=null"),
            ("TC_2455", "success=false，code=INVALID_REQUEST，data=null"),
            ("TC_2456", "success=false，code=QUERY_INVALID"),
        ],
    );
    register(
        &mut cases,
        "personal_tasks",
        platform::validation,
        &[
            ("TC_768", "success=false，code=INVALID_REQUEST"),
            ("TC_770", "success=false，code=NOT_FOUND"),
            ("TC_774", "success=false，code=INVALID_REQUEST，校验 version"),
            ("TC_776", "success=false，code=INVALID_REQUEST"),
            ("TC_777", "success=false，code=NOT_FOUND，data=null"),
            ("TC_2608", "success=false，code=INVALID_REQUEST，data=null"),
            ("TC_2609", "success=false，code=QUERY_INVALID，data=null"),
            ("TC_2619", "success=false，code=REQUEST_FIELD_INVALID，fieldErrors.version 存在"),
            ("TC_2621", "success=false，code=INVALID_REQUEST，data=null"),
            ("TC_2622", "success=false，code=QUERY_INVALID"),
        ],
    );
    register(
        &mut cases,
        "work_item",
        platform::validation,
        &[
            ("TC_1529", "code=DATA_SCOPE_CHANGED，提示从第一页刷新"),
            ("TC_1530", "code=QUERY_INVALID"),
            ("TC_1531", "code=INVALID_REQUEST，提示状态与责任范围不匹配"),
            ("TC_1533", "code=INVALID_REQUEST，fieldErrors.page_size 非空"),
            ("TC_1535", "code=QUERY_INVALID"),
            ("TC_1538", "code=NOT_FOUND，data=null"),
            ("TC_1540", "code=QUERY_INVALID"),
            ("TC_1545", "code=REQUEST_FIELD_INVALID，fieldErrors.target_user_id 非空"),
            ("TC_3393", "code=INVALID_REQUEST，提示当前只支持 Asia/Shanghai"),
        ],
    );
    cases
}

fn register(
    cases: &mut Vec<RegisteredCase>,
    module: &'static str,
    scenario: ScenarioFn,
    entries: &[(&'static str, &'static str)],
) {
    cases.extend(entries.iter().map(|&(id, expected_contract)| RegisteredCase {
        id,
        module,
        expected_contract,
        handler: CaseHandler::Scenario(scenario),
    }));
}

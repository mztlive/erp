//! 按业务能力管理的错误文案。

pub(crate) mod background {
    use crate::Error;

    pub(crate) fn catalog_blocked() -> Error {
        Error::BusinessLogicError("本页部分目录计划未确认，请核对原连接任务".into())
    }

    pub(crate) fn product_forbidden() -> Error {
        Error::Forbidden("商品自动同步授权人已失效，请重新授权同步".into())
    }
}

pub(crate) mod integration_resolution {
    use crate::Error;

    pub(crate) const ASSIGNEE_DISALLOWED: &str = "独立复核人不得是当前处理人";
    pub(crate) const AUDIT_CONTEXT_INVALID: &str = "W29 审计动作未登记";
    pub(crate) fn command_receipt_missing() -> Error {
        Error::Internal("W29 命令回执对应任务缺失".into())
    }

    pub(crate) fn command_transaction_required() -> Error {
        Error::Internal("命令回放必须使用快照事务".into())
    }

    pub(crate) const COMMAND_UNAVAILABLE: &str = "W29 命令无法形成幂等指纹";
    pub(crate) const CONFIGURATION_FAILED: &str =
        "请先完成失败后、当前配置下的鉴权检查；连接仍异常或配置已变更时不能完成处理";
    pub(crate) const CUSTOMER_REFUND_BLOCKED: &str = "客户退款尚未过账";
    pub(crate) const CUSTOMER_REFUND_NOT_FOUND: &str = "证据引用的客户退款不存在";
    pub(crate) const HANDLE_DISALLOWED: &str = "健康检查不能用于当前异常的处理完成依据";
    pub(crate) const HANDLE_SUPPLIER_NOT_FOUND: &str =
        "未找到可重新处理的原供应商消息，请核对差异记录和原消息";
    pub(crate) fn handle_task_conflict() -> Error {
        Error::ConflictError("此差异已有处理任务，请打开关联任务继续处理".into())
    }

    pub(crate) const HANDLE_UNAVAILABLE: &str = "无法核验此类处理凭证，请重新选择与本次异常对应的核验记录";
    pub(crate) const LOAD_BOUND_WORK_ITEM_TASK_NOT_FOUND: &str = "正式任务不存在";
    pub(crate) const LOAD_NOT_FOUND: &str = "对账差异不存在";
    pub(crate) const MESSAGE_ID_SUBJECT_AS_DEREF_NOT_FOUND: &str = "关联入站消息不存在";
    pub(crate) const OBJECT_MISMATCH: &str = "证据类型与引用对象类型不匹配";
    pub(crate) const RECORD_CONFLICT: &str = "证据记录与当前业务项没有可验证的正式关联";
    pub(crate) const RECORD_NOT_FOUND: &str = "证据引用的差异复核记录不存在";
    pub(crate) const RECORD_POSITION_BLOCKED: &str = "差异复核记录不满足同一差异、已补证且岗位分离要求";
    pub(crate) fn record_submission_mismatch() -> Error {
        Error::ValidationError("指定的差异记录与提交内容不一致，请刷新页面后重试".into())
    }

    pub(crate) const REPLAY_ADAPTER_REGISTERED_MESSAGE_MESSAGE_TYPE_BLOCKED: &str =
        "尚不能确认原操作未完成，请先核对原业务结果，不要重复提交";
    pub(crate) const RESULT_FAILED: &str = "W29 业务结果未登记";
    pub(crate) fn source_system_not_found() -> Error {
        Error::NotFound("来源系统不存在".into())
    }

    pub(crate) const SUPPLIER_HANDLE_BLOCKED: &str =
        "所选凭证对应的供应商消息尚未处理完毕，请待处理完成后再核验";
    pub(crate) const SUPPLIER_REFUND_BLOCKED: &str = "供应商退款尚未过账";
    pub(crate) const SUPPLIER_REFUND_NOT_FOUND: &str = "证据引用的供应商退款不存在";
    pub(crate) fn task_command_invalid() -> Error {
        Error::ValidationError("未知任务回放命令".into())
    }

    pub(crate) const TASK_CONFLICT: &str = "任务已不再开放";
    pub(crate) const TASK_MISMATCH: &str = "任务与业务项的正式关联不一致";
    pub(crate) const TASK_NOT_FOUND: &str = "任务业务项不存在";
    pub(crate) const TASK_REVISION_CHANGED: &str = "任务或业务主题版本已变化，请刷新后重试";
    pub(crate) const TASK_TRANSACTION_REQUIRED: &str = "任务回放授权必须使用快照事务";
    pub(crate) const UPDATE_RECORD_CONFLICT: &str = "鉴权检查已有更新记录，请刷新后按最新结果处理";
    pub(crate) const VERIFY_CONNECTION_RECOVERY_NOT_FOUND: &str = "核验引用的健康检查不存在";
    pub(crate) const VERIFY_INBOX_MESSAGE_NOT_FOUND: &str = "证据引用的入站消息不存在";
    pub(crate) const VERIFY_REATTRIBUTION_BLOCKED: &str =
        "此类业务暂不支持重新采集资料，请联系管理员核对可用的处理方式";
    pub(crate) const VERIFY_SUPPLIER_REFUND_FACT_SUPPLIER_REFUND_NOT_FOUND: &str =
        "证据引用的供应商退款事实不存在";
    pub(crate) fn write_back_inbox_result_stage_not_found() -> Error {
        Error::NotFound("消息不存在".into())
    }
}

pub(crate) mod product_source_sync {
    use crate::Error;

    pub(crate) fn product_source_invalid() -> Error {
        Error::ValidationError("商品来源观察时间无效".into())
    }

    pub(crate) fn sku_source_conflict() -> Error {
        Error::ConflictError("资料来源规格已关联其他公司SKU".into())
    }

    pub(crate) fn source_binding_required() -> Error {
        Error::ValidationError("资料来源必须绑定公司规格".into())
    }
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn sku_not_found() -> Error {
        Error::NotFound("公司SKU不存在".into())
    }

    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商不存在".into())
    }

    pub(crate) fn supplier_product_not_found() -> Error {
        Error::NotFound("供应商商品不存在".into())
    }
}

pub(crate) mod source_media {
    use crate::Error;

    pub(crate) fn delete_supplier_image_failed() -> Error {
        Error::Internal("清理未使用的供应商图片失败".into())
    }

    pub(crate) fn image_forbidden() -> Error {
        Error::Forbidden("图片同步授权人已失效，请重新授权同步".into())
    }

    pub(crate) fn image_source_not_found() -> Error {
        Error::NotFound("图片来源同步任务不存在".into())
    }

    pub(crate) fn invalid_image_supplier_image_invalid() -> Error {
        Error::ValidationError("供应商图片格式、大小或实际尺寸无效；仅支持 PNG、JPEG、WebP".into())
    }

    pub(crate) fn product_image_blocked() -> Error {
        Error::BusinessLogicError("商品图片准备超时，部分图片等待重新核验".into())
    }

    pub(crate) fn save_supplier_failed() -> Error {
        Error::Internal("保存供应商商品图片失败，请重试".into())
    }

    pub(crate) fn source_image_failed() -> Error {
        Error::Internal("来源图片读取器初始化失败".into())
    }

    pub(crate) fn source_image_not_configured() -> Error {
        Error::ValidationError("来源图片内容校验密钥未配置".into())
    }

    pub(crate) fn supplier_image_blocked() -> Error {
        Error::BusinessLogicError("供应商图片不可读取，请核对图片来源".into())
    }

    pub(crate) fn supplier_image_failed() -> Error {
        Error::BusinessLogicError("供应商图片读取失败，请重试".into())
    }

    pub(crate) fn supplier_image_invalid() -> Error {
        Error::ValidationError("供应商图片地址无效，请核对来源".into())
    }

    pub(crate) fn supplier_image_mismatch() -> Error {
        Error::ValidationError("供应商图片实际格式与内容类型不一致".into())
    }

    pub(crate) fn supplier_image_read_blocked() -> Error {
        Error::BusinessLogicError("供应商图片读取超时，请重试".into())
    }

    pub(crate) fn supplier_product_changed() -> Error {
        Error::ConflictError("供应商商品已变化，图片将重新处理".into())
    }

    pub(crate) fn supplier_product_exceeded() -> Error {
        Error::ValidationError("供应商商品图片超过 10 MiB，请核对来源".into())
    }

    pub(crate) fn supplier_product_failed() -> Error {
        Error::Internal("供应商商品图片核验中断，请重试".into())
    }

    pub(crate) fn supplier_product_image_exceeded() -> Error {
        Error::ValidationError("供应商商品图片超过 100 张，请分批处理".into())
    }
}

pub(crate) mod supplier_catalog_adoption;

pub(crate) mod supplier_catalog_callbacks {
    use crate::Error;

    pub(crate) fn product_handle_conflict() -> Error {
        Error::ConflictError("商品同步通知的处理领取已失效，请等待下一轮自动恢复".into())
    }

    pub(crate) fn product_handle_duplicate() -> Error {
        Error::ConflictError("该商品同步通知已处理完成，无需重复处理".into())
    }

    pub(crate) fn product_missing() -> Error {
        Error::ValidationError("商品身份缺失".into())
    }

    pub(crate) fn product_permission_forbidden() -> Error {
        Error::Forbidden("商品采集授权人已无同步权限，请重新授权同步".into())
    }

    pub(crate) fn product_record_not_found() -> Error {
        Error::NotFound("未找到对应的商品同步通知记录，请刷新后核对".into())
    }

    pub(crate) fn product_specification_blocked() -> Error {
        Error::BusinessLogicError("商品或规格暂不可见，请核实原来源；不按缺项下架".into())
    }

    pub(crate) fn product_status_blocked() -> Error {
        Error::BusinessLogicError("商品补查未取得明确可售状态或采购报价".into())
    }

    pub(crate) fn product_supplier_mismatch() -> Error {
        Error::Forbidden("商品同步通知与当前供应商连接不匹配，请联系管理员核对连接配置".into())
    }

    pub(crate) fn product_time_mismatch() -> Error {
        Error::ConflictError("商品补查身份或观察时间不一致".into())
    }

    pub(crate) fn product_unsupported() -> Error {
        Error::ValidationError("不支持当前商品同步通知的目标类型，请核对通知内容".into())
    }

    pub(crate) fn source_product_unsupported() -> Error {
        Error::BusinessLogicError("来源尚不支持商品补查".into())
    }

    pub(crate) fn source_unsupported() -> Error {
        Error::BusinessLogicError("来源尚不支持可售地区补查".into())
    }

    pub(crate) fn update_product_conflict() -> Error {
        Error::ConflictError("已有更新商品观察，请重新查询".into())
    }

    pub(crate) fn update_product_not_found() -> Error {
        Error::NotFound("城市覆盖更新对应的商品目录不存在，请先同步供应商目录".into())
    }
}

pub(crate) mod supplier_connection_execution;

pub(crate) mod supplier_delivery_template {
    use crate::Error;

    pub(crate) fn template_current_revision_invalid() -> Error {
        Error::ValidationError("修改模板须提供当前版本".into())
    }
}

pub(crate) mod supplier_portal;

pub(crate) mod supply_governance;

pub(crate) mod work_item_responsibility {
    pub(crate) fn replacement_task_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("替代任务不存在".into())
    }

    pub(crate) fn replacement_task_ineligible() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError(
            "替代任务必须在关闭事务中仍是同一 W29 对象类别的开放正式任务".into(),
        )
    }

    pub(crate) fn unsupported_controlled_close() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("只有 W29 登记的异常对象允许受控关闭".into())
    }

    pub(crate) fn integration_error_task_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("集成异常任务不存在".into())
    }

    pub(crate) fn integration_error_task_category_changed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("任务类型与集成异常分类不一致，请刷新".into())
    }

    pub(crate) fn reconciliation_difference_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("对账差异不存在".into())
    }

    pub(crate) fn reconciliation_difference_closed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("对账差异已经关闭或形成正式结论".into())
    }

    pub(crate) fn handler_organization_missing() -> erp_workflow::Error {
        erp_workflow::Error::ValidationError("处理人缺少有效内部组织".into())
    }
}

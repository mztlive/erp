# erp-read-fulfillment

[履约中心](src/fulfillment_center/mod.rs) 在当前执行器读取客户验收资格、履约进度、采购来源及销售变更下限。验收命令结果须在原快照校验验收单与销售单的关联，再读取剩余资格并复验快照。

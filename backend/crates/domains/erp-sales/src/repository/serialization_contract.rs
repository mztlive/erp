//! 销售持久化 BSON 兼容与缺失字段合同，保留非平凡序列化约束测试。

mod sales_order_entity {
    use erp_core::ids::{ContractId, CustomerAccountId, PartyId, SalesOrderId};

    use crate::entity::sales_order::{BusinessType, OriginSystem, SalesOrder, SalesOrderData};

    fn data() -> SalesOrderData {
        SalesOrderData {
            sales_owner_user_id: "admin-1".to_string(),
            business_org_unit_id: "org-sales".to_string(),
            order_no: " SO-2026-0001 ".to_string(),
            business_type: BusinessType::GoodsService,
            origin_system: OriginSystem::Erp,
            source_identity_id: None,
            customer_id: CustomerAccountId::new("cust-1"),
            contract_id: Some(ContractId::new("contract-1")),
            settlement_party_id: PartyId::new("party-1"),
            source_status_code: None,
        }
    }

    #[test]
    fn sales_order_rejects_missing_owner_field_on_deserialize() {
        let order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
        let mut missing_owner = bson::serialize_to_document(&order).unwrap();
        missing_owner.remove("sales_owner_user_id");
        assert!(bson::deserialize_from_document::<SalesOrder>(missing_owner).is_err());
    }
}

mod sales_order_working_copy_line {
    use erp_core::ids::{SalesOrderWorkingCopyId, SalesOrderWorkingCopyLineId};

    use crate::entity::sales_order::working_copy_test_support::line_data;
    use crate::entity::sales_order::{SalesDeliveryAllocation, SalesOrderWorkingCopyLine};

    #[test]
    fn cleared_delivery_allocations_are_persisted_as_empty_list() {
        let mut data = line_data(1);
        let goods = data.goods.as_mut().unwrap();
        goods.delivery_allocations = vec![SalesDeliveryAllocation {
            recipient: "张三".into(),
            phone: "13800000000".into(),
            region_code: erp_core::region::RegionCode::parse("310115").unwrap(),
            region_name: "上海市浦东新区".into(),
            address: "测试路 1 号".into(),
            quantity: goods.quantity,
        }];
        let id = || SalesOrderWorkingCopyLineId::new("wcl-1");
        let copy = || SalesOrderWorkingCopyId::new("wc-1");
        let allocated = SalesOrderWorkingCopyLine::new(id(), copy(), data.clone()).unwrap();
        let document = bson::serialize_to_document(&allocated).unwrap();
        assert_eq!(document.get_array("delivery_allocations").unwrap().len(), 1);

        let goods = data.goods.as_mut().unwrap();
        goods.quantity = "0".parse().unwrap();
        goods.delivery_allocations.clear();
        let removed = SalesOrderWorkingCopyLine::new(id(), copy(), data).unwrap();
        let mut document = bson::serialize_to_document(&removed).unwrap();
        assert!(
            document.get_array("delivery_allocations").unwrap().is_empty(),
            "归零商品清空地址后，更新文档必须覆盖旧地址"
        );

        document.remove("delivery_allocations");
        let historical: SalesOrderWorkingCopyLine = bson::deserialize_from_document(document).unwrap();
        assert!(historical.delivery_allocations.is_empty(), "历史文档缺字段仍读为未指定");
    }

    #[test]
    fn legacy_gift_mode_is_rejected_in_stored_lines() {
        let mut data = line_data(1);
        data.goods.as_mut().unwrap().unit_price_gross = "0".parse().unwrap();
        let line = SalesOrderWorkingCopyLine::new(
            SalesOrderWorkingCopyLineId::new("line"),
            SalesOrderWorkingCopyId::new("draft"),
            data,
        )
        .unwrap();
        let mut stored = bson::serialize_to_document(&line).unwrap();
        stored.insert("pricing_mode", "GIFT");

        assert!(bson::deserialize_from_document::<SalesOrderWorkingCopyLine>(stored).is_err());
    }
}

mod procurement_price_basis {
    use crate::entity::sales_order::working_copy_test_support::line_data;
    use crate::entity::sales_order::{
        SalesOrderSubmissionLineData, SalesOrderWorkingCopyId, SalesOrderWorkingCopyLine,
        SalesProcurementPriceBasis,
    };

    #[test]
    fn selection_survives_draft_storage_and_submission_without_changing_amounts() {
        for basis in [SalesProcurementPriceBasis::Bulk, SalesProcurementPriceBasis::Dropship] {
            let mut data = line_data(1);
            data.goods.as_mut().unwrap().procurement_price_basis = Some(basis);
            let line = SalesOrderWorkingCopyLine::new(
                "line".to_owned().into(),
                SalesOrderWorkingCopyId::new("draft"),
                data,
            )
            .unwrap();

            let stored = bson::serialize_to_document(&line).unwrap();
            let restored: SalesOrderWorkingCopyLine = bson::deserialize_from_document(stored).unwrap();

            let submitted = SalesOrderSubmissionLineData::from_working_copy_line(&restored).unwrap();
            assert_eq!(submitted.goods.unwrap().procurement_price_basis, Some(basis));
            assert_eq!(restored.gross_amount.to_string(), "29.97");
        }
    }
}

//! Catalog entries implemented by the access-control integration driver.

use crate::catalog::Case;

const IMPLEMENTED_CASES: &[&str] = &[
    "TC_001", "TC_002", "TC_006", "TC_1599", "TC_1646", "TC_1647", "TC_1648", "TC_1649", "TC_1650",
    "TC_1651", "TC_1652", "TC_1653", "TC_1654", "TC_1655", "TC_1656", "TC_1657", "TC_1658", "TC_1659",
    "TC_1660", "TC_1661", "TC_1662", "TC_1663", "TC_1664", "TC_1665", "TC_1666", "TC_1667", "TC_1668",
    "TC_1669",
];

pub fn supports(case: &Case) -> bool {
    case.module == "access_control" && IMPLEMENTED_CASES.contains(&case.id.as_str())
}

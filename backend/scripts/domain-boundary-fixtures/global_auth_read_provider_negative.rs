use crate::wiring::authorization::MappingBindings;
use reporting::customer_quality::QualitySalesMapping as Quality;
fn bindings() -> MappingBindings {
    let mut registrations: MappingBindings = Vec::new();
    registrations.push((internal::CUSTOMER_QUALITY_CURRENT, Arc::new(Quality::new(sales, customer)?)));
    registrations
}

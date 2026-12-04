use reporting::dto::{QualityRow, QueryKind};
use reporting::customer_quality::QualitySalesMapping as Quality;

fn bindings(callback: fn(QueryKind) -> QualityRow) -> super::FactsBindings {
    let mut registrations: super::FactsBindings = Vec::new();
    registrations.push((internal::COMMAND.into(), Arc::new(order_flow::CommandFacts::new(callback))));
    registrations
}

fn views() {
    let mut views: Vec<(Permission, Arc<QualityRow>)> = Vec::new();
    views.push((internal::REPORT, Arc::new(QualityRow::new())));
}

#[cfg(test)]
mod tests {
    fn sample() {
        let mut registrations: super::MappingBindings = Vec::new();
        registrations.push((internal::CUSTOMER_QUALITY_CURRENT, Arc::new(Quality::new(sales, customer)?)));
    }
}

fn shadowed() {
    let mut rows: super::MappingBindings = Vec::new();
    let mut rows: Vec<(Permission, Arc<QualityRow>)> = Vec::new();
    rows.push((internal::REPORT, Arc::new(QualityRow::new())));
}

fn temporary(values: &mut Vec<(Permission, Arc<QualityRow>)>) {
    {
        let mut values: super::MappingBindings = Vec::new();
        values.push((internal::COMMAND, Arc::new(order_flow::CommandFacts::new())));
    }
    values.push((internal::REPORT, Arc::new(QualityRow::new())));
}

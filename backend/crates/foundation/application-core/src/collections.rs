use std::collections::HashSet;
use std::hash::Hash;

/// 去除重复项，保留每项首次出现的位置。
pub fn dedup_ordered<T>(values: impl IntoIterator<Item = T>) -> Vec<T>
where
    T: Hash + Eq + Clone,
{
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for value in values {
        if seen.insert(value.clone()) {
            unique.push(value);
        }
    }
    unique
}

/// 排序并保留每个值一次。
pub fn dedup_sorted<T>(values: impl IntoIterator<Item = T>) -> Vec<T>
where
    T: Ord,
{
    let mut values = values.into_iter().collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

/// 修剪空白，跳过空键，保留每个键第一次出现的位置。
pub fn dedup_trimmed_nonempty<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() || !seen.insert(trimmed) {
            continue;
        }
        unique.push(trimmed.to_string());
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_dedup_keeps_first_seen_order() {
        assert_eq!(
            dedup_ordered(["sup-1".to_string(), "sup-2".to_string(), "sup-1".to_string()]),
            vec!["sup-1".to_string(), "sup-2".to_string()]
        );
        assert!(dedup_ordered(Vec::<String>::new()).is_empty());
    }

    #[test]
    fn sorted_dedup_is_stable_for_batch_queries() {
        assert_eq!(
            dedup_sorted(["b".to_string(), "a".to_string(), "b".to_string()]),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn trimmed_ids_skip_blank_and_dedup() {
        assert_eq!(
            dedup_trimmed_nonempty([" buyer-1 ", "buyer-1", "   ", "buyer-2"]),
            vec!["buyer-1".to_string(), "buyer-2".to_string()]
        );
        assert!(dedup_trimmed_nonempty(["   ", ""]).is_empty());
    }
}

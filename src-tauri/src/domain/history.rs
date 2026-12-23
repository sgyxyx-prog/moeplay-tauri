pub use moeplay_core::history::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn reexported_history_types_keep_wire_format() {
        assert_eq!(
            ContentType::from_str("bangumi").unwrap(),
            ContentType::Anime
        );
        let record = HistoryRecord {
            id: "id".into(),
            content_id: "cid".into(),
            content_type: ContentType::Anime,
            title: "Title".into(),
            cover: None,
            source_id: "src".into(),
            chapter_id: None,
            chapter_title: None,
            page_index: 0,
            position_sec: 12.5,
            scroll_pct: 0.0,
            updated_at: 1_600_000_000_000,
            device_id: "dev".into(),
            deleted: false,
        };
        let value = serde_json::to_value(&record).unwrap();
        assert_eq!(value["progress"], 12.5);
    }
}

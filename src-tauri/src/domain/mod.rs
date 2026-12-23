pub mod history;

pub use moeplay_core::domain::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reexported_domain_types_keep_stable_wire_names() {
        let error = ProviderError {
            kind: ProviderErrorKind::RateLimited,
            message: "rate limited".into(),
            retryable: true,
            retry_after_ms: Some(1_000),
            provider_id: Some("fixture".into()),
            operation: Some("search".into()),
        };
        let value = serde_json::to_value(error).unwrap();
        assert_eq!(value["kind"], "rate_limited");
        assert_eq!(value["retryAfterMs"], 1_000);
    }
}

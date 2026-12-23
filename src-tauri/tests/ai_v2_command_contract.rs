use moeplay_lib::ai;
use moeplay_lib::commands as ai_v2;

#[test]
fn command_error_dto_is_secret_free_and_stable() {
    let error = ai_v2::AiV2ErrorDto {
        kind: ai::AiErrorKind::Auth,
        message: "credential rejected".to_string(),
        retryable: false,
        retry_after_ms: None,
    };
    let encoded = serde_json::to_string(&error).unwrap();
    assert_eq!(
        encoded,
        r#"{"kind":"auth","message":"credential rejected","retryable":false,"retryAfterMs":null}"#
    );
}

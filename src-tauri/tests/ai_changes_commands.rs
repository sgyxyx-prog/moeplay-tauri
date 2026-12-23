use moeplay_lib::commands as ai_changes_commands;

#[test]
fn command_slice_exports_expected_handlers() {
    let _ = ai_changes_commands::ai_changes_preview;
    let _ = ai_changes_commands::ai_changes_apply;
    let _ = ai_changes_commands::ai_changes_undo;
}

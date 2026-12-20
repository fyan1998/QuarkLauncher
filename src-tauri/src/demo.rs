pub async fn handle(
    _: &tauri::WebviewWindow,
    _: &str,
    _: &serde_json::Value,
) -> crate::common::Result<serde_json::Value> {
    Err("test-ui".into())
}

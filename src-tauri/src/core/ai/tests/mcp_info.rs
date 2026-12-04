use super::contract;
use crate::core::ai::mcp_info::info;

#[test]
fn contract_snippets() {
    let table = contract();
    let rows = table["mcp_snippets"].as_array().unwrap();
    assert!(rows.len() >= 4);
    for row in rows {
        let exe = row["exe"].as_str().unwrap();
        let project = row["project"].as_str().unwrap();
        let open = (project != "<project folder>").then_some(project);
        let i = info(exe, true, open);
        assert_eq!(
            i.claude_desktop,
            row["claude_desktop"].as_str().unwrap(),
            "{project}"
        );
        assert_eq!(
            i.claude_code,
            row["claude_code"].as_str().unwrap(),
            "{project}"
        );
        assert_eq!(i.codex, row["codex"].as_str().unwrap(), "{project}");
        assert_eq!(i.project.as_deref(), open);
        let v: serde_json::Value = serde_json::from_str(&i.claude_desktop).unwrap();
        assert_eq!(v["mcpServers"]["kalem"]["command"], exe);
        assert_eq!(v["mcpServers"]["kalem"]["args"][0], project);
    }
}

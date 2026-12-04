use super::model::AiMcpInfo;

pub const NO_PROJECT: &str = "<project folder>";

fn json_str(s: &str) -> String {
    serde_json::to_string(s).expect("a string")
}

fn toml_str(s: &str) -> String {
    if s.contains('\'') {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{s}'")
    }
}

pub fn claude_desktop(exe: &str, project: &str) -> String {
    format!(
        "{{\n  \"mcpServers\": {{\n    \"kalem\": {{\n      \"command\": {},\n      \"args\": [{}]\n    }}\n  }}\n}}",
        json_str(exe),
        json_str(project)
    )
}

pub fn claude_code(exe: &str, project: &str) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\\\""));
    format!("claude mcp add kalem -- {} {}", q(exe), q(project))
}

pub fn codex(exe: &str, project: &str) -> String {
    format!(
        "[mcp_servers.kalem]\ncommand = {}\nargs = [{}]",
        toml_str(exe),
        toml_str(project)
    )
}

pub fn info(exe: &str, exists: bool, project: Option<&str>) -> AiMcpInfo {
    let p = project.unwrap_or(NO_PROJECT);
    AiMcpInfo {
        exe: exe.to_string(),
        exists,
        project: project.map(str::to_string),
        claude_desktop: claude_desktop(exe, p),
        claude_code: claude_code(exe, p),
        codex: codex(exe, p),
    }
}

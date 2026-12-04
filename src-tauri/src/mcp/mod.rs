pub mod tools;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData as McpError, ServerHandler};

use crate::core::ai::view::{View, read_only_std};
use crate::core::fs::ProjectFs;

const USAGE: &str = "usage: kalem-mcp <project folder>\n\
A read-only MCP server (stdio) for one Kalem project. Add it to your AI app's MCP settings \
(Kalem's Settings > AI shows the exact snippet).";

struct Kalem {
    root: PathBuf,
    fs: Arc<dyn ProjectFs>,
}

fn tool_list() -> Vec<Tool> {
    tools::list()
        .into_iter()
        .map(|(name, desc, schema)| {
            let schema = match schema {
                serde_json::Value::Object(m) => m,
                _ => unreachable!("tool schemas are objects"),
            };
            Tool::new(name, desc, schema).with_annotations(
                ToolAnnotations::new()
                    .read_only(true)
                    .destructive(false)
                    .idempotent(true)
                    .open_world(false),
            )
        })
        .collect()
}

impl Kalem {
    fn run_tool(&self, req: &CallToolRequestParams) -> CallToolResult {
        let args = req.arguments.clone().unwrap_or_default();
        let answer = View::load(&*self.fs, &self.root)
            .map_err(|_| tools::ToolError("the project folder can't be read".into()))
            .and_then(|view| tools::call(&*self.fs, &view, &req.name, &args));
        match answer {
            Ok(v) => CallToolResult::success(vec![ContentBlock::text(
                serde_json::to_string(&v).expect("plain data"),
            )]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e.0)]),
        }
    }
}

impl ServerHandler for Kalem {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("kalem", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Read-only access to one Kalem writing project: its scenes, Codex and Lore \
                 entries, outline, stats and story memory.",
            )
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, McpError>> + Send + '_ {
        std::future::ready(Ok(ListToolsResult::with_all_items(tool_list())))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tool_list().into_iter().find(|t| t.name == name)
    }

    fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<CallToolResponse, McpError>> + Send + '_ {
        std::future::ready(Ok(self.run_tool(&request).into()))
    }
}

fn check(fs: &dyn ProjectFs, root: &Path) -> Result<(), String> {
    View::load(fs, root)
        .map(|_| ())
        .map_err(|_| format!("kalem-mcp: not a Kalem project: {}", root.display()))
}

pub fn run(args: Vec<String>) -> ExitCode {
    let [folder] = &args[..] else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if folder == "--help" || folder == "-h" {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let root = PathBuf::from(folder);
    let fs = read_only_std();
    if let Err(msg) = check(&*fs, &root) {
        eprintln!("{msg}");
        return ExitCode::from(2);
    }
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("kalem-mcp: no runtime: {e}");
            return ExitCode::from(1);
        }
    };
    let server = Kalem { root, fs };
    let result = rt.block_on(async move {
        let running = server
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| e.to_string())?;
        running.waiting().await.map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kalem-mcp: {e}");
            ExitCode::from(1)
        }
    }
}

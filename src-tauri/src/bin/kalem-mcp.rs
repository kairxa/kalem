fn main() -> std::process::ExitCode {
    kalem_ai::mcp::run(std::env::args().skip(1).collect())
}

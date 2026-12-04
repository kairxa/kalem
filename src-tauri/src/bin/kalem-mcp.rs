fn main() -> std::process::ExitCode {
    kalem_lib::mcp::run(std::env::args().skip(1).collect())
}

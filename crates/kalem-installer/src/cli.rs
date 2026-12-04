use std::fmt;

use crate::config::{Channel, EditionConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Interactive,
    InstallChannel(Channel),
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError(pub String);

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CliError {}

fn parse_channel_value(value: &str) -> Result<Channel, CliError> {
    match value {
        "stable" => Ok(Channel::Stable),
        "early-access" => Ok(Channel::EarlyAccess),
        other => Err(CliError(format!(
            "invalid --channel value '{other}' (expected 'stable' or 'early-access')"
        ))),
    }
}

pub fn parse_args<I>(args: I) -> Result<CliAction, CliError>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let _program = iter.next();

    let mut channel: Option<Channel> = None;
    let mut help = false;
    let mut version = false;

    while let Some(arg) = iter.next() {
        if arg == "-h" || arg == "--help" {
            help = true;
        } else if arg == "-V" || arg == "--version" {
            version = true;
        } else if arg == "--channel" {
            if channel.is_some() {
                return Err(CliError("duplicate --channel option".into()));
            }
            let Some(val) = iter.next() else {
                return Err(CliError(
                    "--channel requires a value ('stable' or 'early-access')".into(),
                ));
            };
            channel = Some(parse_channel_value(&val)?);
        } else if let Some(val) = arg.strip_prefix("--channel=") {
            if channel.is_some() {
                return Err(CliError("duplicate --channel option".into()));
            }
            channel = Some(parse_channel_value(val)?);
        } else {
            return Err(CliError(format!("unknown argument '{arg}'")));
        }
    }

    if help {
        return Ok(CliAction::Help);
    }
    if version {
        return Ok(CliAction::Version);
    }
    match channel {
        Some(ch) => Ok(CliAction::InstallChannel(ch)),
        None => Ok(CliAction::Interactive),
    }
}

pub fn help_text(edition: &EditionConfig) -> String {
    format!(
        "{title} {ver}\n\nUsage:\n  {bin} [--channel <stable|early-access>]\n\nOptions:\n  --channel <stable|early-access>  Install a specific release channel without fallback\n  -h, --help                       Show this help message\n  -V, --version                    Show version information\n",
        title = edition.installer_title,
        ver = env!("CARGO_PKG_VERSION"),
        bin = edition.bin_name
    )
}

pub fn version_text(edition: &EditionConfig) -> String {
    format!("{} {}", edition.installer_title, env!("CARGO_PKG_VERSION"))
}

use serde_json::{Value, json};

use super::model::AiProviderId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Think {
    Least,
    Low,
    Medium,
    High,
}

impl Think {
    pub fn effort(self) -> &'static str {
        match self {
            Think::Least => "none",
            Think::Low => "low",
            Think::Medium => "medium",
            Think::High => "high",
        }
    }
}

impl From<super::model::AiThink> for Think {
    fn from(t: super::model::AiThink) -> Self {
        match t {
            super::model::AiThink::Low => Think::Low,
            super::model::AiThink::Medium => Think::Medium,
            super::model::AiThink::High => Think::High,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Caps {
    #[default]
    Unknown,
    None,
    Efforts {
        values: Option<Vec<String>>,
        mandatory: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub caps: Caps,
    pub max_out: Option<u32>,
    pub price: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Effort(String),
    GeminiLevel(&'static str),
    GeminiBudget(u32),
    OllamaThink(Value),
}

impl Control {
    pub fn is_off(&self) -> bool {
        match self {
            Control::Effort(e) => e == "none",
            Control::GeminiBudget(b) => *b == 0,
            Control::OllamaThink(v) => *v == Value::Bool(false),
            Control::GeminiLevel(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub control: Option<Control>,
    pub headroom: bool,
}

pub const HEADROOM: u32 = 16_000;

pub fn headroom(want: Think) -> u32 {
    match want {
        Think::Least | Think::Low => HEADROOM,
        Think::Medium => 24_000,
        Think::High => 32_000,
    }
}

const ORDER: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

fn rank(e: &str) -> Option<usize> {
    ORDER.iter().position(|x| *x == e)
}

pub fn lowest(values: &[String], mandatory: bool, floor: &str) -> Option<String> {
    let min = rank(floor).unwrap_or(0);
    let known = || {
        values
            .iter()
            .filter_map(|v| rank(v).map(|r| (r, v)))
            .filter(|(_, v)| !(mandatory && v.as_str() == "none"))
    };
    known()
        .filter(|(r, _)| *r >= min)
        .min_by_key(|(r, _)| *r)
        .or_else(|| {
            known()
                .filter(|(r, v)| *r < min && (min == 0 || v.as_str() != "none"))
                .max_by_key(|(r, _)| *r)
        })
        .map(|(_, v)| v.clone())
}

fn gemini_control(model: &str, want: Think) -> Option<Control> {
    let m = model.to_ascii_lowercase();
    let rest = m.strip_prefix("gemini-")?;
    let major: u32 = rest
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    if major >= 3 {
        return match want {
            Think::Least if m.contains("flash-lite") => None,
            Think::Least | Think::Low => Some(Control::GeminiLevel("LOW")),
            Think::Medium => Some(Control::GeminiLevel("MEDIUM")),
            Think::High => Some(Control::GeminiLevel("HIGH")),
        };
    }
    if rest.starts_with("2.5") {
        let budget = match want {
            Think::Least if m.contains("flash-lite") => return None,
            Think::Least if m.contains("pro") => 128,
            Think::Least => 0,
            Think::Low => 1_024,
            Think::Medium => 8_192,
            Think::High => 24_576,
        };
        return Some(Control::GeminiBudget(budget));
    }
    None
}

pub fn preferred(provider: AiProviderId, model: &str, caps: &Caps, want: Think) -> Option<Control> {
    let floor = want.effort();
    let named = || Control::Effort((if want == Think::Least { "low" } else { floor }).into());
    match provider {
        AiProviderId::Custom => None,
        AiProviderId::Gemini => match caps {
            Caps::None => None,
            _ => gemini_control(model, want),
        },
        AiProviderId::Ollama => match caps {
            Caps::None => None,
            _ if model.starts_with("gpt-oss") => {
                Some(Control::OllamaThink(json!(if want == Think::Least {
                    "low"
                } else {
                    floor
                })))
            }
            Caps::Efforts { .. } => Some(Control::OllamaThink(Value::Bool(want != Think::Least))),
            Caps::Unknown => None,
        },
        AiProviderId::Anthropic => match caps {
            Caps::None => None,
            Caps::Efforts {
                values: Some(v), ..
            } => match want {
                Think::Least => v
                    .iter()
                    .any(|e| e == "low")
                    .then(|| Control::Effort("low".into())),
                _ => lowest(v, true, floor).map(Control::Effort),
            },
            _ => Some(named()),
        },
        AiProviderId::Openrouter | AiProviderId::Openai | AiProviderId::Chatgpt => match caps {
            Caps::None => None,
            Caps::Efforts {
                values: Some(v),
                mandatory,
            } => lowest(v, *mandatory, floor).map(Control::Effort),
            Caps::Efforts {
                values: None,
                mandatory,
            } => Some(if want == Think::Least && *mandatory {
                Control::Effort("low".into())
            } else {
                Control::Effort(floor.into())
            }),
            Caps::Unknown => Some(named()),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Refused {
    pub controls: Vec<Control>,
    pub headroom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drop {
    Control,
    Headroom,
}

pub fn without(steps: &[Step], refused: &Refused) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for s in steps {
        let mut s = s.clone();
        if s.control
            .as_ref()
            .is_some_and(|c| refused.controls.contains(c))
        {
            s.control = None;
        }
        if refused.headroom {
            s.headroom = false;
        }
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

pub fn ladder(provider: AiProviderId, model: &str, caps: &Caps, want: Think) -> Vec<Step> {
    let mut steps = Vec::new();
    if let Some(c) = preferred(provider, model, caps, want) {
        steps.push(Step {
            control: Some(c),
            headroom: true,
        });
    }
    steps.push(Step {
        control: None,
        headroom: true,
    });
    steps.push(Step {
        control: None,
        headroom: false,
    });
    steps
}

pub fn cap(
    answer: u32,
    step: &Step,
    room: u32,
    max_out: Option<u32>,
    context: u32,
    prompt: u32,
) -> u32 {
    let want = if step.headroom {
        answer.saturating_add(room)
    } else {
        answer
    };
    let left = context.saturating_sub(prompt.saturating_add(prompt / 20).saturating_add(256));
    want.min(max_out.unwrap_or(u32::MAX)).min(left).max(answer)
}

pub fn expected(control: Option<&Control>, caps: &Caps, want: Think) -> u32 {
    if control.is_some_and(Control::is_off) {
        return 0;
    }
    let reasons = match (control, caps) {
        (_, Caps::None) => false,
        (_, Caps::Efforts { .. }) => true,
        (Some(Control::GeminiLevel(_) | Control::GeminiBudget(_) | Control::OllamaThink(_)), _) => {
            true
        }
        _ => false,
    };
    match (reasons, want) {
        (false, _) => 0,
        (true, Think::Least) => 800,
        (true, Think::Low) => 2_000,
        (true, Think::Medium) => 6_000,
        (true, Think::High) => 12_000,
    }
}

pub fn expected_for(provider: AiProviderId, model: &str, facts: &Facts, want: Think) -> u32 {
    let control = preferred(provider, model, &facts.caps, want);
    expected(control.as_ref(), &facts.caps, want)
}

pub fn strip_think(text: &str, orphan: bool) -> &str {
    let mut t = text.trim_start();
    if orphan
        && !t.starts_with("<think>")
        && let Some(i) = t.find("</think>")
        && !t[..i].contains("<think>")
    {
        let after = &t[i + "</think>".len()..];
        let own_line = t[..i].trim_end_matches([' ', '\t']).ends_with('\n')
            && after
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with('\n');
        if own_line || !t[..i].contains("\n\n") {
            t = after.trim_start();
        }
    }
    while let Some(rest) = t.strip_prefix("<think>") {
        t = match rest.find("</think>") {
            Some(i) => rest[i + "</think>".len()..].trim_start(),
            None => "",
        };
    }
    t
}

pub fn openrouter_caps(m: &Value) -> Caps {
    let Some(r) = m.get("reasoning").filter(|r| r.is_object()) else {
        let reasons = m
            .get("supported_parameters")
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().any(|p| p == "reasoning"));
        return if reasons {
            Caps::Efforts {
                values: None,
                mandatory: false,
            }
        } else if m.get("supported_parameters").is_some() {
            Caps::None
        } else {
            Caps::Unknown
        };
    };
    let mandatory = r.get("mandatory").and_then(Value::as_bool).unwrap_or(false);
    let values = r
        .get("supported_efforts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        });
    Caps::Efforts { values, mandatory }
}

pub fn anthropic_caps(m: &Value) -> Caps {
    let Some(e) = m.get("capabilities").and_then(|c| c.get("effort")) else {
        return Caps::Unknown;
    };
    if e.get("supported").and_then(Value::as_bool) != Some(true) {
        return Caps::None;
    }
    let values = ORDER
        .iter()
        .filter(|l| {
            e.get(**l)
                .and_then(|x| x.get("supported"))
                .and_then(Value::as_bool)
                == Some(true)
        })
        .map(|l| l.to_string())
        .collect();
    Caps::Efforts {
        values: Some(values),
        mandatory: false,
    }
}

pub fn gemini_caps(m: &Value) -> Caps {
    match m.get("thinking").and_then(Value::as_bool) {
        Some(false) => Caps::None,
        _ => Caps::Unknown,
    }
}

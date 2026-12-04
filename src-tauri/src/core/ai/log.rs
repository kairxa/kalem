#[cfg(test)]
use std::sync::Mutex;

#[cfg(test)]
static SINK: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(msg: &str) {
    crate::core::log(&format!("ai: {msg}"));
    #[cfg(test)]
    SINK.lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(msg.to_string());
}

#[cfg(test)]
pub fn captured() -> String {
    SINK.lock().unwrap_or_else(|p| p.into_inner()).join("\n")
}

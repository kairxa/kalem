use crate::core::model::{VibrancyApplied, VibrancyEffect, VibrancyResult};

pub const MICA_BUILD: u32 = 22_000;
pub const ACRYLIC_BUILD: u32 = 17_763;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows { build: u32 },
    Macos,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    ApplyMica,
    ApplyAcrylic,
    ApplyVibrancy,
    Clear,
    Refuse(VibrancyResult),
}

pub fn none(reason: Option<&str>) -> VibrancyResult {
    VibrancyResult {
        applied: VibrancyApplied::None,
        reason: reason.map(str::to_string),
    }
}

pub fn vibrancy_plan(os: Os, effect: VibrancyEffect, transparency_on: bool) -> Plan {
    let plan = match (effect, os) {
        (VibrancyEffect::None, _) => return Plan::Clear,
        (VibrancyEffect::Mica, Os::Windows { build }) if build >= MICA_BUILD => Plan::ApplyMica,
        (VibrancyEffect::Acrylic, Os::Windows { build }) if build >= ACRYLIC_BUILD => {
            Plan::ApplyAcrylic
        }
        (VibrancyEffect::Mica | VibrancyEffect::Acrylic, Os::Macos) => Plan::ApplyVibrancy,
        _ => return Plan::Refuse(none(Some("unsupported"))),
    };
    if transparency_on {
        plan
    } else {
        Plan::Refuse(none(Some("transparency_off")))
    }
}

pub trait Material {
    fn clear_effects(&self);
    fn apply(&self, plan: &Plan, dark: bool) -> Result<VibrancyApplied, String>;
    fn set_background(&self, opaque: bool) -> Result<(), String>;
}

pub fn run(window: &dyn Material, plan: Plan, dark: bool) -> VibrancyResult {
    match plan {
        Plan::Refuse(result) => {
            clear(window);
            result
        }
        Plan::Clear => {
            clear(window);
            none(None)
        }
        apply => {
            window.clear_effects();
            let done = window
                .apply(&apply, dark)
                .and_then(|applied| window.set_background(false).map(|()| applied));
            match done {
                Ok(applied) => VibrancyResult {
                    applied,
                    reason: None,
                },
                Err(message) => {
                    crate::core::log(&format!("window effect failed: {message}"));
                    clear(window);
                    none(Some(&format!("failed: {message}")))
                }
            }
        }
    }
}

fn clear(window: &dyn Material) {
    window.clear_effects();
    let _ = window.set_background(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use VibrancyEffect::{Acrylic, Mica, None as Off};

    const WIN11: Os = Os::Windows { build: 22_631 };
    const WIN10: Os = Os::Windows { build: 19_045 };

    fn refused(reason: &str) -> Plan {
        Plan::Refuse(none(Some(reason)))
    }

    #[test]
    fn the_plan_table() {
        let rows: &[(Os, VibrancyEffect, bool, Plan)] = &[
            (WIN11, Mica, true, Plan::ApplyMica),
            (Os::Windows { build: 22_000 }, Mica, true, Plan::ApplyMica),
            (
                Os::Windows { build: 21_999 },
                Mica,
                true,
                refused("unsupported"),
            ),
            (WIN10, Mica, true, refused("unsupported")),
            (WIN11, Acrylic, true, Plan::ApplyAcrylic),
            (WIN10, Acrylic, true, Plan::ApplyAcrylic),
            (
                Os::Windows { build: 17_763 },
                Acrylic,
                true,
                Plan::ApplyAcrylic,
            ),
            (
                Os::Windows { build: 17_134 },
                Acrylic,
                true,
                refused("unsupported"),
            ),
            (WIN11, Mica, false, refused("transparency_off")),
            (WIN10, Acrylic, false, refused("transparency_off")),
            (WIN10, Mica, false, refused("unsupported")),
            (Os::Macos, Mica, true, Plan::ApplyVibrancy),
            (Os::Macos, Acrylic, true, Plan::ApplyVibrancy),
            (Os::Macos, Mica, false, refused("transparency_off")),
            (Os::Other, Mica, true, refused("unsupported")),
            (Os::Other, Acrylic, true, refused("unsupported")),
            (WIN11, Off, true, Plan::Clear),
            (WIN11, Off, false, Plan::Clear),
            (WIN10, Off, true, Plan::Clear),
            (Os::Macos, Off, true, Plan::Clear),
            (Os::Other, Off, true, Plan::Clear),
        ];
        for (os, effect, on, want) in rows {
            assert_eq!(
                &vibrancy_plan(*os, *effect, *on),
                want,
                "{os:?} {effect:?} transparency {on}"
            );
        }
    }

    #[test]
    fn refusals_answer_none_with_a_reason() {
        let Plan::Refuse(r) = vibrancy_plan(Os::Other, Mica, true) else {
            panic!("expected a refusal")
        };
        assert_eq!(r.applied, VibrancyApplied::None);
        assert_eq!(r.reason.as_deref(), Some("unsupported"));
    }

    #[derive(Default)]
    struct FakeWindow {
        calls: std::cell::RefCell<Vec<String>>,
        fail_apply: bool,
        fail_clear_bg: bool,
    }

    impl Material for FakeWindow {
        fn clear_effects(&self) {
            self.calls.borrow_mut().push("clear_effects".into());
        }
        fn apply(&self, plan: &Plan, dark: bool) -> Result<VibrancyApplied, String> {
            self.calls
                .borrow_mut()
                .push(format!("apply {plan:?} dark={dark}"));
            if self.fail_apply {
                return Err("boom".into());
            }
            Ok(match plan {
                Plan::ApplyMica => VibrancyApplied::Mica,
                Plan::ApplyAcrylic => VibrancyApplied::Acrylic,
                _ => VibrancyApplied::Vibrancy,
            })
        }
        fn set_background(&self, opaque: bool) -> Result<(), String> {
            self.calls.borrow_mut().push(
                if opaque {
                    "bg opaque"
                } else {
                    "bg transparent"
                }
                .into(),
            );
            if !opaque && self.fail_clear_bg {
                return Err("no transparent webview".into());
            }
            Ok(())
        }
    }

    impl FakeWindow {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    #[test]
    fn applying_makes_the_webview_transparent_last() {
        let w = FakeWindow::default();
        let r = run(&w, Plan::ApplyMica, true);
        assert_eq!(
            r,
            VibrancyResult {
                applied: VibrancyApplied::Mica,
                reason: None
            }
        );
        assert_eq!(
            w.calls(),
            [
                "clear_effects",
                "apply ApplyMica dark=true",
                "bg transparent"
            ]
        );
        let w = FakeWindow::default();
        assert_eq!(
            run(&w, Plan::ApplyAcrylic, false).applied,
            VibrancyApplied::Acrylic
        );
        assert_eq!(w.calls().last().unwrap(), "bg transparent");
    }

    #[test]
    fn clearing_and_refusing_make_it_opaque() {
        let w = FakeWindow::default();
        assert_eq!(run(&w, Plan::Clear, true), none(None));
        assert_eq!(w.calls(), ["clear_effects", "bg opaque"]);
        let w = FakeWindow::default();
        assert_eq!(
            run(&w, refused("unsupported"), true),
            none(Some("unsupported"))
        );
        assert_eq!(w.calls(), ["clear_effects", "bg opaque"]);
    }

    #[test]
    fn a_failed_effect_never_rejects_it_answers_failed_and_ends_opaque() {
        let w = FakeWindow {
            fail_apply: true,
            ..Default::default()
        };
        assert_eq!(run(&w, Plan::ApplyMica, true), none(Some("failed: boom")));
        assert_eq!(
            w.calls(),
            [
                "clear_effects",
                "apply ApplyMica dark=true",
                "clear_effects",
                "bg opaque"
            ]
        );
        let w = FakeWindow {
            fail_clear_bg: true,
            ..Default::default()
        };
        assert_eq!(
            run(&w, Plan::ApplyMica, false),
            none(Some("failed: no transparent webview"))
        );
        assert_eq!(w.calls().last().unwrap(), "bg opaque");
    }
}

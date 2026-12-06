use crate::error::InstallerError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishStep {
    Close,
    ShowCancelled,
    ShowError,
}

pub fn after_finish(result: &Result<(), InstallerError>, close_on_finish: bool) -> FinishStep {
    match result {
        Ok(()) => FinishStep::Close,
        Err(_) if close_on_finish => FinishStep::Close,
        Err(InstallerError::Cancelled) => FinishStep::ShowCancelled,
        Err(_) => FinishStep::ShowError,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_ignores_a_late_network_error() {
        let late = Err(InstallerError::Network("connection reset".into()));
        assert_eq!(after_finish(&late, true), FinishStep::Close);
        assert_eq!(after_finish(&late, false), FinishStep::ShowError);
    }

    #[test]
    fn every_error_closes_once_the_user_asked_to_close() {
        for err in [
            InstallerError::Cancelled,
            InstallerError::Network("reset".into()),
            InstallerError::Timeout("slow".into()),
        ] {
            assert_eq!(after_finish(&Err(err), true), FinishStep::Close);
        }
    }

    #[test]
    fn an_open_window_reports_cancel_and_errors() {
        assert_eq!(
            after_finish(&Err(InstallerError::Cancelled), false),
            FinishStep::ShowCancelled
        );
        assert_eq!(after_finish(&Ok(()), false), FinishStep::Close);
        assert_eq!(after_finish(&Ok(()), true), FinishStep::Close);
    }
}

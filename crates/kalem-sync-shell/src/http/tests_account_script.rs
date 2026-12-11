use super::*;

pub(super) type ReplyObserver = Arc<dyn Fn(&Request, &Response) -> bool + Send + Sync>;
type AccountWireReply = Result<Response, (SendError, bool)>;
pub(super) type ReplyHook =
    Arc<dyn Fn(&Request, &Response) -> Option<Result<Response, SendError>> + Send + Sync>;
pub(super) type AfterReportHook = Arc<dyn Fn(&Request) + Send + Sync>;

impl Http {
    #[must_use]
    pub fn for_test_with_clocks(
        base: &str,
        timeouts: Timeouts,
        elapsed: super::super::worker::Clock,
        wall: super::super::worker::WallClock,
    ) -> Self {
        let url = url::Url::parse(base).expect("a test base is a URL");
        assert_eq!(url.scheme(), "http", "a test base is loopback http");
        assert_eq!(
            url.host_str(),
            Some("127.0.0.1"),
            "a test base never leaves 127.0.0.1"
        );
        assert_eq!(url.path(), "/", "a test base carries no path");
        assert!(url.query().is_none(), "a test base carries no query");
        Self::build(
            base.trim_end_matches('/').to_owned(),
            true,
            timeouts,
            Some((elapsed, wall)),
        )
    }

    pub(crate) fn on_after_report(&self, hook: AfterReportHook) {
        *self.inner.after_report.lock().unwrap() = Some(hook);
    }

    pub(super) fn run_after_report(&self, req: &Request) {
        let hook = self.inner.after_report.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(req);
        }
    }

    pub(crate) fn on_account_reply(&self, hook: ReplyObserver) {
        self.map_account_reply(Arc::new(move |req, res| {
            hook(req, res).then_some(Err(SendError::Network))
        }));
    }

    pub(crate) fn map_account_reply(&self, hook: ReplyHook) {
        *self.inner.reply_hook.lock().unwrap() = Some(hook);
    }

    pub(super) fn script_account_reply(
        &self,
        req: &Request,
        reply: AccountWireReply,
    ) -> AccountWireReply {
        let hook = self.inner.reply_hook.lock().unwrap().clone();
        let replacement = hook.and_then(|hook| reply.as_ref().ok().and_then(|res| hook(req, res)));
        replacement.map_or(reply, |reply| reply.map_err(|error| (error, false)))
    }
}

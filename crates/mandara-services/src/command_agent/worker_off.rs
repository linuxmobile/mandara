//! The command agent's public surface when this build has no local inference
//! (feature `ai` off).
//!
//! Every item here has the signature its real counterpart in [`super::worker`]
//! has, so callers compile unchanged, and every entry point that would need a
//! model returns an error naming the reason instead of pretending to work
//! (`docs/architecture/features-audit.md`). Nothing here starts a thread, owns
//! a buffer or touches the network.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::{Result, bail};
use mandara_i18n::t;

use super::{Event, Request};

/// The message every gated entry point returns. One place, so the CLI, Studio
/// and the launcher all say the same thing.
fn unavailable() -> String {
    t("This build was compiled without local AI").to_string()
}

/// Nothing to purge: no model was ever loaded.
pub fn purge() {}

/// No request can be in flight in this build.
pub fn active_requests() -> usize {
    0
}

/// Cancellation handle with the same shape as the real one: dropping it asks
/// the (absent) work to stop.
#[derive(Default)]
pub struct Job(Arc<AtomicBool>);

impl Job {
    /// Share the cancellation flag with work owned by this view.
    pub fn cancellation(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// The `agent-worker` subcommand: refuses instead of exiting 0 and looking
/// like a worker that produced nothing.
pub fn worker_main(_settings: impl FnOnce() -> Vec<super::catalog::Command>) -> Result<()> {
    bail!("{}", unavailable())
}

/// Running a request directly (the test bench does this): refuse, and report it
/// on the event channel so a UI waiting for events is not left hanging.
pub fn run(_request: Request, _cancel: Arc<AtomicBool>, events: async_channel::Sender<Event>) -> Result<()> {
    let message = unavailable();
    let _ = events.send_blocking(Event::Error { message: message.clone() });
    bail!("{message}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_ai_refuses_instead_of_pretending() {
        assert!(worker_main(Vec::new).is_err());
        let job = Job(Arc::new(AtomicBool::new(false)));
        assert!(!job.cancellation().load(std::sync::atomic::Ordering::Acquire));
        drop(job);
        assert_eq!(active_requests(), 0);
        purge();
    }
}

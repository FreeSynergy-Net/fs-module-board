//! Waiting for the person "me": the module person creates it at its first start, so a missing one is mostly "not yet".
//!
//! Pattern: Retry with a deadline (bounded polling) over the `LocalOwner` Strategy; the one message when it does not come.

use std::time::{Duration, Instant};

use fs_interfaces::owner::{LocalOwner, OwnerProblem};
use fs_objects::PersonRef;

/// How long to wait between two questions to the module person.
pub const OWNER_RETRY_EVERY: Duration = Duration::from_secs(1);
/// How long to ask at most before the service gives up.
pub const OWNER_RETRY_FOR: Duration = Duration::from_secs(30);

/// Ask `owner` every `every` until it answers or `within` has passed (it is asked at least once, and once more at the end).
///
/// # Errors
/// The last problem of the source, when the time is over.
pub fn wait_for_owner(
    owner: &dyn LocalOwner,
    every: Duration,
    within: Duration,
) -> Result<PersonRef, OwnerProblem> {
    let end = Instant::now() + within;
    loop {
        match owner.owner() {
            Ok(me) => return Ok(me),
            Err(why) if Instant::now() >= end => return Err(why),
            Err(_) => std::thread::sleep(every.min(end.saturating_duration_since(Instant::now()))),
        }
    }
}

/// The one sentence for the person (and for the host that shows the cause) when no "me" came.
#[must_use]
pub fn no_me_message(last: &OwnerProblem) -> String {
    format!(
        "person service has no \"me\" yet: start the person module first, it creates the anchor at its first start ({last})"
    )
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Fails `fail` times, then answers.
    struct Late {
        asked: AtomicU32,
        fail: u32,
    }

    impl LocalOwner for Late {
        fn owner(&self) -> Result<PersonRef, OwnerProblem> {
            if self.asked.fetch_add(1, Ordering::SeqCst) < self.fail {
                Err(OwnerProblem::Unreachable {
                    reason: "not yet".into(),
                })
            } else {
                Ok(fs_objects::testing::owner())
            }
        }
    }

    const TICK: Duration = Duration::from_millis(5);

    #[test]
    fn a_me_that_appears_after_some_tries_is_found() {
        let source = Late {
            asked: AtomicU32::new(0),
            fail: 3,
        };
        let got = wait_for_owner(&source, TICK, Duration::from_secs(5));
        assert_eq!(got.unwrap(), fs_objects::testing::owner());
        assert_eq!(source.asked.load(Ordering::SeqCst), 4, "asked 3 + 1 times");
    }

    #[test]
    fn a_me_that_never_comes_ends_with_the_last_problem_after_the_time() {
        let source = Late {
            asked: AtomicU32::new(0),
            fail: u32::MAX,
        };
        let got = wait_for_owner(&source, TICK, Duration::from_millis(40));
        let Err(why) = got else {
            panic!("an owner came")
        };
        let text = no_me_message(&why);
        assert!(text.contains("no \"me\" yet"), "{text}");
        assert!(text.contains("start the person module first"), "{text}");
        assert!(source.asked.load(Ordering::SeqCst) > 2, "it asked again");
    }

    #[test]
    fn the_service_says_it_in_one_line_and_exits_1_when_no_me_comes() {
        let source = Late {
            asked: AtomicU32::new(0),
            fail: u32::MAX,
        };
        let mut err = Vec::new();
        let code = crate::serve_waiting(
            [
                "serve".into(),
                "--socket".into(),
                "/nonexistent/b.sock".into(),
            ],
            &source,
            &mut err,
            (TICK, Duration::from_millis(30)),
        );
        let text = String::from_utf8(err).unwrap();
        assert_eq!(code, 1, "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("start the person module first"), "{text}");
    }
}

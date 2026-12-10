//! The plan. Free users keep one design open; Pro lifts that. No payment is wired yet: the only way
//! to Pro is the test switch in Settings › General, and it exists only in a `paywall-test` build
//! (testers, never the store). Tests count as Pro so the other tests can open many designs.

use crate::SolveApp;

/// Designs a free user can have open at once.
pub const FREE_OPEN: usize = 1;

/// Whether the plan allows more than [`FREE_OPEN`] designs.
pub fn pro(app: &SolveApp) -> bool {
    if cfg!(test) {
        return true;
    }
    cfg!(feature = "paywall-test") && app.preferences.paywall_test_pro
}

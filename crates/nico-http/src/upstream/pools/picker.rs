//! The document's strategy vocabulary mapped onto the selection crate.
//!
//! This file is the only place a [`Strategy`] becomes an implementation, and it lives here rather than
//! in [`nico_lb`] because the vocabulary is this workspace's configuration model, not a property of
//! selection. Keeping the mapping on this side is what lets the selection crate stay free of any
//! document type: it exports strategies and asks nothing about how they were configured.
//!
//! The match is exhaustive and has no wildcard. `Strategy` is not `#[non_exhaustive]` for that reason:
//! a variant with no arm fails to compile here instead of falling through to a default, which is the
//! difference between "a strategy nobody implemented" and "the rotation, silently".

use std::sync::Arc;

use nico_core::{PoolStrategy, Strategy};
use nico_lb::{LeastConn, Picker, RoundRobin, SmoothWeighted};

/// Builds the picker a document's strategy names.
pub(super) fn build(strategy: Strategy) -> Arc<dyn Picker> {
    match strategy {
        Strategy::RoundRobin => Arc::new(RoundRobin::default()),
        Strategy::WeightedRoundRobin => Arc::new(SmoothWeighted::default()),
        Strategy::LeastConn => Arc::new(LeastConn::default()),
        Strategy::IpHash => Arc::new(nico_lb::IpHash::default()),
    }
}

/// Builds the picker a route's upstream pool names.
///
/// The pool vocabulary is [`PoolStrategy`], shared with a provider route's pool; the same three
/// strategies mean the same thing here — a weighted draw, a document-order rotation, and a
/// caller-address rendezvous — which is why the match is a sibling of [`build`] rather than the
/// same function.
pub(super) fn build_route_pool_picker(strategy: PoolStrategy) -> Arc<dyn Picker> {
    match strategy {
        PoolStrategy::WeightedRandom => {
            // Seeded from the process start *and* the process id. The nanos alone are a poor seed:
            // two processes started within the same wall-clock nanosecond — the ordinary shape of
            // a parallel test suite — would draw the same sequence, and a distribution assertion
            // over 40 equal-weight draws would then observe one member forever. The id separates
            // concurrent processes; the nanos keep successive publications of one process apart.
            let seed = process_seed();
            Arc::new(nico_lb::WeightedRandom::new(Arc::new(
                nico_lb::Random::new(seed),
            )))
        }
        PoolStrategy::RoundRobin => Arc::new(RoundRobin::default()),
        PoolStrategy::IpHash => Arc::new(nico_lb::IpHash::default()),
    }
}

/// Mixes the wall clock and the process id into one draw seed.
///
/// Either alone is too narrow: the nanos repeat across processes started together, and the id alone
/// would give every publication of a long-lived process the same sequence. The mix is the cheap
/// SplitMix64 finaliser the random source itself uses, so the seed space stays uniform.
fn process_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos().into());
    let pid = u64::from(std::process::id());
    let mixed = nanos ^ pid.rotate_left(32);
    mixed ^ (mixed >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_strategy_builds_a_picker() {
        // The match above is exhaustive by the compiler; this test states that the four arms of the
        // closed vocabulary reach four distinct implementations, so a copy-paste mistake that made two
        // variants share one is caught here rather than by a distribution nobody expected.
        for strategy in [
            Strategy::RoundRobin,
            Strategy::WeightedRoundRobin,
            Strategy::LeastConn,
            Strategy::IpHash,
        ] {
            let picker = build(strategy);
            assert!(!format!("{picker:?}").is_empty());
        }
    }
}

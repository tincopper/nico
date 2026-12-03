//! The route pools: the providers or upstreams one route distributes across, their shares and
//! their sticky facts. Split from `route.rs` on the file budget.

use std::sync::Arc;

use serde::Deserialize;

/// How a pool chooses the member one attempt is sent to.
///
/// The set is closed and deliberately separate from `Strategy` (the per-upstream vocabulary):
/// the traffic layer chooses between addresses, while a pool chooses between services. The
/// strategies a pool of either kind may name mean the same thing on both sides — a proportional
/// draw, a document-order rotation, and a caller-address rendezvous — which is why there is one
/// enum and not two.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolStrategy {
    /// Draw a member in proportion to its weight.
    ///
    /// The default: it is the only distribution that does not drift when the member set changes, and
    /// it needs no state about the caller.
    #[default]
    WeightedRandom,
    /// The members in document order, one attempt each.
    RoundRobin,
    /// Rendezvous-hash the caller's full address onto a member, so the same caller keeps meeting the
    /// same member across requests — the sticky form of a canary.
    ///
    /// A caller with no address (a session a test built, a Unix socket peer) is spread by rotation
    /// instead: inventing a key would pile every such caller onto one member. The fallback is the
    /// rule's own, not the pool's.
    IpHash,
}

/// One member of a provider pool: a declared provider, and its share of the traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolMember {
    pub(super) name: String,
    pub(super) weight: u16,
}

impl PoolMember {
    /// Builds a member from values the parser has already defaulted.
    pub(crate) fn new(name: String, weight: u16) -> Self {
        Self { name, weight }
    }

    /// Returns the name of the [`Provider`](crate::config::Provider) this member serves from.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns this member's share of the traffic, in `0..=1000`.
    ///
    /// Zero means **not a distribution candidate**: the member is only used when a fallback chain
    /// names it explicitly. That is the opposite of the traffic layer, where zero is refused, and the
    /// difference comes from the domain: a provider pool has a fallback concept and an address list
    /// with weights does not.
    #[must_use]
    pub const fn weight(&self) -> u16 {
        self.weight
    }
}

/// The providers one route may send an attempt to, and how it chooses among them.
///
/// A pool replaces the route's single `provider` target. The members are declared providers, resolved
/// while the document is validated, so "a member nobody declared" is a publication error rather than
/// a request-time refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    pub(super) members: Vec<PoolMember>,
    pub(super) strategy: PoolStrategy,
    /// 会话粘性开关（缺省 false）：命中绑定的请求直选上次服务它的成员。
    pub(super) sticky: bool,
    /// 粘性 TTL 覆盖（毫秒）；`None` = 全局缺省 600s。
    pub(super) sticky_ttl_ms: Option<u32>,
    /// 显式会话标识头（缺省无）：请求携带该头时，其值是粘性键的最高优先来源。
    pub(super) sticky_header: Option<Arc<str>>,
}

impl Pool {
    /// Returns whether the pool sticks a request to its last-serving member.
    #[must_use]
    pub const fn sticky(&self) -> bool {
        self.sticky
    }

    /// Returns the TTL override, when the document wrote one.
    #[must_use]
    pub const fn sticky_ttl_ms(&self) -> Option<u32> {
        self.sticky_ttl_ms
    }

    /// Returns the explicit session header the pool keys on, when the document declared one.
    #[must_use]
    pub fn sticky_header(&self) -> Option<&str> {
        self.sticky_header.as_deref()
    }

    /// Builds a pool from values the parser has already validated.
    pub(crate) fn new(
        members: Vec<PoolMember>,
        strategy: PoolStrategy,
        sticky: bool,
        sticky_ttl_ms: Option<u32>,
        sticky_header: Option<Arc<str>>,
    ) -> Self {
        Self {
            members,
            strategy,
            sticky,
            sticky_ttl_ms,
            sticky_header,
        }
    }

    /// Returns the members, in document order.
    #[must_use]
    pub fn members(&self) -> &[PoolMember] {
        &self.members
    }

    /// Returns how the pool chooses a member for one attempt.
    #[must_use]
    pub const fn strategy(&self) -> PoolStrategy {
        self.strategy
    }
}

/// One member of an upstream pool: a declared upstream, and its share of the traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamPoolMember {
    pub(super) upstream: String,
    pub(super) weight: u16,
}

impl UpstreamPoolMember {
    /// Builds a member from values the parser has already validated.
    pub(crate) fn new(upstream: String, weight: u16) -> Self {
        Self { upstream, weight }
    }

    /// Returns the name of the [`Upstream`](crate::config::Upstream) this member forwards to.
    #[must_use]
    pub fn upstream(&self) -> &str {
        &self.upstream
    }

    /// Returns this member's share of the traffic, in `1..=1000`.
    ///
    /// Zero is refused by validation, and the reason is the domain: a provider pool has a fallback
    /// chain a zero-weight member can still ride, while an upstream route has one attempt — a zero
    /// here would be a member that can never serve, not a fallback.
    #[must_use]
    pub const fn weight(&self) -> u16 {
        self.weight
    }
}

/// The upstreams one traffic route may send a request to, and how it chooses among them.
///
/// A pool replaces the route's single `upstream` target. The members are declared upstreams, resolved
/// while the document is validated, so "a member nobody declared" is a publication error rather than
/// a request-time refusal. The route's target stays the pool's first member, so every rule that
/// already reads a route's target keeps its meaning for a pooled route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamPool {
    pub(super) members: Vec<UpstreamPoolMember>,
    pub(super) strategy: PoolStrategy,
    /// 会话粘性开关（缺省 false）：命中绑定的请求直选上次服务它的成员。
    pub(super) sticky: bool,
    /// 粘性 TTL 覆盖（毫秒）；`None` = 全局缺省 600s。
    pub(super) sticky_ttl_ms: Option<u32>,
    /// 显式会话标识头（缺省无）：请求携带该头时，其值是粘性键的最高优先来源。
    pub(super) sticky_header: Option<Arc<str>>,
}

impl UpstreamPool {
    /// Returns whether the pool sticks a request to its last-serving member.
    #[must_use]
    pub const fn sticky(&self) -> bool {
        self.sticky
    }

    /// Returns the TTL override, when the document wrote one.
    #[must_use]
    pub const fn sticky_ttl_ms(&self) -> Option<u32> {
        self.sticky_ttl_ms
    }

    /// Returns the explicit session header the pool keys on, when the document declared one.
    #[must_use]
    pub fn sticky_header(&self) -> Option<&str> {
        self.sticky_header.as_deref()
    }

    /// Builds a pool from values the parser has already validated.
    pub(crate) fn new(
        members: Vec<UpstreamPoolMember>,
        strategy: PoolStrategy,
        sticky: bool,
        sticky_ttl_ms: Option<u32>,
        sticky_header: Option<Arc<str>>,
    ) -> Self {
        Self {
            members,
            strategy,
            sticky,
            sticky_ttl_ms,
            sticky_header,
        }
    }

    /// Returns the members, in document order.
    #[must_use]
    pub fn members(&self) -> &[UpstreamPoolMember] {
        &self.members
    }

    /// Returns how the pool chooses the upstream one request is sent to.
    #[must_use]
    pub const fn strategy(&self) -> PoolStrategy {
        self.strategy
    }
}

//! Sticky-pool facts a route pool declares: the TTL override and the explicit session header.
//!
//! Split from `semantic.rs` on the file budget; the checks name their fields exactly as the rest
//! of validation does.

use super::{DocumentError, Route, invalid};

const MAX_STICKY_TTL_MS: u32 = 86_400_000;

/// Checks a route pool's sticky TTL override, when the document wrote one.
fn validate_sticky_ttl(route: &Route) -> Result<(), DocumentError> {
    if let Some(pool) = route.upstream_pool()
        && let Some(ttl) = pool.sticky_ttl_ms()
        && !(1..=MAX_STICKY_TTL_MS).contains(&ttl)
    {
        return Err(DocumentError::LimitOutOfRange {
            field: "routes[].upstream_sticky_ttl_ms",
            value: u64::from(ttl),
        });
    }
    if let Some(pool) = route.pool()
        && let Some(ttl) = pool.sticky_ttl_ms()
        && !(1..=MAX_STICKY_TTL_MS).contains(&ttl)
    {
        return Err(DocumentError::LimitOutOfRange {
            field: "routes[].providers_sticky_ttl_ms",
            value: u64::from(ttl),
        });
    }
    Ok(())
}

/// Checks a route pool's explicit sticky header, when the document wrote one.
///
/// The header is the sticky key's highest-priority source, so a pool that does not stick has no
/// key for it to feed — a header there is configuration that can never act. The name must be a
/// valid HTTP header token: the data plane reads it from every request, and a name the wire
/// cannot carry would make every request key on the fallback source instead.
fn validate_sticky_header(route: &Route) -> Result<(), DocumentError> {
    for (field, pool) in [
        (
            "routes[].upstream_sticky_header",
            route
                .upstream_pool()
                .map(|p| (p.sticky(), p.sticky_header())),
        ),
        (
            "routes[].providers_sticky_header",
            route.pool().map(|p| (p.sticky(), p.sticky_header())),
        ),
    ] {
        if let Some((sticky, header)) = pool
            && let Some(name) = header
        {
            if !sticky {
                return Err(invalid(
                    field,
                    "requires the pool to be sticky: a header feeds the sticky key, and a                      non-sticky pool has none",
                ));
            }
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(invalid(
                    field,
                    "must be a valid HTTP header name (letters, digits, `-`, `_`)",
                ));
            }
        }
    }
    Ok(())
}

/// Validates both sticky facts of one route's pools, in field order.
pub(super) fn validate(route: &Route) -> Result<(), DocumentError> {
    validate_sticky_ttl(route)?;
    validate_sticky_header(route)?;
    Ok(())
}

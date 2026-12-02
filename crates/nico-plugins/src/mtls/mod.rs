//! The `mtls` kind: see [`plugin`] for the request-side semantics and [`factory`] for the
//! publication-side build.

pub(crate) mod config;
pub(crate) mod factory;
pub(crate) mod plugin;

#[cfg(test)]
mod tests;

pub(crate) use factory::MtlsFactory;
pub(crate) use plugin::{MtlsPlugin, check_fingerprint, compile_fingerprints};

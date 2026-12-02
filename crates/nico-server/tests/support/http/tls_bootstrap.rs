//! The bootstrap shapes that give a listener a TLS identity.
//!
//! A listener's identity is a block on the listener, not a section-level knob, so the shapes here
//! differ only in what the `http` and `metrics` sections say: one TLS entry, one plaintext entry
//! next to one TLS entry, or a TLS-terminating self-reporting listener beside a plaintext data
//! plane. All of them name the fixture CA as the **upstream** trust root, so `serve_with`'s startup
//! probe never depends on the host's certificate store — while a `tls` block is the identity this
//! process *presents*, which is the opposite direction and a separate field.
//!
//! `h2c` is an argument of the dual shape rather than a constant: the section-level flag applies to
//! the plaintext entries, and combining it with a TLS entry is exactly what the previous schema
//! refused. Writing the flag here is therefore also how a scenario states that the refusal is gone.

use std::path::Path;

use nico_server::BootstrapConfig;

use super::{fixture_ca, write_and_load};

/// Writes a bootstrap whose only `http.listeners[]` entry terminates TLS.
pub(crate) fn write_bootstrap_tls(
    directory: &Path,
    port: u16,
    cert_file: &Path,
    key_file: &Path,
) -> BootstrapConfig {
    let listeners = format!("  listeners:\n{}", tls_entry(port, cert_file, key_file));
    write_and_load(directory, &render(directory, &listeners, ""))
}

/// Writes a bootstrap with one plaintext listener and one TLS listener, in that order.
///
/// The plaintext entry is first on purpose: the harness talks to the first listener a section names,
/// so `server.address()` stays the plaintext port. The TLS port is never discovered — Pingora does
/// not report the port it bound — it is the port the scenario picked before writing the file.
pub(crate) fn write_bootstrap_dual(
    directory: &Path,
    plain_port: u16,
    tls_port: u16,
    cert_file: &Path,
    key_file: &Path,
    h2c: bool,
) -> BootstrapConfig {
    let listeners = format!(
        "  h2c: {h2c}\n  listeners:\n    - listen: 127.0.0.1:{plain_port}\n{}",
        tls_entry(tls_port, cert_file, key_file)
    );
    write_and_load(directory, &render(directory, &listeners, ""))
}

/// Writes a bootstrap whose data plane is one plaintext listener and whose `metrics` section
/// terminates TLS on `metrics_port` with the same fixture identity.
///
/// The data plane stays plaintext on purpose: the scenario is about the self-reporting surface's
/// transport, and a second TLS listener would make a failure ambiguous between the two.
pub(crate) fn write_bootstrap_metrics_tls(
    directory: &Path,
    port: u16,
    metrics_port: u16,
    cert_file: &Path,
    key_file: &Path,
) -> BootstrapConfig {
    let listeners = format!("  listeners:\n    - listen: 127.0.0.1:{port}\n");
    let metrics = format!(
        "metrics:
  listen: 127.0.0.1:{metrics_port}
  tls:
    cert_file: \"{cert}\"
    key_file: \"{key}\"
",
        cert = cert_file.display(),
        key = key_file.display(),
    );
    write_and_load(directory, &render(directory, &listeners, &metrics))
}

/// Renders the whole file, with `listeners` as the body of the `http` section and `metrics` as the
/// self-reporting section (empty when the fixture does not enable the surface).
///
/// One renderer for every shape: the preamble — a local source, a zero debounce, one worker thread,
/// a short drain and the fixture CA — is a fact of the harness, not something a TLS scenario varies.
fn render(directory: &Path, listeners: &str, metrics: &str) -> String {
    format!(
        "\
config_source:
  type: local
  path: {document}
  max_bytes: 1048576
  watch: notify
  debounce_ms: 0
  max_wait_ms: 0
  cache_dir: {cache}
  allow_bootstrap_cache: false
runtime:
  threads: 1
  grace_period_ms: 1
  graceful_shutdown_ms: 1000
proxy:
  tls:
    ca_file: \"{ca}\"
http:
{listeners}{metrics}",
        document = directory.join("resources.yaml").display(),
        cache = directory.join("cache").display(),
        ca = fixture_ca().display(),
    )
}

/// Renders one `http.listeners[]` entry that presents `cert_file` and `key_file` on `port`.
fn tls_entry(port: u16, cert_file: &Path, key_file: &Path) -> String {
    format!(
        "    - listen: 127.0.0.1:{port}
      tls:
        cert_file: \"{cert}\"
        key_file: \"{key}\"
",
        cert = cert_file.display(),
        key = key_file.display(),
    )
}

/// Writes a bootstrap whose one TLS listener watches its identity files: a file swap swaps the
/// certificate for future handshakes without restarting the process.
pub(crate) fn write_bootstrap_tls_reload(
    directory: &Path,
    port: u16,
    cert_file: &Path,
    key_file: &Path,
) -> BootstrapConfig {
    let listeners = format!(
        "  listeners:\n{}\n        reload: true\n",
        tls_entry(port, cert_file, key_file).trim_end_matches('\n')
    );
    write_and_load(directory, &render(directory, &listeners, ""))
}

/// Writes a bootstrap whose one TLS listener serves a default identity plus SNI overrides.
///
/// Each `(host, cert, key)` triple renders one `sni` entry; the default pair is the identity
/// handshakes with an unmatched name are answered with. The hosts are written as the scenario
/// states them, so a lowercase assertion in a test is a fact of the resolver, not of this writer.
pub(crate) fn write_bootstrap_tls_sni(
    directory: &Path,
    port: u16,
    cert_file: &Path,
    key_file: &Path,
    overrides: &[(&str, &Path, &Path)],
) -> BootstrapConfig {
    let mut block = tls_entry(port, cert_file, key_file);
    if !overrides.is_empty() {
        block.push_str("        sni:\n");
        for (host, cert, key) in overrides {
            block.push_str(&format!(
                "          - host: \"{host}\"
            cert_file: \"{cert}\"
            key_file: \"{key}\"
",
                cert = cert.display(),
                key = key.display(),
            ));
        }
    }
    let listeners = format!("  listeners:\n{block}");
    write_and_load(directory, &render(directory, &listeners, ""))
}

/// Writes a bootstrap whose one TLS listener requires client certificates chaining to `ca_file`.
///
/// The client CA is written as the scenario names it: the file exists before this call, and its
/// bytes were validated when the bootstrap loaded — so a test that passes here fails only at the
/// handshake, which is the fact the mTLS scenarios assert on.
pub(crate) fn write_bootstrap_tls_mtls(
    directory: &Path,
    port: u16,
    cert_file: &Path,
    key_file: &Path,
    client_ca_file: &Path,
) -> BootstrapConfig {
    write_bootstrap_tls_mtls_with_crl(directory, port, cert_file, key_file, client_ca_file, None)
}

/// The mutual-TLS bootstrap with an optional client revocation list: `Some` makes the listener
/// refuse any certificate the CRL names, the same handshake-layer refusal the chain check produces.
pub(crate) fn write_bootstrap_tls_mtls_with_crl(
    directory: &Path,
    port: u16,
    cert_file: &Path,
    key_file: &Path,
    client_ca_file: &Path,
    client_crl_file: Option<&Path>,
) -> BootstrapConfig {
    let mut block = tls_entry(port, cert_file, key_file);
    block.push_str(&format!(
        "        client_ca_file: {}\n",
        client_ca_file.display()
    ));
    if let Some(crl) = client_crl_file {
        block.push_str(&format!("        client_crl_file: {}\n", crl.display()));
    }
    let listeners = format!("  listeners:\n{block}");
    write_and_load(directory, &render(directory, &listeners, ""))
}

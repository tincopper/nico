//! The inbound TLS certificate-reload loop: one tick, one re-read per watched identity.
//!
//! The service owns the cadence; [`nico_http::CertReloader`] owns the semantics. Every tick
//! re-reads each watched identity's files: unchanged bytes are silent, a new valid pair is swapped
//! into the listener's resolver for every future handshake, and a read or validation failure keeps
//! the previous identity serving while a `warn` names the field at fault. The next tick retries —
//! an operator who wrote a half-finished identity only has to finish writing it.
//!
//! The process's cancellation token is the only stop signal, exactly like the other background
//! services: the loop ends before the drain windows start.

use std::time::Duration;

use nico_http::{CertReloader, ReloadOutcome};
use tokio_util::sync::CancellationToken;

/// How often the watched identities are re-read. Certificate writes are atomic renames at a very
/// low rate; one second bounds the swap latency without making the loop a poller of anything hot.
const TICK: Duration = Duration::from_secs(1);

/// The certificate-reload service: one instance per process.
pub(crate) struct CertReloadService {
    /// The identities being watched, paired with the listener names logs and metrics carry.
    reloaders: Vec<(String, CertReloader)>,
    /// The process's one stop signal.
    shutdown: CancellationToken,
}

impl CertReloadService {
    /// Builds the service over the watched identities and the process's stop signal.
    pub(crate) fn new(reloaders: Vec<(String, CertReloader)>, shutdown: CancellationToken) -> Self {
        Self {
            reloaders,
            shutdown,
        }
    }
}

impl CertReloadService {
    /// Runs until shutdown: tick, one reload pass per identity, repeat.
    async fn run_impl(&self) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                biased;
                () = self.shutdown.cancelled() => {
                    tracing::debug!("inbound TLS certificate reload stopping");
                    return;
                }
                _ = tick.tick() => {}
            }
            for (listener, reloader) in &self.reloaders {
                match reloader.reload() {
                    Ok(ReloadOutcome::NoChange) => {}
                    Ok(ReloadOutcome::Swapped) => {
                        metrics::counter!(
                            "gateway_tls_cert_reload_total",
                            "listener" => listener.clone(),
                            "result" => "swapped",
                        )
                        .increment(1);
                        tracing::info!(
                            listener = %listener,
                            cert_file = %reloader.identity().cert_file().display(),
                            key_file = %reloader.identity().key_file().display(),
                            "the inbound TLS identity was swapped for future handshakes"
                        );
                    }
                    Err(failure) => {
                        metrics::counter!(
                            "gateway_tls_cert_reload_total",
                            "listener" => listener.clone(),
                            "result" => "kept",
                        )
                        .increment(1);
                        tracing::warn!(
                            listener = %listener,
                            reload.field = failure.field,
                            reload.cause = %failure,
                            "the inbound TLS identity could not be reloaded; the previous \
                             identity keeps serving"
                        );
                    }
                }
            }
        }
    }
}

#[async_trait::async_trait]
impl pingora::services::background::BackgroundService for CertReloadService {
    /// The loop Pingora drives; the process's token is the stop signal, the watch is ignored —
    /// the same decision every other background service makes.
    async fn start(&self, _shutdown: pingora::server::ShutdownWatch) {
        self.run_impl().await;
    }
}

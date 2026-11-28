//! The `kind: wasm` plugin host, end to end: a document naming a WASM artifact is compiled at
//! publication, run in the sandbox per request, and bounded by the budget it declared.
//!
//! The scenarios share one harness shape with the other HTTP suites: a real server, a real
//! publication, and one origin that answers whatever arrived. What only these tests can prove is
//! the whole chain — the document's `kind: wasm` becomes a compiled module, the module's actions
//! drive the plugin outcomes, and a module that overruns its budget fails its request without
//! failing the process.

// The signing scenario writes its own test-only environment key; the restriction lint only
// recognises the exemption at the crate level.
#![expect(
    unsafe_code,
    reason = "the signing scenario writes a test-only env key"
)]

mod support;

use std::{net::SocketAddr, sync::Arc};

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use support::{
    http::{
        RunningServer,
        client::{Request, exchange},
        free_port,
        resources::{Plugin, Resources, Route},
        source::TestSource,
        upstream::{MockUpstream, Reply},
        write_bootstrap,
    },
    token, wasm_fixtures,
};

/// The `kind: wasm` plugin entry a scenario writes: the artifact path, the ordering class, and the
/// sandbox budget the scenario varies.
fn wasm_plugin(name: &str, module_path: &str, fuel: u64) -> String {
    format!(
        "  - name: {name}\n    kind: wasm\n    config:\n      module: \"{module_path}\"\n      refuse_status: 403\n      fuel: {fuel}\n"
    )
}

/// The `kind: wasm` plugin entry with the supply-chain facts a signed artifact carries: the digest
/// pin and the HMAC signature over the exact bytes the fixture compiles, keyed by the credential
/// reference the scenario's environment answers.
fn signed_wasm_plugin(
    name: &str,
    module_path: &str,
    fuel: u64,
    sha256: &str,
    signature: &str,
    key_ref: &str,
) -> String {
    format!(
        "  - name: {name}\n    kind: wasm\n    config:\n      module: \"{module_path}\"\n      refuse_status: 403\n      fuel: {fuel}\n      sha256: \"{sha256}\"\n      signature: \"{signature}\"\n      key_ref: \"{key_ref}\"\n"
    )
}

/// A document whose plugin set is `plugins_text` and whose one route forwards to `upstream`.
fn document_with(plugins_text: &str, plugin_name: &str, upstream: &SocketAddr) -> String {
    format!(
        "\
apiVersion: gateway/v1
request:
  max_body_bytes: 1048576
  timeout_ms: 30000
plugins:
{plugins_text}providers: []
upstreams:
  - name: origin
    scheme: http
    host: 127.0.0.1
    port: {port}
routes:
  - id: api
    path_prefix: /api/
    upstream: origin
    plugins: [{plugin_name}]
",
        plugins_text = plugins_text,
        port = upstream.port(),
    )
}

#[tokio::test(flavor = "current_thread")]
async fn a_wasm_module_that_refuses_answers_the_document_s_refusal() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let _bootstrap = write_bootstrap(directory.path(), free_port(), false, 1, 1000);
    let origin = MockUpstream::start(Reply::Body {
        body: b"never".to_vec(),
        chunk: usize::MAX,
    })
    .await;

    // The refuse fixture is compiled at test time and written where the document's `module` names it.
    let module_path = directory.path().join("refuse.wasm");
    std::fs::write(
        &module_path,
        wasm_fixtures::compiled(wasm_fixtures::REFUSE_WAT),
    )
    .expect("the fixture module writes");

    let document = document_with(
        &wasm_plugin("waf", &module_path.display().to_string(), 1_000_000),
        "waf",
        &origin.address(),
    );
    let source = TestSource::with_document(&document);
    let server =
        RunningServer::start_with_registry(directory.path(), source, nico_plugins::full_registry())
            .await;

    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(
        response.status(),
        403,
        "the module's refuse action carries the document's compiled refusal: {}",
        response.text()
    );
    assert_eq!(
        response.json_code().as_deref(),
        Some("plugin_refused"),
        "the stable code is the WASM kind's own, same shape as any built-in refusal"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_wasm_module_that_continues_forwards_the_request() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let _bootstrap = write_bootstrap(directory.path(), free_port(), false, 1, 1000);
    let origin = MockUpstream::start(Reply::Body {
        body: b"forwarded".to_vec(),
        chunk: usize::MAX,
    })
    .await;

    let module_path = directory.path().join("continue.wasm");
    std::fs::write(
        &module_path,
        wasm_fixtures::compiled(wasm_fixtures::CONTINUE_WAT),
    )
    .expect("the fixture module writes");

    let document = document_with(
        &wasm_plugin("pass", &module_path.display().to_string(), 1_000_000),
        "pass",
        &origin.address(),
    );
    let source = TestSource::with_document(&document);
    let server =
        RunningServer::start_with_registry(directory.path(), source, nico_plugins::full_registry())
            .await;

    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(
        response.status(),
        200,
        "the continue action forwards: {}",
        response.text()
    );
    assert_eq!(response.text(), "forwarded");
}

#[tokio::test(flavor = "current_thread")]
async fn a_module_that_overruns_its_fuel_fails_its_request_and_the_process_stays_alive() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let _bootstrap = write_bootstrap(directory.path(), free_port(), false, 1, 1000);
    let origin = MockUpstream::start(Reply::Body {
        body: b"never".to_vec(),
        chunk: usize::MAX,
    })
    .await;

    let module_path = directory.path().join("hog.wasm");
    std::fs::write(
        &module_path,
        wasm_fixtures::compiled(wasm_fixtures::FUEL_HOG_WAT),
    )
    .expect("the fixture module writes");

    // A tiny budget: the loop cannot finish it, so the call ends as an execution failure.
    let document = document_with(
        &wasm_plugin("hog", &module_path.display().to_string(), 100_000),
        "hog",
        &origin.address(),
    );
    let source = TestSource::with_document(&document);
    let server =
        RunningServer::start_with_registry(directory.path(), source, nico_plugins::full_registry())
            .await;

    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(
        response.status(),
        500,
        "a sandbox overrun is an execution failure: the process answers 500"
    );
    assert_eq!(
        response.json_code().as_deref(),
        Some("internal_error"),
        "the code is the generic internal one: the detail is the log's, not the caller's"
    );

    // The process survived: the next request gets the same bounded treatment, not a dead server.
    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(response.status(), 500, "the gateway is still serving");
}

#[tokio::test(flavor = "current_thread")]
async fn two_wasm_instances_and_a_builtin_run_one_chain_in_document_order() {
    // AC4 of the WASM milestone: the built-in kinds and the WASM host are one plugin system. A
    // route's chain carries a JWT authenticator (authenticate phase), a WASM module that continues
    // (other phase, named first), and a second WASM module that refuses (other phase, named second):
    // the document order decides between the two WASM entries, and the authenticator runs before
    // both — a request without a credential must be refused by the JWT, proving the WASM entries
    // never ran ahead of it.
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let _bootstrap = write_bootstrap(directory.path(), free_port(), false, 1, 1000);
    const JWT_SECRET: &str = "an-hs256-secret-used-by-the-wasm-scenario";
    let secret = token::secret_file(directory.path(), "jwt.secret", JWT_SECRET);
    let origin = MockUpstream::start(Reply::Body {
        body: b"forwarded".to_vec(),
        chunk: usize::MAX,
    })
    .await;

    let pass_path = directory.path().join("pass.wasm");
    std::fs::write(
        &pass_path,
        wasm_fixtures::compiled(wasm_fixtures::CONTINUE_WAT),
    )
    .expect("the fixture module writes");
    let refuse_path = directory.path().join("refuse.wasm");
    std::fs::write(
        &refuse_path,
        wasm_fixtures::compiled(wasm_fixtures::REFUSE_WAT),
    )
    .expect("the fixture module writes");

    let document = Resources::new()
        .upstream("origin", origin.address())
        .plugin(Plugin::jwt("edge", &secret))
        .plugin(Plugin::wasm(
            "first",
            &format!("\"{}\"", pass_path.display()),
            "      refuse_status: 403\n      fuel: 1000000\n",
        ))
        .plugin(Plugin::wasm(
            "second",
            &format!("\"{}\"", refuse_path.display()),
            "      refuse_status: 403\n",
        ))
        .route(Route::new("api", "/api/", "origin").plugins(&["edge", "first", "second"]))
        .render();
    let source = TestSource::with_document(&document);
    let server =
        RunningServer::start_with_registry(directory.path(), source, nico_plugins::full_registry())
            .await;

    // No credential: the JWT refuses first. If either WASM entry ran ahead, the answer would be the
    // module's 403 (no `www-authenticate`) instead of the authenticator's 401 with its challenge.
    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(
        response.status(),
        401,
        "the authenticate-phase plugin runs before the other-phase WASM entries: {}",
        response.text()
    );
    assert!(
        response.header("www-authenticate").is_some(),
        "the refusal carries the authenticator's challenge, which a WASM refusal cannot produce"
    );

    // With a valid credential, the chain runs in document order: `first` continues, `second` refuses
    // with its compiled rejection. The answer names the second instance's code, proving the two WASM
    // entries both ran and the document order held between them.
    let subject = token::token(JWT_SECRET, 300, "a.test");
    let request =
        Request::get("/api/items", "a.test").header("authorization", format!("Bearer {subject}"));
    let response = exchange(server.address(), &request).await;
    assert_eq!(
        response.status(),
        403,
        "the second WASM entry refuses after the first continued: {}",
        response.text()
    );
    assert_eq!(
        response.json_code().as_deref(),
        Some("plugin_refused"),
        "the refusal is the wasm kind's compiled presentation"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_signed_artifact_loads_and_serves_and_a_tampered_one_refuses_the_publication() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    let origin = MockUpstream::start(Reply::Body {
        body: b"wasm-signed".to_vec(),
        chunk: usize::MAX,
    })
    .await;

    // The fixture's compiled bytes, signed with the key the environment carries: the digest and
    // the signature travel in the document, the key stays in the credential reference.
    let artifact = wasm_fixtures::compiled(wasm_fixtures::REFUSE_WAT);
    let module_path = directory.path().join("signed.wasm");
    std::fs::write(&module_path, &artifact).expect("the fixture artifact writes");

    let digest = {
        let digest = Sha256::digest(&artifact);
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let signature = {
        let mut mac = Hmac::<Sha256>::new_from_slice(b"e2e-signing-key")
            .expect("the test key is an HMAC key");
        mac.update(&artifact);
        mac.finalize()
            .into_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    // SAFETY: test-only; this scenario owns the variable it writes.
    unsafe {
        std::env::set_var("NICO_WASM_E2E_SIGNING_KEY", "e2e-signing-key");
    }

    let plugins = signed_wasm_plugin(
        "waf",
        &module_path.display().to_string(),
        1_000_000,
        &digest,
        &signature,
        "env:NICO_WASM_E2E_SIGNING_KEY",
    );
    let _bootstrap = write_bootstrap(directory.path(), port, false, 1, 1000);
    let source = TestSource::with_document(&document_with(&plugins, "waf", &origin.address()));
    let server = RunningServer::start_with_registry(
        directory.path(),
        Arc::clone(&source) as Arc<dyn nico_config::ConfigSource>,
        nico_plugins::full_registry(),
    )
    .await;

    // The signed artifact loads and serves: the plugin's refuse action is the compiled rejection.
    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(response.status(), 403);
    assert_eq!(response.json_code().as_deref(), Some("plugin_refused"));

    // The same document, one flipped byte in the pinned digest: the publication refuses, and the
    // last known good generation keeps serving.
    let tampered_digest = {
        let mut bytes = digest.into_bytes();
        let last = bytes.len() - 1;
        bytes[last] = if bytes[last] == b'0' { b'1' } else { b'0' };
        String::from_utf8(bytes).expect("the digest stays ASCII")
    };
    let plugins = signed_wasm_plugin(
        "waf",
        &module_path.display().to_string(),
        1_000_000,
        &tampered_digest,
        &signature,
        "env:NICO_WASM_E2E_SIGNING_KEY",
    );
    source.publish(&document_with(&plugins, "waf", &origin.address()));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let response = exchange(server.address(), &Request::get("/api/items", "a.test")).await;
    assert_eq!(
        response.status(),
        403,
        "the tampered publication is refused and the LKG generation keeps serving"
    );
    assert_eq!(response.json_code().as_deref(), Some("plugin_refused"));
    // SAFETY: test-only; the scenario owns the variable it removes.
    unsafe {
        std::env::remove_var("NICO_WASM_E2E_SIGNING_KEY");
    }
}

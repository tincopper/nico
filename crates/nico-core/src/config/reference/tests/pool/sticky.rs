//! The sticky flags: reading them from the document and the default.

use super::*;

#[test]
fn an_upstream_pool_sticky_flag_is_read_from_the_document() {
    let rendered = r#"apiVersion: gateway/v1
request:
  timeout_ms: 30000
  max_body_bytes: 1024
plugins: []
providers: []
upstreams:
  - name: backend
    scheme: http
    host: 127.0.0.1
    port: 8080
routes:
  - id: api
    path_prefix: /api/
    upstreams:
      - upstream: backend
    upstream_sticky: true
    upstream_sticky_ttl_ms: 600000
"#;
    let document =
        Document::parse(rendered.as_bytes(), ParseLimits::new(4096)).expect("the fixture parses");
    let route = document.routes().first().expect("one route");
    let pool = route.upstream_pool().expect("the pool is present");
    assert!(pool.sticky(), "the sticky flag reaches the pool");
    assert_eq!(pool.sticky_ttl_ms(), Some(600_000));
}

#[test]
fn a_provider_pool_sticky_flag_defaults_to_false() {
    let rendered = r#"apiVersion: gateway/v1
request:
  timeout_ms: 30000
  max_body_bytes: 1024
plugins: []
providers:
  - name: openai-primary
    kind: openai
    base_url: https://api.openai.com
    credential_ref: env:KEY
upstreams: []
routes:
  - id: api
    path_prefix: /api/
    protocol: openai.chat
    providers:
      - name: openai-primary
"#;
    let document =
        Document::parse(rendered.as_bytes(), ParseLimits::new(4096)).expect("the fixture parses");
    let pool = document
        .routes()
        .first()
        .expect("one route")
        .pool()
        .expect("the pool is present");
    assert!(
        !pool.sticky(),
        "omitted sticky keeps the standing behaviour"
    );
    assert_eq!(pool.sticky_ttl_ms(), None);
}

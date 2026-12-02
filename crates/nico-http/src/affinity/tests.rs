//! The standing table: bind, hit, expire, and the LRU bound.

use std::time::{Duration, SystemTime};

use super::{AffinityKey, AffinityTable, BoundMember, InProcessAffinityTable, sticky_key};
use crate::context::HttpContext;

fn key(seed: u8) -> AffinityKey {
    let mut k = [0u8; 32];
    k[0] = seed;
    k
}

fn member(name: &str) -> BoundMember {
    BoundMember {
        name: name.into(),
        address: "127.0.0.1".into(),
        port: 8080,
    }
}

#[tokio::test]
async fn a_bind_is_visible_to_the_next_lookup() {
    let table = InProcessAffinityTable::standing();
    AffinityTable::bind(&table, &key(1), &member("a"), SystemTime::now())
        .await
        .expect("the bind lands");
    let bound = AffinityTable::lookup(&table, &key(1))
        .await
        .expect("the table answers");
    assert_eq!(bound, Some(member("a")));
}

#[test]
fn an_unbound_key_looks_up_as_none() {
    // The contract is async; a blocking wrapper keeps this cheap assertion in the same file.
    let table = InProcessAffinityTable::standing();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("the test runtime starts");
    let bound = runtime.block_on(AffinityTable::lookup(&table, &key(2)));
    assert_eq!(bound.expect("the table answers"), None);
}

#[tokio::test]
async fn an_expired_binding_is_absent_and_the_slot_is_reused() {
    let table = InProcessAffinityTable::new(16, Duration::from_secs(1));
    AffinityTable::bind(&table, &key(1), &member("a"), SystemTime::now())
        .await
        .expect("the bind lands");
    let bound = AffinityTable::lookup(&table, &key(1)).await.expect("ok");
    assert_eq!(bound, Some(member("a")));

    // Past the TTL the binding is gone, and a fresh bind takes its place.
    std::thread::sleep(Duration::from_millis(1100));
    let bound = AffinityTable::lookup(&table, &key(1)).await.expect("ok");
    assert_eq!(bound, None, "the binding expired");

    AffinityTable::bind(&table, &key(1), &member("b"), SystemTime::now())
        .await
        .expect("the fresh bind lands");
    let bound = AffinityTable::lookup(&table, &key(1)).await.expect("ok");
    assert_eq!(bound, Some(member("b")));
}

#[tokio::test]
async fn a_second_bind_while_the_first_is_live_is_kept_out() {
    let table = InProcessAffinityTable::standing();
    AffinityTable::bind(&table, &key(1), &member("a"), SystemTime::now())
        .await
        .expect("the first bind lands");
    AffinityTable::bind(&table, &key(1), &member("b"), SystemTime::now())
        .await
        .expect("the second bind is answered, not an error");
    let bound = AffinityTable::lookup(&table, &key(1)).await.expect("ok");
    assert_eq!(
        bound,
        Some(member("a")),
        "first-writer-wins: the live binding belongs to its first binder, not the latest writer"
    );
}

#[tokio::test]
async fn the_table_is_bounded_by_max_keys() {
    let table = InProcessAffinityTable::new(2, Duration::from_secs(60));
    for seed in 1..=4u8 {
        AffinityTable::bind(&table, &key(seed), &member("m"), SystemTime::now())
            .await
            .expect("the bind lands");
    }
    // The oldest entries were evicted; the newest ones survive.
    let first = AffinityTable::lookup(&table, &key(1)).await.expect("ok");
    let fourth = AffinityTable::lookup(&table, &key(4)).await.expect("ok");
    assert_eq!(first, None, "the LRU evicted the oldest caller");
    assert_eq!(fourth, Some(member("m")));
}

#[test]
fn an_explicit_sticky_value_wins_over_the_identity() {
    let mut ctx = HttpContext::default();
    ctx.set_identity(crate::context::Identity::new("subject-1", "jwt"));
    ctx.set_route_id_for_test("route-a");

    let keyed = sticky_key(&ctx, Some("session-a"));
    let other = sticky_key(&ctx, Some("session-b"));
    let identity_keyed = sticky_key(&ctx, None);

    assert_ne!(
        keyed, other,
        "different session values are different callers"
    );
    assert_ne!(
        keyed, identity_keyed,
        "a header value keys in its own domain, never onto the identity-keyed one"
    );
    assert_eq!(
        sticky_key(&ctx, Some("")),
        identity_keyed,
        "an empty header value is no value: the ordinary precedence applies"
    );
}

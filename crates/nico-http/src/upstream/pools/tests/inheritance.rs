//! Member-state inheritance across publications: identity is the whole quadruple, so only an
//! exact match carries a member's counters forward. Split from `tests.rs` on the file budget.

use super::*;

#[test]
fn a_member_that_kept_its_identity_keeps_its_state() {
    let pools = UpstreamPools::default();
    let first_table = pools.publish(
        &published(THREE_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let held = select(upstream(&first_table));

    let second_table = pools.publish(
        &published(THREE_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let inherited = upstream(&second_table);

    assert!(
        Arc::ptr_eq(
            upstream(&first_table).members()[0].state(),
            inherited.members()[0].state()
        ),
        "the same identity must keep the same state, not a copy of its counters"
    );
    assert_eq!(
        inherited.members()[0].state().active_connections(),
        1,
        "the request the first generation is still serving stays counted"
    );
    drop(held);
}

#[test]
fn a_member_whose_address_changed_starts_from_zero() {
    let pools = UpstreamPools::default();
    let first_table = pools.publish(
        &published(THREE_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let held = select(upstream(&first_table));

    let second_table = pools.publish(
        &published(MOVED_FIRST_MEMBER),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let moved = upstream(&second_table);

    assert!(
        !Arc::ptr_eq(
            upstream(&first_table).members()[0].state(),
            moved.members()[0].state()
        ),
        "another machine is another member, however it is named"
    );
    assert_eq!(
        moved.members()[0].state().active_connections(),
        0,
        "a machine that was just written in has served nothing"
    );
    assert_eq!(
        upstream(&first_table).members()[0]
            .state()
            .active_connections(),
        1,
        "the old generation keeps counting against the member it connected to"
    );
    drop(held);
}

#[test]
fn a_removed_member_is_forgotten() {
    let pools = UpstreamPools::default();
    pools.publish(
        &published(THREE_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    pools.publish(
        &published(API_BACKEND),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );

    assert_eq!(
        pools
            .inherited_ids("api-backend")
            .map(|identities| identities.len()),
        Some(1),
        "the store keeps only what the last publication named"
    );
}

#[test]
fn an_added_member_starts_at_zero_while_the_others_are_inherited() {
    let pools = UpstreamPools::default();
    let first_table = pools.publish(
        &published(TWO_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let held = select(upstream(&first_table));

    let second_table = pools.publish(
        &published(THREE_MEMBERS),
        &ExpandedMembers::default(),
        &UpstreamClientCerts::default(),
    );
    let grown = upstream(&second_table);

    assert!(
        Arc::ptr_eq(
            upstream(&first_table).members()[0].state(),
            grown.members()[0].state()
        ),
        "a member that was already there is inherited"
    );
    assert_eq!(
        grown.members()[2].state().active_connections(),
        0,
        "the member just added has served nothing"
    );
    drop(held);
}

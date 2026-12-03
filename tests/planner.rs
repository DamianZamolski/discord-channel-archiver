use std::time::Duration;

use discord_channel_archiver::planner::*;
use time::OffsetDateTime;
use time::macros::datetime;

const NOW: OffsetDateTime = datetime!(2026-12-03 10:00 UTC);
const LONG_AGO: OffsetDateTime = datetime!(2025-01-01 00:00 UTC);
const ARCHIVED_AT: OffsetDateTime = datetime!(2026-06-01 10:00 UTC);
/// Newer than `ARCHIVED_AT`.
const NEW_ACTIVITY: OffsetDateTime = datetime!(2026-12-01 12:00 UTC);
const GENERAL: ChannelId = 100;
const PRIVATE: ChannelId = 200;
const ARCHIVE: ChannelId = 900;
const ARCHIVE_2: ChannelId = 901;

fn config() -> Config {
    Config {
        inactivity_period: Duration::from_secs(365 * 24 * 60 * 60),
        archive_category_ids: vec![ARCHIVE, ARCHIVE_2],
        excluded_channel_ids: vec![],
        excluded_category_ids: vec![],
    }
}

fn watched(id: ChannelId, parent: Option<ChannelId>, last_activity: OffsetDateTime) -> Channel {
    Channel {
        id,
        parent,
        kind: Kind::Watched { last_activity, complete: true },
    }
}

fn unwatched(id: ChannelId, parent: Option<ChannelId>) -> Channel {
    Channel {
        id,
        parent,
        kind: Kind::Unwatched,
    }
}

/// The `n` channels already filling `category`, of any kind.
fn filling(category: ChannelId, n: u64) -> impl Iterator<Item = Channel> {
    (0..n).map(move |i| unwatched(category * 1000 + i, Some(category)))
}

fn moved_to(plan: &Plan) -> Vec<(ChannelId, Option<ChannelId>)> {
    plan.moves.iter().map(|m| (m.channel, m.to)).collect()
}

#[test]
fn inactive_channel_is_archived_into_the_first_archive_category() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![watched(1, Some(GENERAL), datetime!(2025-11-02 18:30 UTC))],
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(
        plan.moves,
        vec![Move {
            channel: 1,
            from: Some(GENERAL),
            to: Some(ARCHIVE),
            reason: "Archived: no activity since 2025-11-02".into(),
            kind: MoveKind::Archive {
                record: ArchiveRecord {
                    origin_category_id: Some(GENERAL),
                    archived_at: NOW,
                },
            },
        }]
    );
}

#[test]
fn channel_active_within_the_inactivity_period_stays() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![
            watched(1, Some(GENERAL), datetime!(2026-11-30 08:00 UTC)),
            // Exactly one inactivity period ago: not older than it.
            watched(2, Some(GENERAL), datetime!(2025-12-03 10:00 UTC)),
        ],
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn unwatched_channel_is_never_archived() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![Channel {
            id: 1,
            parent: Some(GENERAL),
            kind: Kind::Unwatched,
        }],
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn excluded_channel_is_never_archived() {
    let server = Server {
        categories: vec![GENERAL, PRIVATE, ARCHIVE],
        channels: vec![
            watched(1, Some(GENERAL), LONG_AGO),
            watched(2, Some(PRIVATE), LONG_AGO),
        ],
    };
    let config = Config {
        excluded_channel_ids: vec![1],
        excluded_category_ids: vec![PRIVATE],
        ..config()
    };

    let plan = plan(&server, &Records::new(), &config, NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn channel_in_an_archive_category_is_never_archived_again() {
    // Put into the archive by hand: no archive record.
    let server = Server {
        categories: vec![ARCHIVE],
        channels: vec![watched(1, Some(ARCHIVE), LONG_AGO)],
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn archive_categories_fill_in_configured_order_up_to_50_channels() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE, ARCHIVE_2],
        channels: filling(ARCHIVE, 49)
            .chain([
                watched(1, Some(GENERAL), LONG_AGO),
                watched(2, Some(GENERAL), LONG_AGO),
            ])
            .collect(),
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(moved_to(&plan), [(1, Some(ARCHIVE)), (2, Some(ARCHIVE_2))]);
}

#[test]
fn inactive_channel_stays_when_every_archive_category_is_full() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE, ARCHIVE_2],
        channels: filling(ARCHIVE, 50)
            .chain(filling(ARCHIVE_2, 50))
            .chain([watched(1, Some(GENERAL), LONG_AGO)])
            .collect(),
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(
        plan,
        Plan {
            archive_full: vec![1],
            ..Plan::default()
        }
    );
}

fn archived_from(origin_category_id: Option<ChannelId>) -> ArchiveRecord {
    ArchiveRecord {
        origin_category_id,
        archived_at: ARCHIVED_AT,
    }
}

#[test]
fn archived_channel_with_new_activity_is_restored_to_its_origin_category() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![watched(1, Some(ARCHIVE), NEW_ACTIVITY)],
    };
    let records = Records::from([(1, archived_from(Some(GENERAL)))]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(
        plan.moves,
        vec![Move {
            channel: 1,
            from: Some(ARCHIVE),
            to: Some(GENERAL),
            reason: "Restored: new activity".into(),
            kind: MoveKind::Restore,
        }]
    );
}

#[test]
fn archived_channel_without_new_activity_stays() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![
            watched(1, Some(ARCHIVE), LONG_AGO),
            // Exactly at the archive time: not newer than it.
            watched(2, Some(ARCHIVE), ARCHIVED_AT),
        ],
    };
    let records = Records::from([
        (1, archived_from(Some(GENERAL))),
        (2, archived_from(Some(GENERAL))),
    ]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn record_is_dropped_when_its_channel_was_deleted_or_moved_out_of_the_archive() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        // Channel 1 was deleted; channel 2 was moved back by hand.
        channels: vec![watched(2, Some(GENERAL), datetime!(2026-11-01 12:00 UTC))],
    };
    let records = Records::from([
        (1, archived_from(Some(GENERAL))),
        (2, archived_from(Some(GENERAL))),
    ]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(
        plan,
        Plan {
            dropped_records: vec![1, 2],
            ..Plan::default()
        }
    );
}

#[test]
fn channel_with_incomplete_activity_data_is_not_archived() {
    // A thread listing failed: a newer message may exist.
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![Channel {
            id: 1,
            parent: Some(GENERAL),
            kind: Kind::Watched {
                last_activity: LONG_AGO,
                complete: false,
            },
        }],
    };

    let plan = plan(&server, &Records::new(), &config(), NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn archived_channel_without_an_origin_category_left_is_restored_to_the_top_level() {
    // GENERAL was deleted; channel 2 sat outside any category.
    let server = Server {
        categories: vec![ARCHIVE],
        channels: vec![
            watched(1, Some(ARCHIVE), NEW_ACTIVITY),
            watched(2, Some(ARCHIVE), NEW_ACTIVITY),
        ],
    };
    let records = Records::from([(1, archived_from(Some(GENERAL))), (2, archived_from(None))]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(moved_to(&plan), [(1, None), (2, None)]);
}

#[test]
fn restore_is_deferred_while_its_origin_category_is_full() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: filling(GENERAL, 49)
            .chain([
                watched(1, Some(ARCHIVE), NEW_ACTIVITY),
                watched(2, Some(ARCHIVE), NEW_ACTIVITY),
            ])
            .collect(),
    };
    let records = Records::from([
        (1, archived_from(Some(GENERAL))),
        (2, archived_from(Some(GENERAL))),
    ]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(moved_to(&plan), [(1, Some(GENERAL))]);
    assert_eq!(plan.deferred_restores, [2]);
}

#[test]
fn archived_channel_with_new_activity_is_restored_even_with_incomplete_activity_data() {
    // A thread listing failed, but the newest message found is newer than the archive time.
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![Channel {
            id: 1,
            parent: Some(ARCHIVE),
            kind: Kind::Watched {
                last_activity: NEW_ACTIVITY,
                complete: false,
            },
        }],
    };
    let records = Records::from([(1, archived_from(Some(GENERAL)))]);

    let plan = plan(&server, &records, &config(), NOW);

    assert_eq!(moved_to(&plan), [(1, Some(GENERAL))]);
}

#[test]
fn excluded_archived_channel_is_never_restored() {
    // Excluded after it was archived.
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: vec![watched(1, Some(ARCHIVE), NEW_ACTIVITY)],
    };
    let records = Records::from([(1, archived_from(Some(GENERAL)))]);
    let config = Config {
        excluded_channel_ids: vec![1],
        ..config()
    };

    let plan = plan(&server, &records, &config, NOW);

    assert_eq!(plan, Plan::default());
}

#[test]
fn restoring_frees_room_in_the_archive_category_within_the_same_run() {
    let server = Server {
        categories: vec![GENERAL, ARCHIVE],
        channels: filling(ARCHIVE, 49)
            .chain([
                watched(1, Some(ARCHIVE), NEW_ACTIVITY),
                watched(2, Some(GENERAL), LONG_AGO),
            ])
            .collect(),
    };
    let records = Records::from([(1, archived_from(Some(GENERAL)))]);
    let config = Config {
        archive_category_ids: vec![ARCHIVE],
        ..config()
    };

    let plan = plan(&server, &records, &config, NOW);

    assert_eq!(moved_to(&plan), [(1, Some(GENERAL)), (2, Some(ARCHIVE))]);
}

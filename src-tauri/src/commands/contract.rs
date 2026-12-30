//! Gleicht die Rust-Typen mit `ui/src/api.ts` ab: Echte Ausgaben stehen als Literale mit
//! Typangabe in `ui/src/contract.ts`, sodass `tsc` fehlende, überzählige und falsch benannte
//! Felder meldet. Neu schreiben: `OERR_WRITE_CONTRACT=1 cargo test -p oerr-dl contract`

use std::fmt::Write;

use oerr_core::availability::{CheckedVariant, VariantStatus, overview};
use oerr_core::{EpisodeSource, Restriction, Subtitle};
use oerr_downloader::convert::{Container, ConvertSpec, Method, MethodInfo};
use oerr_downloader::{
    DownloadError, DownloadManager, Job, JobSpec, JobState, Progress, QueueEvent,
};
use oerr_providers::polite::Slowdown;
use oerr_providers::{CollectionLink, SeasonInfo};

use super::enqueue::{Blocked, EnqueueOutcome, ProbeProgress};
use super::history::{HistoryRow, HistoryView};
use super::queue::QueueView;
use super::results::view;
use super::search::{ProviderOutcome, ResolveOutcome, SavedSearch, SearchProgress};
use super::tests::{app_state, item};
use super::*;
use crate::watch::{Watch, WatchEvent, WatchStatus};
use oerr_downloader::schedule::Schedule;
use oerr_store::HistoryEntry;

const PROVIDERS: [Provider; 8] = [
    Provider::Ard,
    Provider::Zdf,
    Provider::Arte,
    Provider::Dreisat,
    Provider::Dw,
    Provider::Srf,
    Provider::Ytdlp,
    Provider::Filmliste,
];

/// Eine Sendung, in der jedes Feld gesetzt ist, und eine, in der alles Mögliche fehlt.
fn items() -> Vec<MediaItem> {
    let variant = |kind, quality, format| Variant {
        language: "deu".into(),
        kind,
        quality,
        height: Some(720),
        url: "https://example.org/a.mp4".into(),
        format,
    };
    let time = serde_json::from_str("\"2026-12-01T20:15:00\"").ok();
    let mut full = item(&[(StreamFormat::Mp4, Quality::Hd)]);
    full.id = "voll".into();
    full.topic = "Serie".into();
    full.title = "Titel (S01/E02)".into();
    full.episode_title = Some("Titel".into());
    full.is_series = true;
    full.episode.season = Some(1);
    full.episode.episode = Some(2);
    full.episode.episode_end = Some(3);
    full.episode.season_source = Some(EpisodeSource::Api);
    full.episode.episode_source = Some(EpisodeSource::Parsed);
    full.broadcast = time;
    full.available_until = time;
    full.duration_secs = Some(2700);
    full.meta.image_url = Some("https://example.org/a.jpg".into());
    full.meta.genre = Some("Serie".into());
    full.meta.age_rating = Some(12);
    full.meta.series_description = Some("a".into());
    full.restriction = Some(Restriction::Age {
        age: 16,
        blocked: false,
    });
    full.subtitles = vec![Subtitle {
        language: "deu".into(),
        url: "https://example.org/a.vtt".into(),
    }];
    full.variants = vec![
        variant(VariantKind::Normal, Quality::Low, StreamFormat::Mp4),
        variant(
            VariantKind::AudioDescription,
            Quality::Normal,
            StreamFormat::Hls,
        ),
        variant(VariantKind::SignLanguage, Quality::Hd, StreamFormat::Ytdlp),
        variant(
            VariantKind::OriginalVersion,
            Quality::Fhd,
            StreamFormat::Mp4,
        ),
        variant(VariantKind::ClearSpeech, Quality::Uhd, StreamFormat::Mp4),
    ];
    let mut bare = item(&[]);
    bare.id = "leer".into();
    bare.restriction = Some(Restriction::Region);
    vec![full, bare]
}

fn jobs() -> Vec<Job> {
    let full = items().remove(0);
    let states = [
        JobState::Queued,
        JobState::Running,
        JobState::WaitingConvert,
        JobState::Converting,
        JobState::Paused,
        JobState::Completed,
        JobState::Failed {
            error: DownloadError::Http(404),
        },
        JobState::Cancelled,
    ];
    (1..)
        .zip(states)
        .map(|(id, state)| {
            let spec = JobSpec {
                variant: full.variants[0].clone(),
                target: "/V/a.mp4".into(),
                subtitle: Some(full.subtitles[0].clone()),
                max_height: Some(720),
                convert: Some(ConvertSpec {
                    method: Method::Av1,
                    container: Container::Mkv,
                }),
                want_subtitle: true,
                new_dirs: vec!["/V/Serie".into()],
                item: full.clone(),
            };
            let mut job = Job::new(id, spec);
            job.state = state;
            job.last_error = Some(DownloadError::FfmpegMissing);
            job.retry_at = Some(1);
            job.not_before = Some(1);
            job.original_size = Some(1);
            job
        })
        .collect()
}

struct Contract {
    types: Vec<&'static str>,
    body: String,
}

impl Contract {
    fn add(&mut self, name: &str, ty: &'static str, value: impl Serialize) {
        let json = serde_json::to_string_pretty(&value).unwrap();
        writeln!(self.body, "\nexport const {name}: {ty} = {json}").unwrap();
        let ty = ty.trim_end_matches("[]");
        if !self.types.contains(&ty) {
            self.types.push(ty);
        }
    }
}

fn render() -> String {
    let mut c = Contract {
        types: vec![],
        body: String::new(),
    };
    let manager = DownloadManager::new(Default::default(), Default::default(), None);
    let state = app_state(&manager);
    let generation = state.begin();
    state.set_results(generation, items(), false);
    c.add(
        "results",
        "ResultsView",
        view(&state, Filter::default(), false, None),
    );

    c.add("settings", "AppSettings", AppSettings::default());
    let mut settings = AppSettings::default();
    settings.naming.folder_template = Some("{series}".into());
    settings.naming.season_fallback = oerr_core::filename::SeasonFallback::EpisodeOnly;
    settings.queue.ffmpeg = Some("/ffmpeg".into());
    settings.queue.max_height = Some(720);
    settings.queue.max_rate = Some(1);
    settings.queue.schedule = Some(Schedule {
        from: 1320,
        to: 360,
        outside_rate: Some(1),
    });
    settings.variant.max_quality = Some(Quality::Hd);
    settings.convert.container = Container::Mp4;
    c.add("settingsFilled", "AppSettings", settings);
    c.add(
        "hlsModes",
        "HlsMode[]",
        [HlsMode::Never, HlsMode::Fallback, HlsMode::Always],
    );

    c.add("filter", "Filter", Filter::default());
    let filter = Filter {
        text: "a".into(),
        senders: ["ZDF".into()].into(),
        seasons: [1].into(),
        date_from: items()[0].broadcast.map(|b| b.date()),
        min_quality: Some(Quality::Low),
        variant_kinds: [VariantKind::Normal].into(),
        ..Default::default()
    };
    let saved = SavedSearch {
        id: "a".into(),
        watch: Watch::Off,
        name: "a".into(),
        query: "a".into(),
        providers: PROVIDERS.into(),
        filter,
    };
    c.add("saved", "SavedSearch", saved);
    c.add(
        "watches",
        "Watch[]",
        [Watch::Off, Watch::Notify, Watch::Enqueue],
    );
    let status = vec![WatchStatus {
        id: "a".into(),
        checked_at: 1,
        error: Some("a".into()),
        news: vec!["a".into()],
    }];
    let message = Some("a".into());
    c.add("watchEvent", "WatchEvent", WatchEvent { status, message });
    let entry = HistoryEntry {
        item_id: "a".into(),
        title: "a".into(),
        file: "/V/a.mp4".into(),
        finished_at: 1,
        topic: "a".into(),
        sender: "ZDF".into(),
        page_url: "a".into(),
    };
    let rows = vec![HistoryRow {
        entry,
        missing: true,
    }];
    c.add("history", "HistoryView", HistoryView { rows, total: 1 });
    c.add(
        "sort",
        "Sort",
        Sort {
            key: sort::SortKey::Episode,
            descending: true,
        },
    );

    let outcome = ProviderOutcome {
        provider: Provider::Zdf,
        count: 1,
        total: Some(1),
        next_page: Some("2".into()),
        collections: vec![CollectionLink {
            provider: Provider::Zdf,
            title: "a".into(),
            url: "a".into(),
            rank: 0,
        }],
        age_secs: Some(1),
        error: Some("a".into()),
    };
    c.add(
        "searchProgress",
        "SearchProgress",
        SearchProgress {
            request: 1,
            outcome: &outcome,
        },
    );
    let resolved = ResolveOutcome {
        provider: Provider::Zdf,
        title: "a".into(),
        count: 1,
        age_secs: None,
        seasons: vec![SeasonInfo {
            number: 1,
            title: "a".into(),
            episode_count: 1,
        }],
    };
    c.add("resolved", "ResolveOutcome", resolved);
    let slow = Slowdown {
        provider: Provider::Zdf,
        wait_secs: Some(1),
    };
    c.add("slowdown", "Slowdown", slow);

    let statuses = [
        VariantStatus::Available,
        VariantStatus::Unknown,
        VariantStatus::Unavailable,
    ];
    let checked: Vec<CheckedVariant> = items()[0]
        .variants
        .iter()
        .zip(statuses)
        .map(|(v, status)| CheckedVariant {
            variant: v.clone(),
            status,
            size: Some(1),
        })
        .collect();
    let variants = overview(&[("voll".into(), checked)], &AppSettings::default().variant);
    assert!(!variants.common.is_empty() && !variants.rows.is_empty());
    c.add("variants", "VariantOverview", variants);
    c.add(
        "probe",
        "ProbeProgress",
        ProbeProgress {
            request: 1,
            done: 1,
            total: 2,
        },
    );
    let enqueued = EnqueueOutcome {
        ids: vec![1],
        skipped: vec!["a".into()],
        already: vec!["a".into()],
        blocked: vec![Blocked {
            item_id: "a".into(),
            title: "a".into(),
            age: 16,
            until: 1,
        }],
    };
    c.add("enqueued", "EnqueueOutcome", enqueued);

    let queue = QueueView {
        jobs: jobs(),
        running: true,
        max_parallel: 3,
        ffmpeg_found: true,
        closed_until: Some(1),
    };
    c.add("queue", "QueueView", queue);
    let events = [
        QueueEvent::Changed {
            job: Box::new(jobs().remove(0)),
        },
        QueueEvent::Removed { ids: vec![1] },
        QueueEvent::Reload,
        QueueEvent::Running { running: true },
        QueueEvent::Parallelism { max: 3 },
        QueueEvent::Window {
            closed_until: Some(1),
        },
    ];
    c.add("events", "QueueEvent[]", events);
    let progress = Progress {
        downloaded: 1,
        total: Some(2),
        fraction: Some(0.5),
        bytes_per_sec: 1.5,
    };
    c.add(
        "progress",
        "ProgressEvent",
        [crate::ProgressOf { id: 1, progress }],
    );
    let encoders = [
        Method::Av1,
        Method::Av1Gpu,
        Method::Av1Small,
        Method::H265,
        Method::H265Small,
    ]
    .map(|id| MethodInfo {
        id,
        device: "a",
        available: true,
        reason: None,
    });
    c.add("encoders", "MethodInfo[]", encoders);

    c.types.sort();
    format!(
        "// Erzeugt von src-tauri/src/commands/contract.rs, nicht von Hand ändern.\n\
         import type {{ {} }} from './api'\n{}",
        c.types.join(", "),
        c.body
    )
}

#[test]
fn contract_matches_the_ui_types() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/contract.ts");
    let now = render();
    if std::env::var_os("OERR_WRITE_CONTRACT").is_some() {
        std::fs::write(&file, &now).unwrap();
    }
    let stored = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        now == stored,
        "Ausgaben haben sich geändert: ui/src/contract.ts mit OERR_WRITE_CONTRACT=1 neu \
         schreiben, danach `npm --prefix ui run typecheck`"
    );
}

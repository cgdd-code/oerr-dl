use super::enqueue::{enqueue_with, pick_directly, target_for};
use super::results::{Downloaded, ResultsView, filtered, item_view, view};
use super::*;
use oerr_downloader::DownloadManager;

pub(crate) fn item(variants: &[(StreamFormat, Quality)]) -> MediaItem {
    serde_json::from_value(serde_json::json!({
        "id": "x", "provider": "arte", "sender": "ARTE", "topic": "", "title": "x",
        "isSeries": false, "episode": {}, "description": "", "pageUrl": "",
        "subtitles": [], "isTrailer": false,
        "variants": variants.iter().map(|(format, quality)| Variant {
            language: "deu".into(),
            kind: VariantKind::Normal,
            quality: *quality,
            height: None,
            url: format!("{format:?}-{quality:?}"),
            format: *format,
        }).collect::<Vec<_>>(),
    }))
    .unwrap()
}

fn max(q: Quality) -> Filter {
    Filter {
        max_quality: Some(q),
        ..Default::default()
    }
}

#[test]
fn chosen_folders_decide_the_target() {
    let mut it = item(&[]);
    it.topic = "Serie".into();
    it.title = "Titel".into();
    it.is_series = true;
    it.episode.season = Some(2);
    it.episode.episode = Some(3);
    let settings = AppSettings {
        download_dir: "/nirgends".into(),
        ..Default::default()
    };
    let mut reserved = HashSet::new();
    let choice = |subfolders, per_file| FolderChoice {
        subfolders,
        per_file,
    };
    let root = Path::new("/nirgends");
    let name = "S02E03 - Serie - Titel";
    let season = root.join("Serie").join("Staffel 02");
    let flat = root.join(format!("{name}.mp4"));
    let target = |c, r: &HashSet<String>| target_for(&it, &settings, c, r);
    assert_eq!(target(choice(false, true), &reserved), flat);
    let in_season = season.join(format!("{name}.mp4"));
    assert_eq!(target(choice(true, false), &reserved), in_season);
    let own = season.join(name).join(format!("{name}.mp4"));
    assert_eq!(target(choice(true, true), &reserved), own);
    reserved.insert(path_key(&own));
    let second = format!("{name} (2)");
    assert_eq!(
        target(choice(true, true), &reserved),
        season.join(&second).join(format!("{second}.mp4")),
        "auch Gleichnamige bekommen einen eigenen Ordner"
    );
}

pub(crate) fn app_state(manager: &DownloadManager) -> AppState {
    AppState {
        registry: std::sync::Arc::new(oerr_providers::Registry::with_default_client()),
        manager: manager.clone(),
        store: std::sync::Arc::new(oerr_store::Store::in_memory().unwrap()),
        settings: std::sync::Mutex::new(AppSettings {
            download_dir: "/nirgends".into(),
            ..Default::default()
        }),
        results: Default::default(),
        series: Default::default(),
        downloaded: Default::default(),
        missing: Default::default(),
        enqueueing: Default::default(),
        client: Default::default(),
        checks: Default::default(),
        ytdlp: std::sync::Arc::new(oerr_downloader::ytdlp::Ytdlp::new(
            "/nirgends".into(),
            Default::default(),
        )),
        encoders: Default::default(),
        cancel: Default::default(),
        generation: Default::default(),
        notices: vec![],
        watch: Default::default(),
        watching: Default::default(),
    }
}

/// Eine überholte Suche darf die Treffer der neuen nicht verändern.
#[test]
fn only_the_newest_search_stores_results() {
    let manager = DownloadManager::new(Default::default(), Default::default(), None);
    let state = app_state(&manager);
    let old = state.begin();
    let new = state.begin();
    assert!(state.set_results(new, vec![item(&[])], false));
    assert!(!state.set_results(old, vec![], false));
    assert_eq!(state.results().len(), 1);
    assert!(state.set_results(new, vec![item(&[])], true));
    assert_eq!(state.results().len(), 1, "keine Doppelten");
}

#[test]
fn waiting_items_are_not_added_twice() {
    use Quality::*;
    use StreamFormat::*;
    let manager = DownloadManager::new(Default::default(), Default::default(), None);
    let state = app_state(&manager);
    let mut it = item(&[(Mp4, Fhd), (Mp4, Normal)]);
    let mut described = it.variants[0].clone();
    described.kind = VariantKind::AudioDescription;
    it.variants.push(described);
    state.set_results(0, vec![it], false);
    let add = |ids: &[&str], variant: usize| {
        let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        let out = enqueue_with(&state, &ids, None, None, false, |i, _| {
            Some((i.variants[variant].clone(), None))
        });
        let out = out.unwrap();
        (out.ids, out.already.len())
    };

    let (first, already) = add(&["x", "x"], 0);
    assert_eq!((first.len(), already), (1, 1), "doppelt in einem Auftrag");
    assert_eq!(add(&["x"], 1), (vec![], 1), "andere Qualität zählt nicht");
    assert_eq!(add(&["x"], 2).0.len(), 1, "andere Fassung ist erlaubt");
    manager.pause(&first);
    assert_eq!(add(&["x"], 0), (vec![], 1), "pausiert");
    manager.cancel(&first);
    assert_eq!(add(&["x"], 0).0.len(), 1, "nach Abbruch wieder möglich");
}

/// Tagsüber nennt die ARD keine Versionen: Der Wunsch wird gemerkt, aber erst nach Rückfrage.
#[test]
fn blocked_items_become_wishes() {
    let settings = AppSettings::default();
    let mut it = item(&[]);
    assert!(pick_directly(&it, &Filter::default(), &settings).is_none());
    it.restriction = Some(oerr_core::Restriction::Age {
        age: 16,
        blocked: true,
    });
    let best = |f: &Filter| pick_directly(&it, f, &settings).map(|p| p.0);
    let wish = best(&Filter::default()).unwrap();
    assert_eq!((wish.quality, wish.url.as_str()), (Quality::Fhd, ""));
    assert_eq!(best(&max(Quality::Hd)).unwrap().quality, Quality::Hd);
    let described = Filter {
        variant_kinds: [VariantKind::AudioDescription].into(),
        ..Default::default()
    };
    let kind = best(&described).unwrap().kind;
    assert_eq!(kind, VariantKind::AudioDescription);
}

#[test]
fn direct_pick_follows_filter() {
    use Quality::*;
    use StreamFormat::*;
    let settings = AppSettings::default();
    let it = item(&[(Mp4, Fhd), (Mp4, Normal), (Hls, Fhd)]);
    let pick = |it: &MediaItem, f: &Filter| pick_directly(it, f, &settings);

    assert_eq!(pick(&it, &Filter::default()).unwrap().0.url, "Mp4-Fhd");
    let (v, limit) = pick(&it, &max(Hd)).unwrap();
    assert_eq!((v.url.as_str(), limit), ("Mp4-Normal", None));

    let hls = item(&[(Hls, Hd)]);
    assert_eq!(pick(&hls, &Filter::default()).unwrap().1, None);
    assert_eq!(pick(&hls, &max(Low)).unwrap().1, Low.max_height());

    let sd = item(&[(Mp4, Normal)]);
    let min = Filter {
        min_quality: Some(Hd),
        ..Default::default()
    };
    assert!(pick(&sd, &min).is_none());
}

#[test]
fn merged_download_counts_for_both() {
    let mk = |provider: Provider, sender: &str| {
        let mut it = item(&[(StreamFormat::Mp4, Quality::Hd)]);
        it.provider = provider;
        it.id = sender.into();
        it.sender = sender.into();
        it.topic = "Serie".into();
        it.episode.season = Some(1);
        it.episode.episode = Some(1);
        it.duration_secs = Some(3600);
        it
    };
    let items = [mk(Provider::Zdf, "ZDF"), mk(Provider::Ard, "ARD – ZDF")];
    let done = Downloaded::from([("ARD – ZDF".to_string(), PathBuf::from("/nirgends"))]);
    let shown = filtered(&items, &Filter::default(), None);
    assert_eq!(shown.len(), 1);
    let view = item_view(&shown[0], &NamingOptions::default(), &done, &HashSet::new());
    assert!(
        view.downloaded && !view.file_missing,
        "noch nicht nachgesehen"
    );
    let gone = HashSet::from([PathBuf::from("/nirgends")]);
    let view = item_view(&shown[0], &NamingOptions::default(), &done, &gone);
    assert!(view.downloaded && view.file_missing);
    assert_eq!(view.also_from, ["ARD – ZDF"]);
    assert!(filtered(&items, &Filter::default(), Some(&done)).is_empty());

    let only_ard = Filter {
        senders: ["ARD – ZDF".to_string()].into(),
        ..Default::default()
    };
    assert_eq!(filtered(&items, &only_ard, None)[0].item.id, "ARD – ZDF");
    let all = Filter {
        show_duplicates: true,
        ..Default::default()
    };
    assert_eq!(filtered(&items, &all, None).len(), 2);
}

/// Meldet nur Änderungen, und zwar in beide Richtungen.
#[tokio::test]
async fn missing_files_are_noticed_once() {
    let file = std::env::temp_dir().join(format!("oerr-missing-{}.mp4", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let state = app_state(&DownloadManager::new(
        Default::default(),
        Default::default(),
        None,
    ));
    let it = item(&[(StreamFormat::Mp4, Quality::Hd)]);
    state.downloaded().insert(it.id.clone(), file.clone());
    let generation = state.begin();
    assert!(state.set_results(generation, vec![it], false));

    assert!(results::look_for_files(&state));
    assert!(!results::look_for_files(&state));
    assert!(view(&state, Filter::default(), false, None).items[0].file_missing);
    std::fs::write(&file, b"x").unwrap();
    assert!(results::look_for_files(&state));
    assert!(!view(&state, Filter::default(), false, None).items[0].file_missing);
    std::fs::remove_file(&file).unwrap();
}

/// Live: Staffeln der gefundenen Serien vervollständigen und Doppelte zusammenfassen.
#[tokio::test]
#[ignore = "Netzwerk"]
async fn live_complete_season() {
    let registry = oerr_providers::Registry::with_default_client();
    let mut index = crate::state::SeriesIndex::default();
    for o in registry
        .search("Traumschiff", &[Provider::Zdf, Provider::Ard], |_| {})
        .await
    {
        index.add(o.result.unwrap().series);
    }
    for season in [1, 2] {
        let filter = Filter {
            series: ["Das Traumschiff".to_string()].into(),
            seasons: [season].into(),
            ..Default::default()
        };
        let mut items = Vec::new();
        for (link, s) in index.pending(&filter) {
            let r = registry.resolve_url(&link.season_url(s)).await.unwrap();
            eprintln!("{:?} Staffel {s}: {}", link.provider, r.items.len());
            items.extend(r.items);
        }
        let shown = filtered(&items, &filter, None);
        for m in &shown {
            eprintln!(
                "  {} {:?} +{}",
                filename::file_name(m.item, &NamingOptions::default(), "mp4"),
                m.item.sender,
                m.duplicates.len()
            );
        }
        assert!(!shown.is_empty());
    }
}

/// Lädt je Sender eine kurze Sendung und codiert sie um. `OERR_FFMPEG` = Pfad zu ffmpeg,
/// `OERR_OUT` = Zielordner (dort bleiben die Dateien zur Kontrolle liegen).
#[tokio::test]
#[ignore = "Netzwerk"]
async fn live_convert() {
    let var = |k| PathBuf::from(std::env::var(k).unwrap_or_else(|_| panic!("{k} fehlt")));
    let (ffmpeg, dir) = (var("OERR_FFMPEG"), var("OERR_OUT"));
    let registry = oerr_providers::Registry::with_default_client();
    let settings = AppSettings {
        download_dir: dir,
        ..Default::default()
    };
    let cases = [
        (Provider::Zdf, "logo!", Method::Av1, convert::Container::Mkv),
        (
            Provider::Ard,
            "Sandmännchen",
            Method::H265,
            convert::Container::Mp4,
        ),
        (
            Provider::Arte,
            "Karambolage",
            Method::H265Small,
            convert::Container::Mkv,
        ),
    ];
    let mut specs = Vec::new();
    for (provider, query, method, container) in cases {
        let found = registry.search(query, &[provider], |_| {}).await.remove(0);
        let items = found.result.unwrap().items;
        let item = items
            .into_iter()
            .filter(|i| !i.is_trailer && i.duration_secs.is_some_and(|d| d > 60))
            .min_by_key(|i| i.duration_secs)
            .unwrap();
        let (variant, _) = pick_directly(&item, &max(Quality::Normal), &settings).unwrap();
        specs.push(JobSpec {
            target: target_for(&item, &settings, FolderChoice::default(), &HashSet::new()),
            subtitle: subtitles::best_source(&item.subtitles).cloned(),
            item,
            variant,
            max_height: Some(540),
            convert: Some(ConvertSpec { method, container }),
            want_subtitle: false,
            new_dirs: vec![],
        });
    }
    let config = QueueConfig {
        ffmpeg: Some(ffmpeg),
        ..Default::default()
    };
    let manager =
        oerr_downloader::DownloadManager::new(config, oerr_downloader::default_client(), None);
    tokio::spawn(manager.clone().run());
    manager.add(specs);
    manager.start();
    use oerr_downloader::JobState;
    for _ in 0..600 {
        let jobs = manager.snapshot();
        if let Some(j) = jobs
            .iter()
            .find(|j| matches!(j.state, JobState::Failed { .. }))
        {
            panic!("{:?}: {:?}", j.spec.target, j.state);
        }
        if jobs.iter().all(|j| j.state == JobState::Completed) {
            for j in jobs {
                let after = j.progress.downloaded;
                println!("{:?}: {:?} -> {after}", j.spec.target, j.original_size);
            }
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    panic!("Zeitüberschreitung");
}

/// Live: HLS-Download von ARTE (Bytebereiche) und ZDF (einzelne Segmente), jeweils nach 3 MB
/// unterbrochen und fortgesetzt. `OERR_FFMPEG` = Pfad zu ffmpeg, `OERR_OUT` = Zielordner.
#[tokio::test]
#[ignore = "Netzwerk"]
async fn live_hls_download() {
    let var = |name| PathBuf::from(std::env::var(name).expect(name));
    let (ffmpeg, dir) = (var("OERR_FFMPEG"), var("OERR_OUT"));
    let registry = oerr_providers::Registry::with_default_client();
    let client = oerr_downloader::default_client();
    for (provider, query) in [(Provider::Arte, "Karambolage"), (Provider::Zdf, "logo!")] {
        let found = registry.search(query, &[provider], |_| {}).await;
        let page = found.into_iter().next().unwrap().result.unwrap();
        let hls = |i: &&MediaItem| {
            i.duration_secs.is_some_and(|d| (60..900).contains(&d))
                && i.variants.iter().any(|v| v.format == StreamFormat::Hls)
        };
        let item = page.items.iter().find(hls).unwrap();
        let mut variants = item.variants.iter();
        let v = variants.find(|v| v.format == StreamFormat::Hls).unwrap();
        let target = dir.join(format!("{provider:?}.mp4"));
        let load = |stop: Option<u64>| {
            let cancel = tokio_util::sync::CancellationToken::new();
            let (token, target) = (cancel.clone(), target.clone());
            let (client, ffmpeg) = (client.clone(), ffmpeg.clone());
            async move {
                let first = std::sync::Arc::new(std::sync::Mutex::new(None));
                let seen = first.clone();
                let result = oerr_downloader::hls::download_hls(
                    &client,
                    &ffmpeg,
                    &v.url,
                    &target,
                    Some(480),
                    v.kind,
                    item.duration_secs,
                    &Default::default(),
                    &cancel,
                    std::sync::Arc::new(move |p| {
                        seen.lock().unwrap().get_or_insert(p.downloaded);
                        if stop.is_some_and(|s| p.downloaded > s) {
                            token.cancel();
                        }
                    }),
                )
                .await;
                (result, first.lock().unwrap().unwrap_or(0))
            }
        };
        let (stopped, _) = load(Some(3_000_000)).await;
        assert_eq!(stopped, Err(oerr_downloader::DownloadError::Cancelled));
        let (size, resumed_at) = load(None).await;
        let size = size.unwrap();
        eprintln!(
            "{} · {:?} s · {size} Byte · fortgesetzt bei {resumed_at} · {}",
            item.title, item.duration_secs, v.url
        );
        assert!(size > 3_000_000 && resumed_at > 1_000_000);
    }
}

/// Live: gemischte Auswahl (ZDF + ARTE) prüfen; mit `OERR_DUMP=<Datei>` Ergebnis als JSON sichern.
#[tokio::test]
#[ignore = "Netzwerk"]
async fn live_check_variants() {
    let registry = oerr_providers::Registry::with_default_client();
    let url = "https://www.zdf.de/serien/das-traumschiff-104?staffel=1";
    let mut items = registry.resolve_url(url).await.unwrap().items;
    let arte = registry
        .search("Karambolage", &[Provider::Arte], |_| {})
        .await;
    let page = arte.into_iter().next().unwrap().result.unwrap();
    items.extend(page.items.into_iter().take(2));

    let client = oerr_downloader::default_client();
    let mut offered = Vec::new();
    for it in &items {
        let checked = probe::probe_all(&client, it.variants.clone(), |_| ()).await;
        let found = checked.into_values().flatten().collect();
        offered.push((it.id.clone(), availability::selectable(found)));
    }
    let prefs = AppSettings::default().variant;
    let zdf: Vec<_> = offered
        .iter()
        .filter(|(id, _)| {
            items
                .iter()
                .any(|i| &i.id == id && i.provider == Provider::Zdf)
        })
        .cloned()
        .collect();
    let series = availability::overview(&zdf, &prefs);
    assert!(series.common.iter().any(|c| c.format == StreamFormat::Mp4));
    let mixed = availability::overview(&offered, &prefs);
    assert!(
        mixed
            .columns
            .iter()
            .filter(|c| c.format == StreamFormat::Hls)
            .count()
            > 1,
        "HLS-Auflösungen einzeln"
    );
    if let Ok(path) = std::env::var("OERR_DUMP") {
        let merged = dedupe::merge(&items);
        let results = ResultsView {
            invalid_text: false,
            total: items.len(),
            facets: filter::facets(&items),
            groups: filter::group_by_series(&items),
            items: merged
                .iter()
                .map(|m| {
                    item_view(
                        m,
                        &NamingOptions::default(),
                        &Downloaded::new(),
                        &HashSet::new(),
                    )
                })
                .collect(),
            merged: 0,
            hls_hidden: true,
            hls_only: 0,
            seasons: SeasonStatus::default(),
        };
        let dump = serde_json::json!({
            "results": results, "series": series, "mixed": mixed,
            "settings": AppSettings::default(),
        });
        std::fs::write(path, dump.to_string()).unwrap();
    }
}

/// Misst, was ein Tastendruck im Textfilter kostet:
/// `cargo test --release -p oerr-dl measure_view -- --ignored --nocapture`
#[test]
#[ignore]
fn measure_view() {
    use Quality::*;
    use StreamFormat::*;
    let manager = DownloadManager::new(Default::default(), Default::default(), None);
    for n in [1000, 5000] {
        let state = app_state(&manager);
        let versions = [(Mp4, Fhd), (Mp4, Hd), (Mp4, Normal), (Hls, Fhd)].repeat(3);
        let items: Vec<MediaItem> = (0..n)
            .map(|i| {
                let mut it = item(&versions);
                for v in &mut it.variants {
                    v.url = format!("https://example.org/pfad/zur/sendung/{i}/{}.mp4", v.url);
                }
                it.id = format!("zdf:{i}");
                it.title = format!("Folge {i}: Ein längerer Titel");
                it.topic = format!("Serie {}", i % 20);
                it.provider = [Provider::Zdf, Provider::Ard][i as usize % 2];
                it.duration_secs = Some(2700);
                it.is_series = true;
                it.episode.season = Some(1 + i % 9);
                it.episode.episode = Some(i);
                it.description = "Beschreibung der Sendung. ".repeat(12);
                it
            })
            .collect();
        for it in &items {
            let file = std::env::temp_dir().join(format!("{}.mp4", it.id));
            state.downloaded().insert(it.id.clone(), file);
        }
        state.set_results(0, items, false);
        let filter = Filter {
            text: "folge".into(),
            ..Default::default()
        };
        let mut times = [0.0; 2];
        let mut bytes = 0;
        const ROUNDS: u32 = 10;
        for _ in 0..ROUNDS {
            let start = std::time::Instant::now();
            let v = view(&state, filter.clone(), false, None);
            times[0] += start.elapsed().as_secs_f64();
            let start = std::time::Instant::now();
            bytes = serde_json::to_string(&v).unwrap().len();
            times[1] += start.elapsed().as_secs_f64();
        }
        let ms = times.map(|t| t * 1000.0 / f64::from(ROUNDS));
        println!(
            "{n} Treffer: Ansicht {:.1} ms, JSON {:.1} ms, {:.1} MB",
            ms[0],
            ms[1],
            bytes as f64 / 1e6
        );
    }
}

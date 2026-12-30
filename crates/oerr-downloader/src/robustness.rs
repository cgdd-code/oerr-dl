//! Betrieb ohne Aufsicht: Netzausfall, fehlerhafte Server, belegte Zieldateien, neue Aufträge bei
//! laufender Warteschlange.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use oerr_core::{
    EpisodeInfo, MediaItem, Provider, Quality, Restriction, StreamFormat, Variant, VariantKind,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::convert::{Container, ConvertSpec, Method};
use crate::http::part_path;
use crate::{DownloadError, DownloadManager, Job, JobSpec, JobState, QueueConfig, Refresher};

/// Antwort des Testservers.
enum Reply {
    Full(Vec<u8>),
    /// Gedrosselt (rund 800 kB/s).
    Slow(Vec<u8>),
    /// Kündigt alles an, trennt aber nach so vielen Bytes.
    Cut(Vec<u8>, usize),
    Status(u16),
    Html,
    /// Nimmt die Anfrage an und antwortet nie.
    Hang,
}

struct Server {
    base: String,
    online: Arc<AtomicBool>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
}

impl Server {
    fn hits(&self, path: &str) -> usize {
        self.hits.lock().unwrap().get(path).copied().unwrap_or(0)
    }
}

/// `reply` bekommt den Pfad und die Nummer der Anfrage an diesen Pfad (ab 1).
async fn server(reply: impl Fn(&str, usize) -> Reply + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let online = Arc::new(AtomicBool::new(true));
    let hits: Arc<Mutex<HashMap<String, usize>>> = Arc::default();
    let (on, counts, reply) = (online.clone(), hits.clone(), Arc::new(reply));
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            if !on.load(Ordering::SeqCst) {
                continue; // Verbindung sofort schließen
            }
            let (counts, reply) = (counts.clone(), reply.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split(' ').nth(1).unwrap_or("/").to_string();
                let nth = {
                    let mut c = counts.lock().unwrap();
                    let e = c.entry(path.clone()).or_default();
                    *e += 1;
                    *e
                };
                let (body, cut, slow, mime) = match reply(&path, nth) {
                    Reply::Full(b) => (b, usize::MAX, false, "video/mp4"),
                    Reply::Slow(b) => (b, usize::MAX, true, "video/mp4"),
                    Reply::Cut(b, at) => (b, at, false, "video/mp4"),
                    Reply::Html => (
                        b"<html>Bitte anmelden</html>".to_vec(),
                        usize::MAX,
                        false,
                        "text/html",
                    ),
                    Reply::Status(s) => {
                        let head = format!(
                            "HTTP/1.1 {s} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(head.as_bytes()).await;
                        return;
                    }
                    Reply::Hang => {
                        tokio::time::sleep(Duration::from_secs(600)).await;
                        return;
                    }
                };
                let total = body.len();
                let range = req.lines().find_map(|l| {
                    let l = l.to_ascii_lowercase();
                    let (from, to) = l.strip_prefix("range: bytes=")?.split_once('-')?;
                    Some((from.parse::<usize>().ok()?, to.trim().parse::<usize>().ok()))
                });
                let from = range.map(|r| r.0);
                let until = range
                    .and_then(|r| r.1)
                    .map_or(total, |to| (to + 1).min(total));
                let mut head = match from {
                    Some(f) if f >= total => {
                        let head = format!(
                            "HTTP/1.1 416 X\r\ncontent-range: bytes */{total}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(head.as_bytes()).await;
                        return;
                    }
                    Some(f) => format!(
                        "HTTP/1.1 206 X\r\ncontent-range: bytes {f}-{}/{total}\r\n",
                        until - 1
                    ),
                    None => "HTTP/1.1 200 OK\r\n".to_string(),
                };
                let from = from.unwrap_or(0);
                head += &format!(
                    "content-type: {mime}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    until - from
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let end = from.saturating_add(cut).min(until);
                for chunk in body[from..end].chunks(16 * 1024) {
                    if sock.write_all(chunk).await.is_err() {
                        return;
                    }
                    if slow {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                }
            });
        }
    });
    Server { base, online, hits }
}

fn data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oerr-dl-robust-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn spec(url: String, target: PathBuf) -> JobSpec {
    JobSpec {
        item: MediaItem {
            id: url.clone(),
            provider: Provider::Zdf,
            sender: "ZDF".into(),
            topic: "T".into(),
            title: "T".into(),
            episode_title: None,
            is_series: false,
            episode: EpisodeInfo::default(),
            description: String::new(),
            page_url: String::new(),
            broadcast: None,
            duration_secs: None,
            available_until: None,
            variants: vec![],
            subtitles: vec![],
            is_trailer: false,
            meta: Default::default(),
            restriction: None,
        },
        variant: Variant {
            language: "deu".into(),
            kind: VariantKind::Normal,
            quality: Quality::Hd,
            height: Some(180),
            url,
            format: StreamFormat::Mp4,
        },
        target,
        subtitle: None,
        max_height: None,
        convert: None,
        want_subtitle: false,
        new_dirs: vec![],
    }
}

fn converting(mut s: JobSpec) -> JobSpec {
    s.convert = Some(ConvertSpec {
        method: Method::Av1,
        container: Container::Mkv,
    });
    s
}

fn ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "ffmpeg-x86_64-pc-windows-msvc.exe"
    } else {
        "ffmpeg-aarch64-apple-darwin"
    };
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src-tauri/binaries")
        .join(name);
    p.is_file().then_some(p)
}

fn clip() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/media/clip.mp4"))
        .unwrap()
}

fn manager(max_parallel: usize) -> DownloadManager {
    manager_with(max_parallel, None, |_| None)
}

fn manager_with(
    max_parallel: usize,
    max_rate: Option<u64>,
    free: fn(&Path) -> Option<u64>,
) -> DownloadManager {
    let config = QueueConfig {
        max_parallel,
        max_rate,
        ffmpeg: ffmpeg(),
        ..Default::default()
    };
    // Wie `default_client`, nur ungeduldiger.
    let client = reqwest::Client::builder()
        .read_timeout(Duration::from_secs(1))
        .build()
        .unwrap();
    let m = DownloadManager::with_world(config, client, None, oerr_core::youth::release_ms, free);
    tokio::spawn(m.clone().run());
    m
}

async fn wait(m: &DownloadManager, secs: u64, f: impl Fn(&[Job]) -> bool) {
    for _ in 0..secs * 50 {
        if f(&m.snapshot()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let states: Vec<_> = m
        .snapshot()
        .into_iter()
        .map(|j| (j.spec.target, j.state))
        .collect();
    panic!("Zeitüberschreitung: {states:#?}");
}

fn all_done(jobs: &[Job]) -> bool {
    jobs.iter().all(|j| j.state == JobState::Completed)
}

/// Neue Aufträge während Download und Umcodierung stören die laufenden nicht und werden erledigt.
#[tokio::test]
async fn jobs_added_while_busy_are_processed() {
    if ffmpeg().is_none() {
        return;
    }
    let srv = server(|p, _| match p {
        "/slow" => Reply::Slow(data(1_500_000)),
        "/clip" => Reply::Full(clip()),
        _ => Reply::Full(data(50_000)),
    })
    .await;
    let d = dir("busy");
    let m = manager(2);
    let url = |p: &str| format!("{}{p}", srv.base);
    m.add(vec![
        spec(url("/slow"), d.join("slow.mp4")),
        converting(spec(url("/clip"), d.join("c1.mp4"))),
    ]);
    m.start();
    wait(&m, 10, |j| {
        j[0].state == JobState::Running && j[1].state == JobState::Converting
    })
    .await;
    m.add(vec![spec(url("/new1"), d.join("new1.mp4"))]);
    m.add(vec![
        spec(url("/new2"), d.join("new2.mp4")),
        converting(spec(url("/clip"), d.join("c2.mp4"))),
    ]);
    wait(&m, 60, all_done).await;
    assert_eq!(std::fs::read(d.join("slow.mp4")).unwrap(), data(1_500_000));
    assert_eq!(
        srv.hits("/slow"),
        1,
        "laufender Download nicht unterbrochen"
    );
    assert!(d.join("c1.mkv").exists() && d.join("c2.mkv").exists());
}

/// Ist das Netz länger weg, dürfen nicht alle Einträge endgültig scheitern.
#[tokio::test]
async fn long_outage_is_survived() {
    let srv = server(|_, _| Reply::Slow(data(600_000))).await;
    let d = dir("outage");
    let m = manager(2);
    let specs = (0..4).map(|i| spec(format!("{}/{i}", srv.base), d.join(format!("{i}.mp4"))));
    m.add(specs.collect());
    m.start();
    wait(&m, 10, |j| j[0].progress.downloaded > 100_000).await;
    srv.online.store(false, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(5)).await;
    srv.online.store(true, Ordering::SeqCst);
    wait(&m, 20, all_done).await;
    for i in 0..4 {
        assert_eq!(
            std::fs::read(d.join(format!("{i}.mp4"))).unwrap(),
            data(600_000)
        );
    }
}

/// Ein gestörter Eintrag gibt seinen Platz zwischen den Versuchen frei.
#[tokio::test]
async fn failing_job_lets_others_pass() {
    let srv = server(|p, _| match p {
        "/bad" => Reply::Status(503),
        _ => Reply::Full(data(10_000)),
    })
    .await;
    let d = dir("pass");
    let m = manager(1);
    m.add(vec![
        spec(format!("{}/bad", srv.base), d.join("bad.mp4")),
        spec(format!("{}/ok", srv.base), d.join("ok.mp4")),
    ]);
    m.start();
    wait(&m, 1, |j| j[1].state == JobState::Completed).await;
}

/// Bricht die Verbindung immer wieder ab, zählt der Fortschritt, nicht die Zahl der Abbrüche.
#[tokio::test]
async fn flaky_connection_completes() {
    let srv = server(|_, _| Reply::Cut(data(3_000_000), 300_000)).await;
    let d = dir("flaky");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 25, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), data(3_000_000));
}

/// Liegt am Ziel inzwischen eine fremde Datei, bleibt sie erhalten und die Sendung wird geladen.
#[tokio::test]
async fn foreign_file_before_start_is_kept() {
    let srv = server(|_, _| Reply::Full(data(10_000))).await;
    let d = dir("foreign");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    std::fs::write(d.join("v.mp4"), "fremd").unwrap();
    m.start();
    wait(&m, 10, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), b"fremd");
    let target = &m.snapshot()[0].spec.target;
    assert_eq!(std::fs::read(target).unwrap(), data(10_000), "{target:?}");
}

#[tokio::test]
async fn foreign_file_during_download_is_kept() {
    let srv = server(|_, _| Reply::Slow(data(600_000))).await;
    let d = dir("foreign2");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 10, |j| j[0].progress.downloaded > 100_000).await;
    std::fs::write(d.join("v.mp4"), "fremd").unwrap();
    wait(&m, 10, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), b"fremd");
    assert_eq!(
        std::fs::read(&m.snapshot()[0].spec.target).unwrap(),
        data(600_000)
    );
}

/// Die `.mkv` gibt es schon: Das Umcodieren weicht aus, statt nach getaner Arbeit zu scheitern.
#[tokio::test]
async fn existing_mkv_is_kept_and_conversion_finishes() {
    if ffmpeg().is_none() {
        return;
    }
    let srv = server(|_, _| Reply::Full(clip())).await;
    let d = dir("mkv");
    let m = manager(1);
    std::fs::write(d.join("v.mkv"), "fremd").unwrap();
    m.add(vec![converting(spec(
        format!("{}/v", srv.base),
        d.join("v.mp4"),
    ))]);
    m.start();
    wait(&m, 30, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mkv")).unwrap(), b"fremd");
    assert_eq!(m.snapshot()[0].spec.target, d.join("v (2).mkv"));
}

/// Abgebrochen, neu eingereiht, dann den alten fortgesetzt: beide Einträge haben dasselbe Ziel.
#[tokio::test]
async fn same_target_twice_does_not_mix() {
    let srv = server(|p, _| Reply::Slow(vec![if p == "/a" { 1 } else { 2 }; 600_000])).await;
    let d = dir("twice");
    let m = manager(2);
    m.add(vec![
        spec(format!("{}/a", srv.base), d.join("Film.mp4")),
        spec(format!("{}/b", srv.base), d.join("film.mp4")),
    ]);
    m.start();
    wait(&m, 20, all_done).await;
    let files: Vec<_> = m
        .snapshot()
        .iter()
        .map(|j| std::fs::read(&j.spec.target).unwrap())
        .collect();
    assert_eq!(files[0], vec![1; 600_000]);
    assert_eq!(files[1], vec![2; 600_000]);
}

/// Eine zu große Teildatei gehört nicht zu diesem Video und darf nicht als fertig gelten.
#[tokio::test]
async fn oversized_part_file_is_discarded() {
    let srv = server(|_, _| Reply::Full(data(10_000))).await;
    let d = dir("oversized");
    std::fs::write(part_path(&d.join("v.mp4")), vec![9; 20_000]).unwrap();
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 25, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), data(10_000));
}

/// Anmeldeseite eines WLANs statt des Videos: kein fertiger Download.
#[tokio::test]
async fn html_instead_of_video_is_retried() {
    let srv = server(|_, n| {
        if n < 3 {
            Reply::Html
        } else {
            Reply::Full(data(10_000))
        }
    })
    .await;
    let d = dir("html");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 25, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), data(10_000));
}

/// Zerlegt den Testclip in einen HLS-Stream (fMP4): Kopf und Segmente.
fn hls_parts(ffmpeg: &Path, d: &Path) -> (Vec<u8>, Vec<Vec<u8>>) {
    std::fs::write(d.join("clip.mp4"), clip()).unwrap();
    let ok = std::process::Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-i"])
        .arg(d.join("clip.mp4"))
        .args(["-c", "copy", "-movflags", "empty_moov+default_base_moof"])
        .args(["-frag_duration", "500000"])
        .arg(d.join("frag.mp4"))
        .status()
        .unwrap();
    assert!(ok.success());
    let raw = std::fs::read(d.join("frag.mp4")).unwrap();
    let (mut init, mut segments) = (Vec::new(), Vec::<Vec<u8>>::new());
    let mut at = 0;
    while at + 8 <= raw.len() {
        let len = u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        let chunk = &raw[at..at + len];
        match &raw[at + 4..at + 8] {
            b"moof" => segments.push(chunk.to_vec()),
            b"mdat" => segments.last_mut().unwrap().extend_from_slice(chunk),
            b"mfra" => {}
            _ => init.extend_from_slice(chunk),
        }
        at += len;
    }
    (init, segments)
}

/// HLS-Server; `fault` darf einzelne Segmentanfragen (Segment, wievielte Anfrage) stören.
async fn hls_server(
    d: &Path,
    ffmpeg: &Path,
    fault: impl Fn(usize, usize, &[u8]) -> Option<Reply> + Send + Sync + 'static,
) -> Server {
    let (init, segments) = hls_parts(ffmpeg, d);
    assert!(segments.len() >= 6, "{} Segmente", segments.len());
    let mut list = String::from(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"init.mp4\"\n",
    );
    for i in 0..segments.len() {
        list += &format!("#EXTINF:0.5,\ns{i}.m4s\n");
    }
    list += "#EXT-X-ENDLIST\n";
    server(move |p, n| match p {
        "/v.m3u8" => Reply::Full(list.clone().into_bytes()),
        "/init.mp4" => Reply::Full(init.clone()),
        _ => {
            let i: usize = p[2..].trim_end_matches(".m4s").parse().unwrap();
            fault(i, n, &segments[i]).unwrap_or_else(|| Reply::Full(segments[i].clone()))
        }
    })
    .await
}

fn hls_spec(srv: &Server, d: &Path) -> JobSpec {
    let mut s = spec(format!("{}/v.m3u8", srv.base), d.join("v.mp4"));
    s.variant.format = StreamFormat::Hls;
    s.item.duration_secs = Some(4);
    s
}

async fn hls_case(
    name: &str,
    secs: u64,
    fault: impl Fn(usize, usize, &[u8]) -> Option<Reply> + Send + Sync + 'static,
) {
    let Some(ffmpeg) = ffmpeg() else {
        return;
    };
    let d = dir(name);
    let mut files = Vec::new();
    let faulty = hls_server(&d, &ffmpeg, fault).await;
    let clean = hls_server(&d, &ffmpeg, |_, _, _| None).await;
    for (srv, name) in [(&clean, "clean"), (&faulty, "faulty")] {
        let d = d.join(name);
        let m = manager(1);
        m.add(vec![hls_spec(srv, &d)]);
        m.start();
        wait(&m, secs, all_done).await;
        files.push(std::fs::read(d.join("v.mp4")).unwrap());
    }
    assert!(files[0].len() > 50_000);
    assert!(files[0] == files[1], "Datei hat Lücken");
}

/// Fehlt ein Segment dauerhaft, scheitert der Eintrag sichtbar, statt „fertig“ zu melden.
#[tokio::test]
async fn hls_permanent_gap_is_reported() {
    let Some(ffmpeg) = ffmpeg() else {
        return;
    };
    let d = dir("hls-gap");
    let srv = hls_server(&d, &ffmpeg, |i, _, _| {
        (i == 3).then_some(Reply::Status(404))
    })
    .await;
    let m = manager(1);
    m.set_config(QueueConfig {
        max_retries: 1,
        ..m.config()
    });
    m.add(vec![hls_spec(&srv, &d)]);
    m.start();
    wait(&m, 20, |j| matches!(j[0].state, JobState::Failed { .. })).await;
    assert!(!d.join("v.mp4").exists());
}

#[tokio::test]
async fn hls_without_faults() {
    hls_case("hls-ok", 20, |_, _, _| None).await;
}

/// Ein einmal fehlendes Segment darf keine Lücke hinterlassen.
#[tokio::test]
async fn hls_missing_segment_is_not_skipped() {
    hls_case("hls-404", 20, |i, n, _| {
        (i == 3 && n <= 1).then_some(Reply::Status(404))
    })
    .await;
}

#[tokio::test]
async fn hls_truncated_segment_is_not_accepted() {
    hls_case("hls-cut", 20, |i, n, seg| {
        (i == 3 && n <= 1).then(|| Reply::Cut(seg.to_vec(), seg.len() / 2))
    })
    .await;
}

/// Fällt der Server mittendrin aus und kommt nach einem Neustart des Programms wieder, geht es beim
/// ersten fehlenden Segment weiter.
#[tokio::test]
async fn hls_continues_after_restart() {
    let Some(ffmpeg) = ffmpeg() else {
        return;
    };
    let d = dir("hls-resume");
    let broken = Arc::new(AtomicBool::new(true));
    let b = broken.clone();
    let srv = hls_server(&d, &ffmpeg, move |i, _, _| {
        (i >= 4 && b.load(Ordering::SeqCst)).then_some(Reply::Status(503))
    })
    .await;
    let clean = d.join("clean");
    let m = manager(1);
    m.add(vec![hls_spec(&srv, &d)]);
    m.start();
    wait(&m, 10, |j| j[0].last_error.is_some()).await;
    m.pause_all();
    wait(&m, 5, |j| j[0].state == JobState::Queued).await;
    let saved = m.snapshot();
    assert!(crate::http::part_size(&d.join("v.mp4")) > 10_000);

    broken.store(false, Ordering::SeqCst);
    let m = manager(1);
    m.restore(saved);
    m.start();
    wait(&m, 10, all_done).await;
    for i in 0..4 {
        assert_eq!(srv.hits(&format!("/s{i}.m4s")), 1, "Segment {i} nur einmal");
    }
    assert!(!d.join("v.mp4.parts").exists(), "aufgeräumt");

    let m = manager(1);
    m.add(vec![hls_spec(&srv, &clean)]);
    m.start();
    wait(&m, 10, all_done).await;
    let read = |d: &Path| std::fs::read(d.join("v.mp4")).unwrap();
    assert!(read(&d) == read(&clean), "gleich wie ohne Unterbrechung");
}

/// Wie ARTE: Bild und Ton getrennt, je eine Datei mit Bytebereichen.
#[tokio::test]
async fn hls_byte_ranges_with_separate_audio() {
    let Some(ffmpeg) = ffmpeg() else {
        return;
    };
    let d = dir("hls-range");
    let (init, segments) = hls_parts(&ffmpeg, &d);
    let mut file = init.clone();
    let mut list = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MAP:URI=\"all.mp4\",BYTERANGE=\"{}@0\"\n",
        init.len()
    );
    for s in &segments {
        list += &format!(
            "#EXTINF:0.5,\n#EXT-X-BYTERANGE:{}@{}\nall.mp4\n",
            s.len(),
            file.len()
        );
        file.extend_from_slice(s);
    }
    list += "#EXT-X-ENDLIST\n";
    let size = file.len() as u64;
    let master = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"de\",NAME=\"Deutsch\",URI=\"a.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=500000,RESOLUTION=640x360,AUDIO=\"a\"\nv360.m3u8\n";
    let srv = server(move |p, _| match p {
        "/v.m3u8" => Reply::Full(master.into()),
        "/v360.m3u8" | "/a.m3u8" => Reply::Full(list.clone().into_bytes()),
        _ => Reply::Full(file.clone()),
    })
    .await;
    let m = manager(1);
    m.add(vec![hls_spec(&srv, &d)]);
    let mut events = m.subscribe();
    m.start();
    wait(&m, 10, all_done).await;
    assert_eq!(srv.hits("/all.mp4"), 2, "je Spur eine Anfrage");
    let mut most = 0;
    while let Ok(e) = events.try_recv() {
        if let crate::QueueEvent::Progress { progress, .. } = e {
            // Am Ende steht dort die Größe der fertigen Datei.
            let known = progress.total == Some(2 * size) || progress.fraction == Some(1.0);
            assert!(known, "{progress:?}");
            most = most.max(progress.downloaded);
        }
    }
    assert!(most <= 2 * size);
    assert!(std::fs::metadata(d.join("v.mp4")).unwrap().len() > 50_000);
}

/// Antwortet der Server bei einem Segment nicht mehr, darf ffmpeg nicht ewig warten.
#[tokio::test]
async fn hls_stall_is_detected() {
    hls_case("hls-hang", 30, |i, n, _| {
        (i == 3 && n <= 1).then_some(Reply::Hang)
    })
    .await;
}

/// Endet das Zeitfenster, hält der laufende Download an und macht später weiter; „Jetzt laden“ geht vor.
#[tokio::test]
async fn schedule_pauses_running_downloads() {
    use chrono::Timelike;
    let srv = server(|_, _| Reply::Slow(data(1_500_000))).await;
    let d = dir("window");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 5, |j| j[0].progress.downloaded > 100_000).await;
    let hour = chrono::Local::now().hour();
    let closed = QueueConfig {
        schedule: Some(crate::schedule::Schedule {
            from: (hour + 12) % 24 * 60,
            to: (hour + 13) % 24 * 60,
            outside_rate: None,
        }),
        ..m.config()
    };
    m.set_config(closed);
    wait(&m, 5, |j| j[0].state == JobState::Queued).await;
    assert!(m.closed_until().is_some());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let job = m.snapshot().remove(0);
    assert_eq!(
        (&job.state, job.attempts),
        (&JobState::Queued, 0),
        "kein Fehler"
    );
    m.ignore_schedule();
    wait(&m, 10, all_done).await;
    assert_eq!(m.closed_until(), None);
    assert!(std::fs::read(d.join("v.mp4")).unwrap() == data(1_500_000));
}

/// Der Server nimmt Anfragen an, antwortet aber nicht.
#[tokio::test]
async fn silent_server_does_not_block() {
    let srv = server(|_, n| {
        if n == 1 {
            Reply::Hang
        } else {
            Reply::Full(data(10_000))
        }
    })
    .await;
    let d = dir("silent");
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 10, all_done).await;
}

/// Dauerhaft fehlende Sendung: wenige Versuche, dann „Fehler“; die übrigen laufen durch.
#[tokio::test]
async fn missing_video_gives_up_after_the_others() {
    let srv = server(|p, _| match p {
        "/gone" => Reply::Status(404),
        _ => Reply::Full(data(10_000)),
    })
    .await;
    let d = dir("gone");
    let m = manager(1);
    m.set_config(QueueConfig {
        max_retries: 1,
        ..m.config()
    });
    let specs = ["gone", "a", "b"].map(|n| spec(format!("{}/{n}", srv.base), d.join(n)));
    m.add(specs.into());
    m.start();
    wait(&m, 10, |j| matches!(j[0].state, JobState::Failed { .. })).await;
    assert!(
        m.snapshot()[1..]
            .iter()
            .all(|j| j.state == JobState::Completed)
    );
    assert_eq!(srv.hits("/gone"), 2);
}

/// Zielordner nicht beschreibbar (Platte voll oder abgezogen): warten, bis er wieder da ist.
#[tokio::test]
async fn unavailable_folder_is_retried() {
    let srv = server(|_, _| Reply::Full(data(10_000))).await;
    let d = dir("folder");
    let m = manager(1);
    // Eine Datei steht dort, wo der Ordner hin soll.
    std::fs::write(d.join("disk"), "").unwrap();
    m.add(vec![spec(format!("{}/v", srv.base), d.join("disk/v.mp4"))]);
    m.start();
    wait(&m, 10, |j| j[0].attempts >= 4).await;
    let job = &m.snapshot()[0];
    assert!(matches!(job.last_error, Some(crate::DownloadError::Io(_))));
    assert!(m.is_busy());
    std::fs::remove_file(d.join("disk")).unwrap();
    wait(&m, 20, all_done).await;
    assert!(!m.is_busy());
}

/// Scheitert das Umcodieren, laufen die anderen weiter und das Original bleibt.
#[tokio::test]
async fn broken_conversion_does_not_block_others() {
    if ffmpeg().is_none() {
        return;
    }
    let srv = server(|p, _| match p {
        "/broken" => Reply::Full(data(50_000)),
        _ => Reply::Full(clip()),
    })
    .await;
    let d = dir("broken");
    let m = manager(1);
    m.set_config(QueueConfig {
        max_retries: 1,
        ..m.config()
    });
    m.add(vec![
        converting(spec(format!("{}/broken", srv.base), d.join("x.mp4"))),
        converting(spec(format!("{}/ok", srv.base), d.join("y.mp4"))),
    ]);
    m.start();
    wait(&m, 30, |j| {
        matches!(j[0].state, JobState::Failed { .. }) && j[1].state == JobState::Completed
    })
    .await;
    assert_eq!(std::fs::read(d.join("x.mp4")).unwrap(), data(50_000));
    // „Erneut versuchen“ codiert nur noch einmal um, statt neu zu laden.
    let id = m.snapshot()[0].id;
    m.resume(&[id]);
    wait(&m, 30, |j| matches!(j[0].state, JobState::Failed { .. })).await;
    assert_eq!(srv.hits("/broken"), 1);
}

/// Programmabsturz mitten im Laden: Nach dem Neustart geht es an der Teildatei weiter.
#[tokio::test]
async fn restart_continues_at_the_part_file() {
    let srv = server(|_, _| Reply::Full(data(600_000))).await;
    let d = dir("restart");
    std::fs::write(part_path(&d.join("v.mp4")), &data(600_000)[..400_000]).unwrap();
    std::fs::write(d.join("w.mp4"), data(600_000)).unwrap();
    let running = |id, name: &str| Job {
        state: JobState::Running,
        ..Job::new(id, spec(format!("{}/{name}", srv.base), d.join(name)))
    };
    let m = manager(2);
    m.restore(vec![running(1, "v.mp4"), running(2, "w.mp4")]);
    m.start();
    wait(&m, 10, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), data(600_000));
    assert_eq!(srv.hits("/w.mp4"), 0, "war schon fertig geladen");
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
}

/// Einträge älterer Versionen (ohne die neuen Felder) bleiben lesbar.
#[test]
fn jobs_without_new_fields_load() {
    let mut json = serde_json::to_value(Job::new(1, spec("u".into(), "/x.mp4".into()))).unwrap();
    for k in ["retryAt", "lastError", "faults", "started"] {
        assert!(json.as_object_mut().unwrap().remove(k).is_some(), "{k}");
    }
    // Neu in 0.6.0
    assert!(json.as_object_mut().unwrap().remove("notBefore").is_some());
    let spec = json["spec"].as_object_mut().unwrap();
    assert!(spec.remove("wantSubtitle").is_some());
    let item = spec["item"].as_object_mut().unwrap();
    assert!(item.remove("restriction").is_some());
    assert!(serde_json::from_value::<Job>(json).is_ok());
}

/// Volle Platte: Der Download wartet und läuft weiter, sobald wieder Platz ist.
/// `OERR_SMALL_DISK` = Ordner auf einem leeren Datenträger mit 12 MB.
#[tokio::test]
#[ignore = "braucht einen kleinen Datenträger"]
async fn full_disk_is_survived() {
    let disk = PathBuf::from(std::env::var("OERR_SMALL_DISK").expect("OERR_SMALL_DISK"));
    let srv = server(|_, _| Reply::Full(data(4_000_000))).await;
    let ballast = disk.join("ballast");
    std::fs::write(&ballast, data(10_000_000)).unwrap();
    let m = manager(1);
    m.add(vec![spec(format!("{}/v", srv.base), disk.join("v.mp4"))]);
    m.start();
    wait(&m, 10, |j| j[0].attempts >= 3).await;
    let error = m.snapshot()[0].last_error.clone();
    assert!(
        matches!(error, Some(crate::DownloadError::Io(_))),
        "{error:?}"
    );
    std::fs::remove_file(&ballast).unwrap();
    wait(&m, 20, all_done).await;
    assert_eq!(std::fs::read(disk.join("v.mp4")).unwrap(), data(4_000_000));
}

/// Schnelles Pausieren und Fortsetzen startet keinen Eintrag doppelt und beschädigt nichts.
#[tokio::test(flavor = "multi_thread")]
async fn rapid_pause_and_resume_is_safe() {
    let srv = server(|_, _| Reply::Slow(data(1_000_000))).await;
    let d = dir("rapid");
    let m = manager(3);
    let specs = (0..3).map(|i| spec(format!("{}/{i}", srv.base), d.join(format!("{i}.mp4"))));
    let ids = m.add(specs.collect());
    m.start();
    for i in 0..60 {
        m.pause(&ids);
        m.resume(&ids);
        if i % 10 == 0 {
            m.pause_all();
            m.start();
        }
        tokio::time::sleep(Duration::from_millis(i % 7 * 5)).await;
    }
    wait(&m, 20, all_done).await;
    for i in 0..3 {
        assert!(std::fs::read(d.join(format!("{i}.mp4"))).unwrap() == data(1_000_000));
    }
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3);
}

/// Sender, der auf Nachfrage `answer(nummer der nachfrage, sendung)` liefert.
struct Sender<F> {
    asked: Arc<AtomicUsize>,
    answer: F,
}

impl<F> Refresher for Sender<F>
where
    F: Fn(usize, MediaItem) -> crate::Result<MediaItem> + Send + Sync,
{
    fn refresh<'a>(&'a self, item: &'a MediaItem) -> BoxFuture<'a, crate::Result<MediaItem>> {
        let n = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let answer = (self.answer)(n, item.clone());
        Box::pin(async move { answer })
    }
}

/// Legt die Antworten des Senders fest; liefert den Zähler der Nachfragen.
fn sender(
    m: &DownloadManager,
    answer: impl Fn(usize, MediaItem) -> crate::Result<MediaItem> + Send + Sync + 'static,
) -> Arc<AtomicUsize> {
    let asked = Arc::new(AtomicUsize::new(0));
    m.set_refresher(Arc::new(Sender {
        asked: asked.clone(),
        answer,
    }));
    asked
}

fn variant(url: &str) -> Variant {
    spec(url.into(), PathBuf::new()).variant
}

/// Eine vor dem Start abgelaufene Adresse wird erneuert, auch wenn der Sender erst nicht antwortet.
#[tokio::test]
async fn expired_url_is_renewed() {
    let srv = server(|p, _| match p {
        "/old" => Reply::Status(403),
        _ => Reply::Full(data(90_000)),
    })
    .await;
    let d = dir("expired");
    let m = manager(1);
    let new = format!("{}/new", srv.base);
    let asked = sender(&m, move |n, mut it| {
        if n == 1 {
            return Err(DownloadError::Network("weg".into()));
        }
        it.variants = vec![variant(&new)];
        Ok(it)
    });
    m.add(vec![spec(format!("{}/old", srv.base), d.join("v.mp4"))]);
    m.start();
    wait(&m, 10, all_done).await;
    assert_eq!(std::fs::read(d.join("v.mp4")).unwrap(), data(90_000));
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert!(m.snapshot()[0].spec.variant.url.ends_with("/new"));
}

/// Läuft die Adresse mittendrin ab, geht es mit der neuen an derselben Stelle weiter; zeigt sie auf
/// eine andere Datei, beginnt der Download von vorn.
#[tokio::test]
async fn url_expiring_midway_never_mixes_files() {
    let other: Vec<u8> = data(700_000).iter().map(|b| b ^ 0xff).collect();
    let body = other.clone();
    let srv = server(move |p, n| match p {
        "/a?t=1" | "/b?t=1" if n == 1 => Reply::Cut(data(700_000), 300_000),
        "/a?t=1" | "/b?t=1" => Reply::Status(403),
        "/a?t=2" => Reply::Full(data(700_000)),
        _ => Reply::Full(body.clone()),
    })
    .await;
    let d = dir("midway");
    let m = manager(2);
    let base = srv.base.clone();
    sender(&m, move |_, mut it| {
        let same = it.id.contains("/a");
        let path = if same { "/a?t=2" } else { "/c?t=2" };
        it.variants = vec![variant(&format!("{base}{path}"))];
        Ok(it)
    });
    m.add(vec![
        spec(format!("{}/a?t=1", srv.base), d.join("a.mp4")),
        spec(format!("{}/b?t=1", srv.base), d.join("b.mp4")),
    ]);
    m.start();
    wait(&m, 15, all_done).await;
    assert_eq!(std::fs::read(d.join("a.mp4")).unwrap(), data(700_000));
    assert_eq!(std::fs::read(d.join("b.mp4")).unwrap(), other);
}

/// Verschwundene Sendungen und Fassungen scheitern verständlich, statt etwas anderes zu laden.
#[tokio::test]
async fn removed_item_or_version_fails() {
    let srv = server(|p, _| match p {
        "/ad" => Reply::Full(data(1000)),
        _ => Reply::Status(404),
    })
    .await;
    let d = dir("removed");
    let m = manager(2);
    let mut config = m.config();
    config.max_retries = 0;
    m.set_config(config);
    let base = srv.base.clone();
    sender(&m, move |_, mut it| {
        if it.id.ends_with("/gone") {
            return Err(DownloadError::Gone);
        }
        let mut ad = variant(&format!("{base}/ad"));
        ad.kind = VariantKind::AudioDescription;
        it.variants = vec![ad];
        Ok(it)
    });
    m.add(vec![
        spec(format!("{}/gone", srv.base), d.join("gone.mp4")),
        spec(format!("{}/kind", srv.base), d.join("kind.mp4")),
    ]);
    m.start();
    let failed = |j: &Job| matches!(j.state, JobState::Failed { .. });
    wait(&m, 10, |j| j.iter().all(failed)).await;
    let jobs = m.snapshot();
    assert!(matches!(&jobs[0].state, JobState::Failed { error } if *error == DownloadError::Gone));
    assert_eq!(srv.hits("/ad"), 0);
}

/// Gesperrte Sendungen warten bis zur Freigabe, auch nach „Starten“ und „Fortsetzen“, ohne andere
/// aufzuhalten. Meldet der Sender die Sperre danach weiter, wird nicht geladen.
#[tokio::test]
async fn youth_protection_is_respected() {
    static OPEN_AT: AtomicU64 = AtomicU64::new(0);
    fn release(_: u32, now: u64) -> u64 {
        OPEN_AT.load(Ordering::SeqCst).max(now)
    }
    fn now() -> u64 {
        std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
    }
    let srv = server(|_, _| Reply::Full(data(50_000))).await;
    let d = dir("youth");
    let config = QueueConfig {
        max_parallel: 1,
        ..Default::default()
    };
    let m = DownloadManager::with_world(
        config,
        reqwest::Client::new(),
        None,
        release,
        crate::limit::free_space,
    );
    tokio::spawn(m.clone().run());
    let url = format!("{}/night", srv.base);
    let asked = sender(&m, move |_, mut it| {
        let still = it.id == "still";
        it.restriction = Some(Restriction::Age {
            age: 16,
            blocked: still,
        });
        it.variants = vec![variant(&url)];
        Ok(it)
    });
    let blocked = |id: &str| {
        // Ohne Adresse: Tagsüber nennt die ARD keine.
        let mut s = spec(String::new(), d.join(format!("{id}.mp4")));
        s.item.id = id.into();
        s.item.restriction = Some(Restriction::Age {
            age: 16,
            blocked: true,
        });
        s
    };
    let open = now() + 1500;
    OPEN_AT.store(open, Ordering::SeqCst);
    let mut ids = m.add(vec![blocked("night"), blocked("still")]);
    ids.extend(m.add(vec![spec(format!("{}/day", srv.base), d.join("day.mp4"))]));
    m.start();
    wait(&m, 1, |j| j[2].state == JobState::Completed).await;
    m.resume(&ids);
    m.start();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(now() < open, "Test zu langsam");
    assert_eq!(asked.load(Ordering::SeqCst), 0, "vor der Freigabe");
    assert_eq!(srv.hits("/night"), 0);

    wait(&m, 5, |j| {
        j[0].state == JobState::Completed && asked.load(Ordering::SeqCst) == 2
    })
    .await;
    assert!(now() >= open);
    assert_eq!(std::fs::read(d.join("night.mp4")).unwrap(), data(50_000));
    wait(&m, 2, |j| j[1].state == JobState::Queued).await;
    let still = &m.snapshot()[1];
    assert!(still.not_before.unwrap() > now() + 10_000, "später erneut");
    assert_eq!((still.attempts, srv.hits("/night")), (0, 1));
}

/// Gibt der Sender die Datei auch nach dem Erneuern nicht heraus, hilft eine andere derselben Fassung.
#[tokio::test]
async fn refused_file_is_replaced_by_same_version() {
    let srv = server(|p, _| match p {
        "/small" | "/ad" => Reply::Full(data(70_000)),
        _ => Reply::Status(403),
    })
    .await;
    let d = dir("refused");
    let m = manager(1);
    let mut s = spec(format!("{}/big", srv.base), d.join("v.mp4"));
    let mut ad = variant(&format!("{}/ad", srv.base));
    ad.kind = VariantKind::AudioDescription;
    let mut small = variant(&format!("{}/small", srv.base));
    small.quality = Quality::Normal;
    s.item.variants = vec![s.variant.clone(), ad, small];
    m.add(vec![s]);
    m.start();
    wait(&m, 5, all_done).await;
    assert_eq!((srv.hits("/small"), srv.hits("/ad")), (1, 0));
    assert_eq!(m.snapshot()[0].spec.variant.quality, Quality::Normal);
}

/// Zu wenig Platz: Der große Eintrag wartet, ohne etwas zu schreiben, kleinere laufen weiter.
#[tokio::test]
async fn small_files_overtake_when_space_is_short() {
    static FREE: AtomicU64 = AtomicU64::new(0);
    FREE.store(crate::limit::RESERVE + 1_000_000, Ordering::SeqCst);
    let srv =
        server(|path, _| Reply::Full(data(if path == "/big" { 2_000_000 } else { 200_000 }))).await;
    let d = dir("space");
    let m = manager_with(1, None, |_| Some(FREE.load(Ordering::SeqCst)));
    let job = |n: &str| spec(format!("{}/{n}", srv.base), d.join(format!("{n}.mp4")));
    m.add(vec![job("big"), job("a"), job("b")]);
    m.start();
    wait(&m, 10, |j| {
        j[1..].iter().all(|j| j.state == JobState::Completed)
    })
    .await;
    let big = m.snapshot()[0].clone();
    assert!(
        matches!(
            big.last_error,
            Some(DownloadError::Space {
                needed: 2_000_000,
                ..
            })
        ),
        "{big:?}"
    );
    assert!(!part_path(&d.join("big.mp4")).exists());
    FREE.store(crate::limit::RESERVE + 3_000_000, Ordering::SeqCst);
    wait(&m, 20, all_done).await;
}

/// Zwei Dateien passen einzeln, aber nicht zusammen: Sie laufen nacheinander.
#[tokio::test]
async fn running_downloads_count_as_used_space() {
    let srv = server(|_, _| Reply::Slow(data(600_000))).await;
    let d = dir("space-two");
    // Der Test tut so, als bliebe der freie Platz gleich.
    let m = manager_with(2, None, |_| Some(crate::limit::RESERVE + 700_000));
    let job = |n: &str| spec(format!("{}/{n}", srv.base), d.join(format!("{n}.mp4")));
    m.add(vec![job("a"), job("b")]);
    m.start();
    wait(&m, 10, |j| j.iter().any(|j| j.last_error.is_some())).await;
    wait(&m, 20, all_done).await;
}

/// Die Obergrenze gilt für alle zusammen und lässt sich im laufenden Betrieb aufheben.
#[tokio::test]
async fn rate_limit_is_shared() {
    let srv = server(|_, _| Reply::Full(data(1_000_000))).await;
    let d = dir("rate");
    let m = manager_with(2, Some(500_000), |_| None);
    let job = |n: &str| spec(format!("{}/{n}", srv.base), d.join(format!("{n}.mp4")));
    m.add(vec![job("a"), job("b")]);
    m.start();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let size = |n: &str| std::fs::metadata(part_path(&d.join(n))).map_or(0, |m| m.len());
    let loaded: u64 = m.snapshot().iter().map(|j| j.progress.downloaded).sum();
    assert!(loaded < 900_000, "{loaded} Bytes in einer Sekunde");
    assert!(size("a.mp4") < 1_000_000 && size("b.mp4") < 1_000_000);
    m.set_config(QueueConfig {
        max_parallel: 2,
        ..Default::default()
    });
    wait(&m, 3, all_done).await;
    assert_eq!(std::fs::read(d.join("a.mp4")).unwrap(), data(1_000_000));
}

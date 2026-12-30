//! Hält den Rechner wach, solange die Warteschlange arbeitet. Der Bildschirm darf ausgehen.

use std::time::Duration;

use oerr_downloader::DownloadManager;

/// Eigener Thread, weil Windows die Anforderung an den Thread bindet, der sie stellt.
pub fn while_busy(manager: DownloadManager) {
    std::thread::spawn(move || {
        let mut awake = None;
        let mut warned = false;
        loop {
            if !manager.is_busy() {
                awake = None;
            } else if awake.is_none() {
                let request = keepawake::Builder::default()
                    .idle(true)
                    .reason("Downloads laufen")
                    .app_name("oerr-dl")
                    .create();
                match request {
                    Ok(a) => awake = Some(a),
                    Err(e) if !warned => {
                        warned = true;
                        tracing::warn!("Ruhezustand lässt sich nicht verhindern: {e}");
                    }
                    Err(_) => {}
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// Prüft beim Betriebssystem nach, ob die Anforderung ankommt und wieder verschwindet.
    #[test]
    fn request_is_visible_to_the_system() {
        let active = || {
            let me = format!("pid {}(", std::process::id());
            let out = std::process::Command::new("/usr/bin/pmset")
                .args(["-g", "assertions"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.lines().any(|l| l.contains(&me))
        };
        let wait = |want: bool| {
            (0..100).any(|_| {
                std::thread::sleep(Duration::from_millis(100));
                active() == want
            })
        };
        let m = DownloadManager::new(Default::default(), Default::default(), None);
        while_busy(m.clone());
        assert!(!active());
        // Eingereiht und gestartet; ohne `run()` bleibt der Eintrag wartend.
        let spec = serde_json::json!({
            "item": {
                "id": "x", "provider": "zdf", "sender": "ZDF", "topic": "", "title": "x",
                "isSeries": false, "episode": {}, "description": "", "pageUrl": "",
                "subtitles": [], "isTrailer": false, "variants": [],
            },
            "variant": {
                "language": "deu", "kind": "normal", "quality": "hd", "height": null,
                "url": "http://127.0.0.1:9/", "format": "mp4",
            },
            "target": "/nirgends/x.mp4", "subtitle": null,
        });
        let ids = m.add(vec![serde_json::from_value(spec).unwrap()]);
        m.start();
        assert!(wait(true), "wach, solange etwas ansteht");
        m.remove(&ids);
        assert!(wait(false), "danach wieder frei");
    }
}

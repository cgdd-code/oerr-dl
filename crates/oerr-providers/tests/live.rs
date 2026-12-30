//! Wöchentlicher Test gegen die echten Sender (`.github/workflows/live.yml`): Suche, Auflösen und
//! Abruf des Videos. Sucht Sendungen, die es immer gibt, damit nichts durch Ablauf fehlschlägt.
//!
//! Von Hand: `cargo test -p oerr-providers --test live -- --ignored --nocapture`

use std::time::Duration;

use oerr_core::{MediaItem, Provider, Restriction, StreamFormat, Variant};
use oerr_providers::Registry;

/// Prüft die ersten Bytes: MP4-Kopf bzw. Playlist. `Ok(false)`, wenn der Server sie verweigert,
/// etwa außerhalb Deutschlands.
async fn plays(v: &Variant) -> Result<bool, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap();
    let mut resp = client.get(&v.url).send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if matches!(status, 403 | 451) {
        return Ok(false);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {status} für {}", v.url));
    }
    let start = resp.chunk().await.map_err(|e| e.to_string())?;
    let start = start.unwrap_or_default();
    let ok = match v.format {
        StreamFormat::Hls => start.starts_with(b"#EXTM3U"),
        _ => start.get(4..8) == Some(b"ftyp".as_slice()),
    };
    ok.then_some(true)
        .ok_or_else(|| format!("kein Video unter {}", v.url))
}

async fn check(provider: Provider, query: &str) {
    let registry = Registry::with_default_client();
    let api = registry.get(provider).expect("Sender ist angemeldet");
    let page = api.search(query, None).await.expect("Suche");
    assert!(!page.items.is_empty(), "keine Treffer für „{query}“");
    let playable = |it: &&MediaItem| !it.variants.is_empty() && it.restriction.is_none();
    let Some(found) = page.items.iter().find(playable) else {
        let region = |it: &MediaItem| it.restriction == Some(Restriction::Region);
        assert!(page.items.iter().any(region), "kein Treffer mit Video");
        println!("::notice::{provider:?}: alle Treffer an diesem Standort gesperrt");
        return;
    };
    let resolved = registry.resolve_url(&found.page_url).await;
    let resolved = resolved.unwrap_or_else(|e| panic!("{}: {e}", found.page_url));
    assert!(!resolved.items.is_empty(), "{} ist leer", found.page_url);

    for v in &found.variants {
        if plays(v).await.unwrap_or_else(|e| panic!("{e}")) {
            println!(
                "{provider:?}: „{}“ {:?} {:?}",
                found.title, v.format, v.quality
            );
            return;
        }
    }
    println!("::notice::{provider:?}: „{}“ verweigert", found.title);
}

macro_rules! live {
    ($($name:ident, $provider:ident, $query:literal;)*) => {$(
        #[tokio::test]
        #[ignore = "Netzwerk"]
        async fn $name() {
            check(Provider::$provider, $query).await;
        }
    )*};
}

live! {
    zdf, Zdf, "heute journal";
    ard, Ard, "tagesschau";
    arte, Arte, "Karambolage";
    dreisat, Dreisat, "nano";
    dw, Dw, "Deutschland";
    srf, Srf, "Tagesschau";
}

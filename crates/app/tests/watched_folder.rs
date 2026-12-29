//! The watched folder for .torrent files (#2738) in the real app, headless (nothing draws a
//! window there, as while MDM is hidden or minimized): files already there and files saved later
//! are added once each, with the folder's own settings, also over a restart.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use mdm_torrent::librqbit;

/// A deadlock breaker for waits on the app, never the time a check is about.
const STUCK: Duration = Duration::from_secs(120);

/// A program ended with the test, whatever happens.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn headless(root: &Path) -> Running {
    let data = root.join("data");
    let mut c = Command::new(env!("CARGO_BIN_EXE_misterdownloadmanager"));
    c.env("MDM_DATA_DIR", &data)
        .env("MDM_REMOTE", "off")
        .env("MDM_LOOPBACK_ONLY", "1")
        .env("MDM_OFFSCREEN", "1")
        .args(["--headless", "--data"])
        .arg(&data)
        .arg("--downloads")
        .arg(root.join("downloads"))
        .stdout(Stdio::null());
    Running(c.spawn().unwrap())
}

/// `what` until it holds, looked at often; whether it did.
fn until(mut what: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + STUCK;
    while !what() {
        if Instant::now() > end {
            return false;
        }
        // sleep-ok: a poll interval
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// A torrent of one small file named `name`: its info hash and its .torrent.
async fn torrent(root: &Path, name: &str) -> (String, Vec<u8>) {
    let file = root.join(name);
    std::fs::write(&file, name.repeat(5000)).unwrap();
    let made = librqbit::create_torrent(
        &file,
        librqbit::CreateTorrentOptions {
            name: Some(name),
            trackers: Vec::new(),
            piece_length: Some(16 << 10),
        },
        &librqbit::spawn_utils::BlockingSpawner::new(2),
    )
    .await
    .unwrap();
    (
        made.info_hash().as_string(),
        made.as_bytes().unwrap().to_vec(),
    )
}

/// The saved list's torrents: each one's hash, its status and where it goes.
fn rows(root: &Path) -> Vec<(String, String, String)> {
    let Ok(list) = std::fs::read(root.join("data").join("downloads.json")) else {
        return Vec::new();
    };
    let Ok(list) = serde_json::from_slice::<serde_json::Value>(&list) else {
        return Vec::new();
    };
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    list["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|i| {
                    (
                        text(&i["torrent"]["hash"]),
                        i["status"].to_string(),
                        text(&i["dest"]),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn the_watched_folder_adds_each_torrent_once_without_a_window() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let (watched, films) = (root.join("new torrents"), root.join("films"));
    for dir in [
        root.join("data"),
        root.join("downloads"),
        watched.clone(),
        films.clone(),
    ] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let (first, first_bytes) = torrent(root, "first film.mkv").await;
    let (second, second_bytes) = torrent(root, "second film.mkv").await;
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "torrent_dht": false, "torrent_lsd": false,
        "torrent_upnp": false, "torrent_incoming": false,
        "torrent_watch_dir": watched, "torrent_watch_quiet": true,
        "torrent_watch_save": films, "torrent_watch_later": true,
        "torrent_watch_after": "rename",
    });
    let list = serde_json::json!({
        "next_id": 1, "items": [], "version": 2, "settings": settings,
    });
    std::fs::write(root.join("data").join("downloads.json"), list.to_string()).unwrap();

    // One is there already, half of another too.
    std::fs::write(watched.join("first.torrent"), &first_bytes).unwrap();
    let half = second_bytes.len() / 2;
    std::fs::write(watched.join("second.torrent"), &second_bytes[..half]).unwrap();
    let app = headless(root);
    assert!(
        until(|| rows(root).len() == 1 && watched.join("first.torrent.added").exists()),
        "the first wasn't added: {:?}, {:?}",
        rows(root),
        names(&watched)
    );
    assert_eq!(
        rows(root)[0].0,
        first,
        "the half-copied file was left alone"
    );
    // The rest of it.
    std::fs::write(watched.join("second.torrent"), &second_bytes).unwrap();
    assert!(
        until(|| rows(root).len() == 2 && watched.join("second.torrent.added").exists()),
        "the second wasn't added: {:?}, {:?}",
        rows(root),
        names(&watched)
    );
    drop(app);

    // Started again, with a copy of the first: the list has it, so nothing is added.
    std::fs::write(watched.join("copy.torrent"), &first_bytes).unwrap();
    let app = headless(root);
    assert!(
        until(|| watched.join("copy.torrent.added").exists()),
        "the copy wasn't dealt with: {:?}",
        names(&watched)
    );
    drop(app);
    let list = rows(root);
    let hashes: BTreeSet<_> = list.iter().map(|r| r.0.clone()).collect();
    assert_eq!(list.len(), 2, "{list:?}");
    assert_eq!(hashes, BTreeSet::from([first, second]));
    for (_, status, dest) in &list {
        assert!(
            Path::new(dest).starts_with(&films),
            "saved in the folder's own Save to: {dest}"
        );
        assert!(status.contains("Queued"), "it waits: {status}");
    }
    assert_eq!(
        names(&watched),
        BTreeSet::from(["first", "second", "copy"].map(|n| format!("{n}.torrent.added")))
    );
}

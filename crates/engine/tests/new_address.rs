//! A download that goes on from a new address (Refresh download address, a link the browser hands
//! over, a redirect that leads elsewhere now) first makes sure the copy there is its own file.
//! When nothing the server says tells it, what is on the disk is compared with it: all of it up
//! to 8 MiB, places spread over it beyond that (`kept.rs`), where a copy that differs in a few
//! bytes only can still pass. Such a copy had passed whatever the size: the check before each part
//! looked at 64 bytes, and the finished file held parts of both.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::planner::SavedSegment;
use mdm_engine::state::{ResumeState, Validators, state_path};
use mdm_engine::{Destination, Download, Error, Options, Outcome, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MIB: u64 = 1 << 20;
/// The bytes each part re-reads before it goes on (`Options::verify_overlap`).
const OVERLAP: u64 = 64;
const PATIENCE: Duration = Duration::from_secs(60);
const DATED: &str = "Wed, 21 Oct 2015 07:20:00 GMT";
const DATED_LATER: &str = "Wed, 21 Oct 2015 07:21:00 GMT";

/// What a path of the server answers with.
#[derive(Clone, Default)]
struct Copy {
    data: Arc<Vec<u8>>,
    etag: Option<&'static str>,
    dated: Option<&'static str>,
    /// The whole file's digest (`x-oss-hash-crc64ecma`), on every answer.
    digest: Option<&'static str>,
    /// It answers a `Range` with the whole file.
    no_ranges: bool,
    /// It answers a part whatever `If-Range` says.
    ignores_if_range: bool,
    /// It redirects there instead.
    leads_to: Option<&'static str>,
    /// What it sends in all, over its answers: they then stand still until it is `gone`.
    budget: Option<u64>,
    /// Each answer's connection is closed after this many bytes of it.
    cut: Option<u64>,
    /// Its first answers wait this long: how many of them, and how long.
    late: Option<(usize, Duration)>,
    /// The first answer from here on, once the late ones are over, stands still for good after
    /// 64 KiB.
    stuck_from: Option<u64>,
    /// So many of its first answers are a 503.
    busy: usize,
    /// It answers 403 from now on, its answers under way cut.
    gone: bool,
    /// So many requests are answered, then 403 (a link that is good for a while only).
    uses: Option<u64>,
}

#[derive(Clone, Debug)]
struct Asked {
    path: String,
    /// `[from, to)` of a `Range`.
    range: Option<(u64, u64)>,
    status: u16,
}

#[derive(Default)]
struct Shared {
    copies: HashMap<String, Copy>,
    /// What `/go` leads to: each time a new link (`/link/0`, `/link/1`, ...) to the next of
    /// these, the last one from there on.
    links: Vec<Copy>,
    links_made: usize,
    log: Vec<Asked>,
    /// Answers it gives at once; more get a 503.
    limit: Option<usize>,
    answering: usize,
    /// When an answer stood still (`Copy::stuck_from`).
    stuck_at: Option<std::time::Instant>,
}

struct Server {
    port: u16,
    shared: Arc<Mutex<Shared>>,
}

impl Server {
    async fn start(copies: &[(&'static str, Copy)]) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::new(Mutex::new(Shared {
            copies: copies
                .iter()
                .map(|(p, c)| (p.to_string(), c.clone()))
                .collect(),
            ..Shared::default()
        }));
        let s = shared.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer_all(stream, s.clone()));
            }
        });
        Server { port, shared }
    }

    fn url(&self, path: &str) -> reqwest::Url {
        format!("http://127.0.0.1:{}{path}", self.port)
            .parse()
            .unwrap()
    }

    fn change(&self, path: &str, f: impl FnOnce(&mut Copy)) {
        f(self.shared.lock().unwrap().copies.get_mut(path).unwrap());
    }

    /// The parts asked of `path`, as answered.
    fn asked(&self, path: &str) -> Vec<Asked> {
        let log = &self.shared.lock().unwrap().log;
        log.iter().filter(|a| a.path == path).cloned().collect()
    }
}

/// One of the server's answers, counted until it ends.
struct Answering(Arc<Mutex<Shared>>);

impl Drop for Answering {
    fn drop(&mut self) {
        self.0.lock().unwrap().answering -= 1;
    }
}

async fn answer_all(mut stream: TcpStream, shared: Arc<Mutex<Shared>>) {
    let mut read = Vec::new();
    loop {
        let end = loop {
            if let Some(at) = read.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            let mut buf = [0; 4096];
            match stream.read(&mut buf).await {
                Ok(n) if n > 0 => read.extend_from_slice(&buf[..n]),
                _ => return,
            }
        };
        let head = String::from_utf8_lossy(&read[..end]).into_owned();
        read.drain(..end);
        if answer(&mut stream, &shared, &head).await.is_none() {
            return;
        }
    }
}

/// None: the connection is over.
async fn answer(stream: &mut TcpStream, shared: &Arc<Mutex<Shared>>, head: &str) -> Option<()> {
    let path = head.split(' ').nth(1)?.to_owned();
    let field = |name: &str| {
        head.lines().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
        })
    };
    let mut leads_to = None;
    let (copy, _answering, busy) = {
        let mut s = shared.lock().unwrap();
        s.answering += 1;
        let mut busy = s.limit.is_some_and(|n| s.answering > n);
        if path == "/go" && !s.links.is_empty() {
            let n = s.links_made;
            s.links_made += 1;
            let link = s.links[n.min(s.links.len() - 1)].clone();
            s.copies.insert(format!("/link/{n}"), link);
            leads_to = Some(format!("/link/{n}"));
        }
        let mut copy = s.copies.get(path.as_str()).cloned();
        if let Some(c) = &mut copy {
            c.gone |= c.uses == Some(0);
        }
        if let Some(c) = s.copies.get_mut(path.as_str()) {
            busy |= c.busy > 0;
            c.busy = c.busy.saturating_sub(1);
            c.uses = c.uses.map(|n| n.saturating_sub(1));
            if let Some((n, _)) = &mut c.late {
                *n = n.saturating_sub(1);
            }
        }
        (copy, Answering(shared.clone()), busy)
    };
    let size = copy.as_ref().map_or(0, |c| c.data.len() as u64);
    let range = field("range").and_then(|r| {
        let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
        let to = b.parse::<u64>().map_or(size, |b| (b + 1).min(size));
        Some((a.parse::<u64>().ok()?, to))
    });
    let holds = |c: &Copy| {
        c.ignores_if_range
            || field("if-range").is_none_or(|v| Some(&*v) == c.etag || Some(&*v) == c.dated)
    };
    let (status, part) = match &copy {
        _ if busy => (503, (0, 0)),
        _ if leads_to.is_some() => (302, (0, 0)),
        None => (404, (0, 0)),
        Some(c) if c.gone => (403, (0, 0)),
        Some(c) if c.leads_to.is_some() => (302, (0, 0)),
        Some(c) => match range {
            Some(r) if !c.no_ranges && holds(c) => (206, r),
            _ => (200, (0, size)),
        },
    };
    shared.lock().unwrap().log.push(Asked {
        path: path.clone(),
        range,
        status,
    });
    let late = copy.as_ref().and_then(|c| c.late).filter(|(n, _)| *n > 0);
    if let Some((_, wait)) = late {
        // sleep-ok: the server's slow answer
        tokio::time::sleep(wait).await;
    }
    let mut out = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nDate: Wed, 21 Oct 2026 07:20:00 GMT\r\n",
        part.1 - part.0
    );
    let copy = copy.unwrap_or_default();
    let leads_to = leads_to.or(copy.leads_to.map(str::to_owned));
    if let Some(to) = leads_to.filter(|_| status == 302) {
        out += &format!("Location: {to}\r\n");
    }
    if matches!(status, 200 | 206) {
        out += "Content-Type: application/octet-stream\r\n";
        if !copy.no_ranges {
            out += "Accept-Ranges: bytes\r\n";
        }
        if let Some(e) = copy.etag {
            out += &format!("ETag: {e}\r\n");
        }
        if let Some(d) = copy.dated {
            out += &format!("Last-Modified: {d}\r\n");
        }
        if let Some(d) = copy.digest {
            out += &format!("x-oss-hash-crc64ecma: {d}\r\n");
        }
    }
    if status == 206 {
        out += &format!("Content-Range: bytes {}-{}/{size}\r\n", part.0, part.1 - 1);
    }
    stream.write_all((out + "\r\n").as_bytes()).await.ok()?;
    let stuck =
        status == 206 && late.is_none() && copy.stuck_from.is_some_and(|at| part.0 >= at) && {
            let mut s = shared.lock().unwrap();
            let first = s.stuck_at.is_none();
            s.stuck_at.get_or_insert_with(std::time::Instant::now);
            first
        };
    let mut sent = 0;
    for piece in copy.data[part.0 as usize..part.1 as usize].chunks(64 << 10) {
        if stuck && sent > 0 {
            std::future::pending::<()>().await;
        }
        if copy.cut.is_some_and(|n| sent >= n) {
            return None;
        }
        // Its share of the budget, or a wait for its end.
        loop {
            {
                let mut s = shared.lock().unwrap();
                let c = s.copies.get_mut(path.as_str())?;
                if c.gone {
                    return None;
                }
                match &mut c.budget {
                    Some(left) if *left < piece.len() as u64 => {}
                    Some(left) => {
                        *left -= piece.len() as u64;
                        break;
                    }
                    None => break,
                }
            }
            // sleep-ok: a poll interval
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stream.write_all(piece).await.ok()?;
        sent += piece.len() as u64;
    }
    Some(())
}

/// The first copy: `size` bytes of the lab's generator.
fn first(size: u64) -> Arc<Vec<u8>> {
    let mut data = vec![0; size as usize];
    mdm_labserver::content::fill(7, 0, &mut data);
    Arc::new(data)
}

/// The second copy: the first with one byte of every MiB changed, half a MiB into it.
fn few_bytes_differ(of: &[u8]) -> Arc<Vec<u8>> {
    let mut data = of.to_vec();
    for at in (MIB as usize / 2..data.len()).step_by(MIB as usize) {
        data[at] ^= 0xff;
    }
    Arc::new(data)
}

/// The marks of the first copy's server.
fn ours(etag: Option<&str>, dated: Option<&str>) -> Validators {
    let date = Some("Wed, 21 Oct 2026 07:20:00 GMT");
    Validators::from_response(etag, dated, date, Some("127.0.0.1"))
}

fn plain(data: &Arc<Vec<u8>>) -> Copy {
    Copy {
        data: data.clone(),
        ..Copy::default()
    }
}

/// A download of `/old` stopped with `each` bytes of each of its 8 parts on the disk, under
/// `marks`, whose address was then changed to `/new`, as the app does it (`rewrite_state`).
struct Stopped {
    _dir: tempfile::TempDir,
    state: PathBuf,
    dest: PathBuf,
    saved: ResumeState,
}

fn stopped(s: &Server, data: &[u8], each: u64, marks: Validators) -> Stopped {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("big.bin");
    let size = data.len() as u64;
    let old = s.url("/old");
    let mut saved = ResumeState::new(old.clone(), old, dest.clone(), size, marks);
    let part = size / 8;
    saved.segments = (0..8)
        .map(|i| SavedSegment {
            start: i * part,
            cursor: i * part + each,
            end: (i + 1) * part,
        })
        .collect();
    let mut on_disk = vec![0; data.len()];
    for g in &saved.segments {
        let r = g.start as usize..g.cursor as usize;
        on_disk[r.clone()].copy_from_slice(&data[r]);
    }
    std::fs::write(mdm_engine::naming::part_path(&dest), on_disk).unwrap();
    let state = state_path(&dest);
    saved.write(&state).unwrap();
    let mut s2 = ResumeState::load(&state).unwrap();
    s2.url = s.url("/new");
    s2.final_url = s.url("/new");
    s2.write(&state).unwrap();
    Stopped {
        _dir: dir,
        state,
        dest,
        saved,
    }
}

impl Stopped {
    async fn resume(&self) -> (Result<Outcome, Error>, Vec<String>) {
        self.resume_over(8).await
    }

    async fn resume_over(&self, connections: u32) -> (Result<Outcome, Error>, Vec<String>) {
        ended(self.start(connections)).await
    }

    fn start(&self, connections: u32) -> Download {
        let opts = Options {
            max_connections: connections,
            retry_delay: Duration::from_millis(20),
            max_retries: 3,
            ..Options::default()
        };
        Download::resume(self.state.clone(), Default::default(), opts).unwrap()
    }

    /// The bytes that were saved are as they were.
    #[track_caller]
    fn untouched(&self, before: &[u8]) {
        assert!(self.part() == before, "the part file is as it was");
    }

    fn part(&self) -> Vec<u8> {
        std::fs::read(mdm_engine::naming::part_path(&self.dest)).unwrap()
    }

    /// Bytes asked of what the disk had, by the parts in `asked`.
    fn again(&self, asked: &[Asked]) -> u64 {
        asked.iter().map(|a| self.kept_in(a)).sum()
    }

    fn kept_in(&self, a: &Asked) -> u64 {
        let (from, to) = a.range.unwrap_or((0, self.saved.size));
        self.saved
            .segments
            .iter()
            .map(|g| to.min(g.cursor).saturating_sub(from.max(g.start)))
            .sum()
    }
}

async fn ended(dl: Download) -> (Result<Outcome, Error>, Vec<String>) {
    use mdm_engine::download::State;
    let events = tokio::time::timeout(PATIENCE, async {
        loop {
            let snap = dl.snapshot();
            if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
                break snap.events.iter().map(|e| e.text.clone()).collect();
            }
            // sleep-ok: a poll interval
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the download ends");
    (dl.wait().await, events)
}

/// How many MiB of `got` are the first copy's and how many the second's, by the byte they differ
/// in: what a mixed file is told by.
fn made_of(got: &[u8], a: &[u8], b: &[u8]) -> (usize, usize) {
    let at = (0..got.len()).filter(|i| a[*i] != b[*i]);
    at.fold((0, 0), |(x, y), i| {
        (
            x + usize::from(got[i] == a[i]),
            y + usize::from(got[i] == b[i]),
        )
    })
}

/// The copy is refused, nothing of it written.
#[track_caller]
fn refused(d: &Stopped, before: &[u8], r: Result<Outcome, Error>, log: &[String], b: &[u8]) {
    match r {
        Err(Error::FileChanged) => {}
        Err(e) => panic!("another error: {e}; {log:#?}"),
        Ok(o) => {
            let got = std::fs::read(&o.path).unwrap();
            let mut a = b.to_vec();
            for g in &d.saved.segments {
                let r = g.start as usize..g.cursor as usize;
                a[r.clone()].copy_from_slice(&before[r]);
            }
            panic!(
                "finished, its saved bytes that differ (old, new): {:?}; {log:#?}",
                made_of(&got, &a, b)
            );
        }
    }
    assert!(d.part() == before, "the part file is as it was");
    assert!(d.state.exists(), "kept, as any stopped download's");
}

/// The reproduction: 24 MiB, one byte of each MiB differs, 5.3 MB saved in 8 parts; no ETag, date
/// or digest from either. The bytes that differ are before and after each saved place, none in
/// the 64 bytes before it.
#[tokio::test]
async fn another_copy_that_differs_in_a_few_bytes_is_refused() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    let s = Server::start(&[("/old", plain(&a)), ("/new", plain(&b))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    for g in &d.saved.segments {
        let (from, at, to) = (g.start as usize, g.cursor as usize, g.end as usize);
        let same = at - OVERLAP as usize..at;
        assert!(a[from..at] != b[from..at] && a[at..to] != b[at..to]);
        assert!(a[same.clone()] == b[same]);
    }
    let before = d.part();
    let (r, log) = d.resume().await;
    refused(&d, &before, r, &log, &b);
}

/// The same with a state an earlier version wrote, which doesn't say where its bytes came from.
#[tokio::test]
async fn a_state_that_does_not_say_its_address_is_compared_too() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    let s = Server::start(&[("/old", plain(&a)), ("/new", plain(&b))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let text = std::fs::read(&d.state).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&text).unwrap();
    json.as_object_mut().unwrap().remove("bytes_from");
    std::fs::write(&d.state, serde_json::to_vec(&json).unwrap()).unwrap();
    let before = d.part();
    let (r, log) = d.resume().await;
    refused(&d, &before, r, &log, &b);
}

/// The same file at the new address goes on: what it had (5.3 MB) is asked again once, for the
/// comparison, and no more than each part's few bytes after it.
#[tokio::test]
async fn the_same_file_at_a_new_address_goes_on() {
    let a = first(24 * MIB);
    let s = Server::start(&[("/old", plain(&a)), ("/new", plain(&a))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let kept = d.saved.downloaded();
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    let asked = s.asked("/new");
    let compared: Vec<_> = asked.iter().filter(|x| d.kept_in(x) > OVERLAP).collect();
    let bytes: u64 = compared.iter().map(|x| d.kept_in(x)).sum();
    eprintln!(
        "compared {bytes} of {kept} saved bytes in {} requests",
        compared.len()
    );
    assert_eq!(bytes, kept, "each saved byte once: {compared:?}");
    assert_eq!(compared.len(), 8, "a request for each part: {compared:?}");
    assert!(s.asked("/old").is_empty(), "the old address isn't asked");
}

/// With much on the disk only places of it are compared: 4 MiB of 56 MiB, in 32 places.
#[tokio::test]
async fn a_big_download_is_compared_at_places_only() {
    let a = first(64 * MIB);
    let s = Server::start(&[("/old", plain(&a)), ("/new", plain(&a))]).await;
    let d = stopped(&s, &a, 7 * MIB, Validators::default());
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    let asked = s.asked("/new");
    let compared: Vec<_> = asked.iter().filter(|x| d.kept_in(x) > OVERLAP).collect();
    let bytes: u64 = compared.iter().map(|x| d.kept_in(x)).sum();
    eprintln!(
        "compared {bytes} of {} saved bytes in {} requests",
        d.saved.downloaded(),
        compared.len()
    );
    assert_eq!(bytes, 4 * MIB, "{compared:?}");
    // A place over the end of one part and the start of the next takes two requests.
    assert!((32..40).contains(&compared.len()), "{compared:?}");
}

/// Marks that say it is the same file: nothing is compared but each part's few bytes.
#[tokio::test]
async fn the_same_marks_at_a_new_address_cost_nothing() {
    let a = first(24 * MIB);
    let marked = |etag, dated| Copy {
        etag,
        dated,
        ..plain(&a)
    };
    for (etag, dated) in [(Some("\"v1\""), None), (None, Some(DATED))] {
        let s = Server::start(&[("/new", marked(etag, dated))]).await;
        let d = stopped(&s, &a, 700_000, ours(etag, dated));
        let (r, log) = d.resume().await;
        let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
        assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
        let asked = s.asked("/new");
        assert!(
            asked.iter().all(|x| d.kept_in(x) <= OVERLAP),
            "compared under {etag:?} {dated:?}: {asked:?}"
        );
    }
}

/// Other marks, or none any more: refused, whether the server heeds `If-Range` or not.
#[tokio::test]
async fn other_marks_never_mix_two_copies() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    for (etag, dated) in [
        (Some("\"v2\""), Some(DATED_LATER)),
        // The same date under two ETags: two copies, whatever the date.
        (Some("\"v2\""), Some(DATED)),
        (Some("W/\"v1\""), None),
        (None, None),
    ] {
        for ignores_if_range in [false, true] {
            let new = Copy {
                etag,
                dated,
                ignores_if_range,
                ..plain(&b)
            };
            let s = Server::start(&[("/new", new)]).await;
            let d = stopped(&s, &a, 700_000, ours(Some("\"v1\""), Some(DATED)));
            let before = d.part();
            let (r, mut log) = d.resume().await;
            log.push(format!(
                "{etag:?} {dated:?} ignores If-Range: {ignores_if_range}"
            ));
            refused(&d, &before, r, &log, &b);
        }
    }
}

/// Another file of the same size is refused at the first piece compared.
#[tokio::test]
async fn a_file_that_differs_everywhere_is_refused_at_once() {
    let a = first(24 * MIB);
    let b: Arc<Vec<u8>> = Arc::new(a.iter().map(|x| !x).collect());
    let s = Server::start(&[("/new", plain(&b))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let before = d.part();
    let (r, log) = d.resume().await;
    refused(&d, &before, r, &log, &b);
    let again = d.again(&s.asked("/new"));
    assert!(again <= MIB, "{again} bytes asked again");
}

/// A new address without ranges can't go on: it fails, and nothing of it is written.
#[tokio::test]
async fn a_new_address_without_ranges_is_never_mixed_in() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    let new = Copy {
        no_ranges: true,
        ..plain(&b)
    };
    let s = Server::start(&[("/new", new)]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let before = d.part();
    let (r, log) = d.resume().await;
    assert!(r.is_err(), "{log:#?}");
    assert!(d.part() == before, "the part file is as it was");
}

/// A server that allows one connection isn't a reason to refuse: the comparison takes one, and
/// waits its turn when refused.
#[tokio::test]
async fn a_server_that_allows_one_connection_still_goes_on() {
    let a = first(24 * MIB);
    let s = Server::start(&[("/new", plain(&a))]).await;
    s.shared.lock().unwrap().limit = Some(1);
    let d = stopped(&s, &a, 700_000, Validators::default());
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    let kept = d.saved.downloaded();
    let served: Vec<_> = s
        .asked("/new")
        .into_iter()
        .filter(|x| x.status == 206 && d.kept_in(x) > OVERLAP)
        .collect();
    assert_eq!(d.again(&served), kept, "compared once: {served:?}");
}

/// Resumed at the address its bytes came from, a download without marks asks nothing more than
/// before.
#[tokio::test]
async fn the_same_address_is_not_compared() {
    let a = first(24 * MIB);
    let s = Server::start(&[("/old", plain(&a))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    d.saved.write(&d.state).unwrap();
    let (r, log) = d.resume().await;
    r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    let asked = s.asked("/old");
    assert!(asked.iter().all(|x| d.kept_in(x) <= OVERLAP), "{asked:?}");
}

/// The digest of a copy that isn't told for the file yet is never taken for the file's: it would
/// make that copy pass by it, in this run or, saved, in the next one.
#[tokio::test]
async fn another_copys_digest_is_not_learned() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    for (connections, busy) in [(1, 0), (8, 0), (1, 1)] {
        let new = Copy {
            etag: Some("\"v2\""),
            dated: Some(DATED_LATER),
            digest: Some("222"),
            ignores_if_range: true,
            busy,
            ..plain(&b)
        };
        let s = Server::start(&[("/new", new)]).await;
        let d = stopped(&s, &a, 700_000, ours(Some("\"v1\""), Some(DATED)));
        let before = d.part();
        for run in 1..=2 {
            let (r, mut log) = d.resume_over(connections).await;
            log.push(format!(
                "run {run}, {connections} connections, {busy} busy answers"
            ));
            refused(&d, &before, r, &log, &b);
            let saved = ResumeState::load(&d.state).unwrap();
            assert!(
                saved.validators.digests.is_empty(),
                "{:?}; {log:#?}",
                saved.validators
            );
        }
    }
}

/// The new address redirects, and between two runs leads to another copy: where an answer came
/// from counts, not the address asked.
#[tokio::test]
async fn an_address_that_redirects_elsewhere_later_is_compared() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    let to = |path| Copy {
        leads_to: Some(path),
        ..Copy::default()
    };
    // The first run compares what it has, and gets on by a little before it stands still.
    let one = Copy {
        budget: Some(7 * MIB),
        ..plain(&a)
    };
    let s = Server::start(&[("/new", to("/one")), ("/one", one), ("/two", plain(&b))]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let dl = d.start(8);
    tokio::time::timeout(PATIENCE, async {
        while dl.snapshot().downloaded <= d.saved.downloaded() {
            // sleep-ok: a poll interval
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the first run gets on");
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(Error::Cancelled)));
    let before = d.part();
    // Led to the same place still, a run asks nothing it had again.
    let known = ResumeState::load(&d.state).unwrap();
    assert_eq!(
        known.final_url,
        s.url("/new"),
        "the address asked stays the user's"
    );
    s.change("/new", |c| c.leads_to = Some("/two"));
    let (r, log) = d.resume().await;
    match r {
        Err(Error::FileChanged) => d.untouched(&before),
        Err(e) => panic!("{e}: {log:#?}"),
        Ok(o) => {
            let got = std::fs::read(&o.path).unwrap();
            panic!("mixed (old, new): {:?}; {log:#?}", made_of(&got, &a, &b));
        }
    }
}

/// Where every answer is cut short, sooner than a piece of the comparison is long, the same file
/// goes on all the same: what arrived is compared and not asked again.
#[tokio::test]
async fn answers_cut_short_are_compared_as_far_as_they_came() {
    let a = first(24 * MIB);
    let new = Copy {
        cut: Some(128 << 10),
        ..plain(&a)
    };
    let s = Server::start(&[("/new", new)]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    // Of a copy that differs, nothing is written then either.
    let b = few_bytes_differ(&a);
    s.change("/new", |c| c.data = b.clone());
    let d = stopped(&s, &a, 700_000, Validators::default());
    let before = d.part();
    let (r, log) = d.resume().await;
    refused(&d, &before, r, &log, &b);
}

/// The longest this test's thread stood still: the server and the download both run on it.
struct Pauses(Arc<Mutex<Duration>>, tokio::task::JoinHandle<()>);

impl Pauses {
    fn watch() -> Pauses {
        let longest = Arc::new(Mutex::new(Duration::ZERO));
        let seen = longest.clone();
        let task = tokio::spawn(async move {
            let tick = Duration::from_millis(20);
            loop {
                let last = std::time::Instant::now();
                // sleep-ok: the clock itself
                tokio::time::sleep(tick).await;
                let mut longest = seen.lock().unwrap();
                *longest = longest.max(last.elapsed().saturating_sub(tick));
            }
        });
        Pauses(longest, task)
    }

    fn longest(self) -> Duration {
        self.1.abort();
        *self.0.lock().unwrap()
    }
}

/// The time the comparison takes isn't the server's answer time: a connection that stands still
/// after it is noticed as soon as in any resume (about 2 s; it took over 12 s here).
#[tokio::test]
async fn a_slow_comparison_does_not_hide_a_stalled_connection() {
    let a = first(24 * MIB);
    let new = Copy {
        late: Some((8, Duration::from_millis(400))),
        stuck_from: Some(21 * MIB),
        ..plain(&a)
    };
    let s = Server::start(&[("/new", new)]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    let pauses = Pauses::watch();
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    let stuck = s.shared.lock().unwrap().stuck_at.expect("one stood still");
    let took = stuck.elapsed();
    // A computer that stands still as the connection's first bytes come (a busy build machine)
    // looks like that connection's own pace, and MDM waits four times its longest pause.
    let paused = pauses.longest();
    assert!(
        took < Duration::from_secs(9) + paused * 5,
        "taken over after {took:?}, the computer's longest pause {paused:?}: {log:#?}"
    );
}

/// Over FTP, from a server whose date doesn't tell the file (none saved): compared too, on a
/// session or two, not a new login for each place.
#[tokio::test]
async fn an_ftp_address_is_compared_on_the_sessions_it_has() {
    use mdm_labserver::ftp::{FtpConfig, FtpServer};
    let a = first(32 * MIB);
    let here = "127.0.0.1:0".parse().unwrap();
    let ftp = FtpServer::start(here, FtpConfig::default()).await.unwrap();
    let web = Server::start(&[]).await;
    for (seed, same) in [(7, true), (8, false)] {
        let d = stopped(&web, &a, 3 * MIB, Validators::default());
        let mut state = ResumeState::load(&d.state).unwrap();
        state.url = ftp
            .url(&format!("/gen/32M/s{seed}/new.bin"))
            .parse()
            .unwrap();
        state.final_url = state.url.clone();
        state.write(&d.state).unwrap();
        let before = d.part();
        let sessions = ftp.sessions();
        let (r, log) = d.resume_over(2).await;
        let sessions = ftp.sessions() - sessions;
        if same {
            let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
            assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
        } else {
            assert!(matches!(r, Err(Error::FileChanged)), "{log:#?}");
            d.untouched(&before);
        }
        assert!(sessions <= 6, "{sessions} sessions (logins): {log:#?}");
    }
}

/// The address a redirect led to stops working while the download runs, and the redirect leads to
/// another address now, by itself: the copy there is compared as well.
#[tokio::test]
async fn a_redirect_that_leads_elsewhere_midway_is_compared() {
    let a = first(24 * MIB);
    let b = few_bytes_differ(&a);
    for same in [true, false] {
        // It stands still after 6 MiB, over 4 connections at most: whatever the machine's pace, a
        // byte that differs is among them, and the end isn't.
        let old = Copy {
            budget: Some(6 * MIB),
            ..plain(&a)
        };
        let go = Copy {
            leads_to: Some("/old"),
            ..Copy::default()
        };
        let new = plain(if same { &a } else { &b });
        let s = Server::start(&[("/go", go), ("/old", old), ("/new", new)]).await;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("big.bin");
        let dl = Download::start(
            Request {
                url: s.url("/go"),
                headers: Default::default(),
                dest: Destination::File(dest.clone()),
            },
            Options {
                max_connections: 4,
                retry_delay: Duration::from_millis(20),
                ..Options::default()
            },
        );
        let part = mdm_engine::naming::part_path(&dest);
        let differs_on_disk = || {
            std::fs::read(&part).is_ok_and(|got| {
                let mut at = (0..24).map(|i| i * MIB as usize + MIB as usize / 2);
                at.any(|i| got.get(i..i + 64) == Some(&a[i..i + 64]))
            })
        };
        tokio::time::timeout(PATIENCE, async {
            while !differs_on_disk() {
                // sleep-ok: a poll interval
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("a byte that differs is on the disk");
        s.change("/go", |c| c.leads_to = Some("/new"));
        s.change("/old", |c| c.gone = true);
        let (r, log) = ended(dl).await;
        match (same, r) {
            (true, r) => {
                let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
                assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
            }
            (false, Err(Error::FileChanged)) => assert!(!dest.exists()),
            (false, Err(e)) => panic!("{e}: {log:#?}"),
            (false, Ok(o)) => {
                let got = std::fs::read(&o.path).unwrap();
                panic!("mixed (old, new): {:?}; {log:#?}", made_of(&got, &a, &b));
            }
        }
    }
}

/// `d` goes on from links that `/go` hands out, one after another, the next when one has ended.
fn from_links(s: &Server, d: &Stopped, links: Vec<Copy>) {
    s.shared.lock().unwrap().links = links;
    let mut state = ResumeState::load(&d.state).unwrap();
    state.url = s.url("/go");
    state.final_url = s.url("/ended");
    state.write(&d.state).unwrap();
}

/// Links that each end before what is on the disk is compared, to one copy that says so by its
/// ETag: the comparison goes on over them, and nothing is compared twice.
#[tokio::test]
async fn a_comparison_goes_on_over_links_that_end() {
    let a = first(24 * MIB);
    let link = Copy {
        etag: Some("\"v2\""),
        uses: Some(4),
        ..plain(&a)
    };
    let s = Server::start(&[]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    from_links(&s, &d, vec![link]);
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
    let asked = s.shared.lock().unwrap().log.clone();
    let compared: Vec<_> = asked
        .iter()
        .filter(|x| x.status == 206 && d.kept_in(x) > OVERLAP)
        .collect();
    let bytes: u64 = compared.iter().map(|x| d.kept_in(x)).sum();
    assert_eq!(
        bytes,
        d.saved.downloaded(),
        "each saved byte once: {compared:?}"
    );
}

/// Links good for a few requests each, whose refusals come before their answers: a connection
/// refused by a fresh one waits for the others' answers from it, and the next link is asked for.
#[tokio::test]
async fn a_refusal_quicker_than_the_answers_is_no_dead_link() {
    let a = first(24 * MIB);
    let link = Copy {
        etag: Some("\"v2\""),
        uses: Some(4),
        late: Some((4, Duration::from_millis(200))),
        ..plain(&a)
    };
    let s = Server::start(&[]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    from_links(&s, &d, vec![link]);
    let (r, log) = d.resume().await;
    let out = r.unwrap_or_else(|e| panic!("{e}: {log:#?}"));
    assert!(std::fs::read(&out.path).unwrap() == *a, "the file is whole");
}

/// Links that each end before what is on the disk is compared, and nothing says they lead to one
/// copy: the download ends, saying that the address is the trouble, and nothing is written.
#[tokio::test]
async fn links_that_all_end_too_soon_end_the_download() {
    let a = first(24 * MIB);
    let link = Copy {
        uses: Some(4),
        ..plain(&a)
    };
    let s = Server::start(&[]).await;
    let d = stopped(&s, &a, 700_000, Validators::default());
    from_links(&s, &d, vec![link]);
    let before = d.part();
    let (r, log) = d.resume().await;
    match r {
        Err(Error::LinkExpired) => {}
        Err(e) => panic!("another error: {e}; {log:#?}"),
        Ok(_) => panic!("finished without a whole comparison; {log:#?}"),
    }
    d.untouched(&before);
    let links = s.shared.lock().unwrap().links_made;
    assert!(links <= 8, "{links} links asked for: {log:#?}");
}

/// Whatever the links' lives, marks and copies: the download ends, whole or with a reason, and
/// no byte of another copy is on the disk.
#[tokio::test]
async fn links_that_end_never_mix_two_copies_nor_go_round_for_ever() {
    const A: Leads = Leads { other: false };
    const B: Leads = Leads { other: true };
    let a = first(6 * MIB);
    // The other copy differs in the first part's saved bytes, and in what every part misses:
    // whoever compares only the later parts with it takes it for the first.
    let mut b = a.to_vec();
    b[1000] ^= 0xff;
    for part in (0..b.len()).step_by(b.len() / 8) {
        b[part + 500_000] ^= 0xff;
    }
    let b = Arc::new(b);
    let mut finished = 0;
    for order in [&[A][..], &[A, B], &[A, A, B], &[A, B, A]] {
        for marks in ["none", "ETag", "date", "ETag of each link"] {
            for uses in [2, 3, 5, 12] {
                let links: Vec<Copy> = order
                    .iter()
                    .enumerate()
                    .map(|(i, to)| {
                        let mut c = plain(if to.other { &b } else { &a });
                        c.uses = Some(uses);
                        match marks {
                            "ETag" => c.etag = Some(if to.other { "\"b\"" } else { "\"a\"" }),
                            "date" => c.dated = Some(if to.other { DATED_LATER } else { DATED }),
                            "none" => {}
                            _ => c.etag = Some(["\"0\"", "\"1\"", "\"2\""][i]),
                        }
                        c
                    })
                    .collect();
                let s = Server::start(&[]).await;
                let d = stopped(&s, &a, 200_000, Validators::default());
                from_links(&s, &d, links);
                let (r, log) = d.resume().await;
                let case = format!("{order:?}, marks: {marks}, {uses} uses: {log:#?}");
                let got = match &r {
                    Ok(o) => std::fs::read(&o.path).unwrap(),
                    Err(_) => d.part(),
                };
                let (_, of_b) = made_of(&got, &a, &b);
                assert_eq!(of_b, 0, "bytes of the other copy written; {case}");
                match r {
                    Ok(_) => {
                        assert!(got == *a, "the file is whole; {case}");
                        finished += 1;
                    }
                    Err(Error::LinkExpired | Error::FileChanged) => {}
                    Err(e) => panic!("another error: {e}; {case}"),
                }
            }
        }
    }
    assert!(finished > 0, "some of them finish");
}

/// Whether a link leads to the other copy.
#[derive(Clone, Copy, Debug)]
struct Leads {
    other: bool,
}

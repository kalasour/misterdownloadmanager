# Fork customizations

This fork (https://github.com/kalasour/misterdownloadmanager) follows the original project,
https://github.com/anefzaoui/misterdownloadmanager ("upstream"). This file lists everything the
fork changes compared with upstream, so the changes can be checked again after every upstream
update.

- Fork point: upstream commit `87cf289f` (0.5.x line).
- Last upstream release tag merged: `v0.6.1`. Upstream `main` since then was also merged
  through `d891c2226` (merge commit `b6ba55307`, 2026-12-29). No newer release tag than
  `v0.6.1` yet.
- List the fork's own commits with: `git log --oneline --no-merges v0.6.1..main` (use the
  latest merged upstream tag).
- Show everything the fork changes against that release: `git diff v0.6.1 main --stat`.

Keep this file up to date: when a change to the fork adds, renames or removes something listed
here, update this file in the same commit.

## Summary

| # | Feature | Parts touched | Commits |
|---|---------|---------------|---------|
| 1 | HLS segments disguised as images (fake PNG/JPEG headers) are repaired | tools crate, labserver | ab96b24e, 44af6b35, 6581dede, merge of v0.6.0 |
| 2 | Videos from embedded players: tab title as the name, the tab's page saved and shown | extension, nmhost, ipc, app | 32987e5a, f378a289, d46c672c, merge of v0.6.0 |
| 3 | Streams from the toolbar's media list and right-clicked .m3u8 links also keep the tab's page | extension, nmhost/app tests | 643e23b8, merge of v0.6.0 |
| 4 | Ad-gated players: newest stream after unlock (no page refresh) | extension | 50086d1b9 |

Changelog lines for these live in `changes/fork-hls-fake-image-headers.md`,
`changes/fork-embed-source-page.md` and `changes/fork-newest-stream.md` (upstream's `changes/`
system; never edit CHANGELOG.md).

---

## 1. HLS repair for segments with fake image headers

### What it does
Some sites (seen on TikTok's image CDN and similar hosts) disguise HLS video segments as images:
each MPEG-TS segment starts with a fake PNG or JPEG header (about 70 bytes) and is served as
`image/png` / `image/jpeg`. Joined as they are, the junk sits at every segment
boundary and the saved video is corrupted or won't play.

Since 0.6.0 upstream downloads HLS pieces with MDM's own engine (`crates/tools/src/pieces.rs`)
and hands the joined file to yt-dlp for its fix-up; yt-dlp downloads a stream itself only in the
cases `streams::Helper` lists. The fork repairs both ways:
- **Engine (usual case):** each piece that starts like an image (PNG, JPEG, GIF, BMP signature) is
  joined from its first MPEG-TS sync byte (or fMP4 box), so the joined file is a clean stream and
  yt-dlp's fix-up works on any ffmpeg.
- **After the download (engine or yt-dlp):** `repair_hls_if_needed` runs on the finished
  file, but only when it starts with an image's header (`disguised`; a clean join or any other
  file is left to upstream's handling): strips junk at every segment boundary, remuxes with `ffmpeg -f mpegts -i … -c copy -movflags +faststart`
  (works on ffmpeg 7/8/9), keeps the repaired `.ts` if the remux fails or no ffmpeg is found,
  and logs "Repaired TS file: removed N bytes …".
- **ffmpeg < 9** (6581dede): older ffprobe reads a PNG+TS join as `png_pipe`, so yt-dlp left
  it under the final `.mp4` name; such a file is sniffed, renamed to `.ts`, repaired and
  remuxed back to the original name.

### Commits
- ab96b24e Fix corrupted HLS downloads when segments have fake image headers
- 44af6b35 Fix HLS downloads with fake image headers at segment boundaries
- 6581dede Fix HLS repair for PNG+TS joins saved as .mp4 by yt-dlp on ffmpeg < 9
- merge of v0.6.0: engine port (`strip_disguise` in `Joiner::catch_up`); the after-download repair and `content_ext` now act only on data that starts like an image; `--keep-video` dropped (not needed: the engine joins HLS itself, and the repair works on the finished file). Before the merge, the wider TS sniffing also made a real MP4 with a TS-like run be named `.ts`.

### Files, functions and fields
- `crates/tools/src/segments.rs` (fork-only module, `pub mod segments;` in `crates/tools/src/lib.rs`):
  `find_ts_sync`, `find_fmp4_start`, `strip_disguise` (engine pieces; only for data that starts like an image, searches the first 64 KB), `strip_fake_header`, `strip_fake_header_owned`, `repair_ts_file`.
- `crates/tools/src/pieces.rs`: `Joiner::catch_up` strips each piece with `segments::strip_disguise` before writing it to the part file.
- `crates/tools/src/video.rs`:
  - `content_ext`: also returns `"ts"` for TS data behind a fake image header (`segments::strip_disguise`, so a real MP4 whose bytes hold a TS-like run is never taken for TS).
  - `attempt`: calls `repair_hls_if_needed(&video, progress, ours)` after the download succeeded (engine or yt-dlp), before the subtitle checks.
  - `repair_hls_if_needed` (returns at once unless `disguised(video)` or `disguised(<stem>.ts)`), `disguised`, `find_ffmpeg_from_path` (`FFMPEG_PATH` env var, then `which::which("ffmpeg")`), `remux_ts_to_mp4`.
- `crates/labserver/src/server.rs`, `streams.rs` (test server only): routes `/hls-png/…` and `/hls-jpeg/…`; functions `fake_png_header`, `fake_jpeg_header`, `hls_png_file`, `hls_jpeg_file`, `hls_png_master`, `hls_jpeg_master`.
- `docs/video.md`: troubleshooting bullet "Video file is corrupted or won't play".

### New dependencies
- `which = "7.0.0"` in `crates/tools/Cargo.toml` (pulls in `env_home` and `winsafe`; Cargo.lock).

### Tests that guard it
- `crates/tools/src/segments.rs`: `strip_disguise_only_takes_an_images_header_off`, `detects_valid_ts_stream_with_no_prefix`, `strips_fake_png_header_from_ts`, `strips_fake_jpeg_header_from_ts`, `finds_fmp4_ftyp_box`, `returns_original_for_unrecognized_data`, `owned_version_works_correctly`, `repairs_ts_file_with_fake_headers_at_segment_boundaries`, `repair_does_nothing_to_clean_ts_file`, `repair_handles_junk_in_middle_of_stream`.
- `crates/tools/src/pieces.rs`: `pieces_disguised_as_images_are_joined_without_their_headers`.
- `crates/tools/src/video.rs`: `only_a_join_disguised_as_an_image_is_repaired`.
- `crates/tools/tests/hls_fake_headers.rs`: `hls_with_fake_png_headers_produces_clean_ts`, `hls_with_fake_jpeg_headers_produces_clean_ts`, `raw_png_ts_join_named_mp4_with_no_ts_present`.

### How to verify after an upstream merge
- [ ] `grep -n 'pub mod segments' crates/tools/src/lib.rs` still finds the module.
- [ ] `grep -n 'strip_disguise' crates/tools/src/pieces.rs` shows the call where pieces are joined (if upstream renamed `Joiner`, find where piece files are read and appended).
- [ ] `grep -n 'repair_hls_if_needed' crates/tools/src/video.rs` shows the function and its call on the success path after the download.
- [ ] Check whether upstream now handles disguised segments itself (search for `png`, `image header`, `disguis`); if so, compare and drop ours.
- [ ] `cargo test -p mdm-tools disguis` (the three fork tests), `cargo test -p mdm-tools segments` and `cargo test -p mdm-tools --test hls_fake_headers` pass, and upstream's `--test fake_ytdlp` still passes (it checks a stream's file is named for what it holds).
- [ ] Manual: download a stream known to use fake image headers; the `.mp4` plays to the end.

---

## 2. Embedded-player videos: tab title as the name, the tab's page saved and shown

### What it does
When a video plays in an embedded player (an iframe such as `player.example/embed/…` inside
`site.example/watch/…`):
- the download is named after the **browser tab's title** (not "embed");
- the tab's page address is sent as `sourcePage` and stored on the download as `source_page`;
- the download's **Address** stays the temporary embed/stream link, and the tab's page is shown as
  the page it was obtained from: File Properties' "The web page from which this file was
  obtained:" line, the phone's "Source page" row and the preview pane (all read `Item::web_page`);
- the Referer stays the player's page, because stream servers check it;
- a `sourcePage` that isn't `http(s)://` is dropped by the native host; an older
  extension that sends none works as before.

Upstream 0.6.0 also started naming framed players' videos after the tab's title (`shownTitle`
in background.js, and `Video::page_titled` for yt-dlp's generic readers, upstream #1351). The
fork keeps its own app rule on top: with a `source_page`, the tab's title wins even when
yt-dlp has a site reader for the player (upstream keeps that reader's title).

Covered entry points: the floating Download video button, its quality menu (look-up), the
right-click "Download video" menu on a player (and feature 3's two).

### Commits
- 32987e5a Fix video downloads from embedded iframe players to use tab title
- f378a289 Fix quality menu source_page: set top-level Command.source_page for context
- d46c672c Fix app build and keep source page and tab title for embedded quality-menu downloads
- merge of v0.6.0: Properties row replaced by `Item::web_page`; extension naming left to upstream's `shownTitle`.

### Files, functions and fields
- **Extension** `extension/background.js`:
  - `videoTarget(m, page, sender)`: `inFrame` (`sender.frameId !== 0` or tab URL ≠ page) → `sourcePage: tab.url`. The title is upstream's `shownTitle(m, page, sender)`.
  - `videoLookup(m, page, sender)` and `pageMessage(m, sender)`: forward `v.sourcePage`.
  - context-menu handler (`ext.contextMenus.onClicked`), player branch: `inFrame` → `sourcePage: info.pageUrl` in the `download("video", …)` call.
- **Native host** `crates/nmhost/src/main.rs`:
  - `struct Message` and `struct LookupAsk`: field `source_page` (JSON `sourcePage`).
  - `video_command`: copies an http(s) `source_page` into `mdm_ipc::Command`.
  - `menu_command` (`MenuAsk::Lookup`): `source_page` both in `VideoLookup` and at the top level of `Command` (beside upstream's `page_url`).
- **IPC** `crates/ipc/src/lib.rs`: `Command.source_page` and `VideoLookup.source_page` (serde `sourcePage`), both `Option<String>`, default, skipped when None. `docs/automation-api.schema.json` is generated from them (`MDM_WRITE_SCHEMA=1 cargo test -p mdm-ipc schema`).
- **App** `crates/app/src`:
  - `model.rs`: `Item.source_page` (serde default, skipped when None); `Item::new` sets None; `Item::web_page` returns it first when set.
  - `app.rs` `add_video`: `let source_page = add.context.source_page.clone();` before `push_item`, then `item.source_page = source_page;`.
  - `videolookup.rs` `context_of`: `source_page: ask.source_page.clone().or_else(|| cmd.source_page.clone())`.
  - `videodlg.rs` `page_title`: the tab's title wins when `v.page_titled || context.source_page.is_some() || named_after_address(..)`.
  - `properties.rs`: no fork change since 0.6.0 (it shows `item.web_page()`).

### New dependencies
None.

### Tests that guard it
- ipc: `tests::the_quality_menus_requests_want_answers` in `crates/ipc/src/lib.rs` (asserts `source_page` default, camelCase `sourcePage`, omitted when None, `Command.source_page` round-trip).
- nmhost: `lookup_from_embed_with_source_page`.
- app: `videolookup::tests::lookup_from_embed_includes_source_page`, `videodlg::tests::an_embeds_stream_is_named_after_the_tab`, `model::tests::an_embeds_video_shows_the_tabs_page_as_its_web_page`.
- extension: `tools/extension/test.mjs`, the framed video-lookup assertion (`sourcePage: "https://blog.test/post"`).

### How to verify after an upstream merge
- [ ] `git grep -n -i 'source_page\|sourcePage' -- crates extension` shows the field in ipc `Command`/`VideoLookup`, nmhost `Message`/`LookupAsk`/`video_command`/`menu_command`, app `Item`/`web_page`/`add_video`/`context_of`/`page_title`, and background.js.
- [ ] Every place in background.js that sends `video: true` (now `download("video", …)`) or `videoLookup` for a frame's video also sends `sourcePage`: `grep -n 'video: true\|videoLookup: {' extension/background.js`.
- [ ] Properties still shows `item.web_page()` for the "web page" line (if upstream changes that, re-add the source page there).
- [ ] `cargo test -p mdm-ipc -p mdm-nmhost`, `cargo test -p mdm-app source_page embed` and `node tools/extension/test.mjs` pass.
- [ ] Manual: on a page with an embedded player, use the floating button, the quality menu and right-click → Download video. The file is named after the tab; Properties shows the embed link as Address and the tab's URL as the web page.

---

## 3. Media list and right-clicked .m3u8 links keep the source page

### What it does
Two more ways of downloading a stream from an embedded player send `sourcePage` (the tab's
URL) and are named after the tab's title:
- the toolbar popup's **Media on this page** list (a stream sniffed from a player's frame);
- right-clicking a link to an `.m3u8`/`.mpd` manifest inside a player's frame (the
  frame's page is then the page and the tab's the Referer).

### Commits
- 643e23b8 Keep the tab's title and source page for streams from embedded players in the media list and right-click menu
- merge of v0.6.0: ported onto upstream's `download("video", …)` / `streamContext` calls.

### Files, functions and fields
- `extension/background.js`:
  - `mediaDownload(tabId, url)`: `sourcePage: tab.url` when the frame's page isn't the tab's (http/https only), beside upstream's `streamContext` and `subs`.
  - context-menu handler, `MANIFEST.test(url)` branch: `info.frameUrl` as page, `referrer`/`sourcePage: info.pageUrl` when in a frame.
- `crates/nmhost/src/main.rs`, `crates/app/src/videodlg.rs`: tests only.
- `tools/extension/test.mjs`: assertions.

### New dependencies
None.

### Tests that guard it
- nmhost: `a_sniffed_stream_from_an_embed_keeps_its_source_page`.
- app: `videodlg::tests::an_embeds_stream_is_named_after_the_tab`.
- extension (`tools/extension/test.mjs`): "a framed manifest's link: the frame's page, the tab's as source page and name", "the tab's own link: its page, no source page apart", "the tab's own stream: no source page apart from its page", "the tab's page as the source page, its title the name".

### How to verify after an upstream merge
- [ ] `grep -n sourcePage extension/background.js` shows it in `mediaDownload`, both context-menu branches, `videoTarget`, `videoLookup` and `pageMessage`.
- [ ] `node tools/extension/test.mjs` passes.
- [ ] Manual: on a page with an embedded HLS player, play it, open the toolbar button → Media on this page → download the stream; name = tab title, Properties shows the tab's page.

---

## 4. Ad-gated players: newest stream after unlock + Refresh links

### What it does
Some embedded players (VOE / voe.sx and mirrors such as `brittanytotalunder.com`, often in a
cross-origin iframe on a host site) do not give the real content URL at first. They load a
placeholder or ad stream; after the user opens ads in new tabs (or presses play), they fetch the
real HLS `.m3u8` / `.mp4`. Upstream remembered the **first** stream each frame loaded, and the
real request is often attributed to a **different frameId** than the player iframe, so the button
kept the old URL until a page refresh.

The fork:
- **`STREAM_REPLACE_MS` (1500) / `streamChoice` / `streamOf`:** same-frame burst → first wins
  (#3244); later unlock → newest. **Cross-frame:** if the tab's newest stream arrived more than
  `STREAM_REPLACE_MS` after this frame's choice, prefer the tab's (VOE iframe vs top-frame fetch).
- **`streamOver`:** when several players / duration matching runs, also considers other frames and
  prefers a newer same-length match after unlock.
- **`capMedia` / `mediaList`:** keep first+newest per frame; list streams newest first.
- **`video.js`:** clear `pageStreamAt` on `loadstart`; `__mdmClearMediaCaches` for refresh.
- **Refresh links (manual):** popup button `popup_media_refresh` and menu item **Refresh video
  link** (`video_refresh_link`, under Download best). `mediaRefresh` / `collectFrameMedia` clear
  the tab's recorded media, clear content-script caches, re-read `performance` resources,
  `<video>`/`<source>`, and scraped `.m3u8`/`.mpd` in all frames, then refresh the list / look-up.

### Commits
- 50086d1b9 Prefer newest stream after ad-gated unlock; media list newest first
- (this commit) Cross-frame newest + Refresh links (popup and video menu)

### Files, functions and fields
- `extension/background.js`: `STREAM_REPLACE_MS`, `streamChoice`, `streamOf`, `streamOver`,
  `capMedia`, `mediaList`, `collectFrameMedia`, `mediaRefresh`; messages `media-refresh`.
- `extension/video.js`: `onLoadStart`, `__mdmClearMediaCaches`, menu `data-act="refresh"`.
- `extension/popup.html` / `popup.js` / `popup.css`: Refresh links button.
- `extension/_locales/*/messages.json`: `popup_media_refresh`, `popup_media_refresh_done`,
  `video_refresh_link`.
- `tools/extension/test.mjs`: unlock, burst, list order, cross-frame, refresh re-collect.

### New dependencies
None.

### Tests that guard it
- `tools/extension/test.mjs`: newest after unlock; first in burst; media list newest first;
  cross-frame unlock; Refresh links resets and re-collects; #3244 unchanged.

### How to verify after an upstream merge
- [ ] `grep -n 'STREAM_REPLACE_MS\|streamChoice\|cross-frame' extension/background.js` shows
  burst-vs-unlock and tab-wide fallback.
- [ ] `grep -n 'mediaRefresh\|collectFrameMedia\|media-refresh' extension/background.js`.
- [ ] `grep -n 'data-act="refresh"\|video_refresh_link\|__mdmClearMediaCaches' extension/video.js`.
- [ ] `grep -n 'media-refresh\|popup_media_refresh' extension/popup.html extension/popup.js`.
- [ ] Check whether upstream fixed the same bug; if so, compare and drop or rebase ours.
- [ ] `node tools/extension/test.mjs` passes.
- [ ] Manual: VOE/mirror embed after ads — auto newest or **Refresh video link** / **Refresh
  links** without reloading the page; menu header updates; Media list newest first.

---

## Updating from upstream

Do **not** use the installed app's "Update now" button or the browser store's extension: both
install the official build, and every customization above disappears.

1. Add upstream once and fetch its releases:
   ```
   git remote add upstream https://github.com/anefzaoui/misterdownloadmanager.git
   git fetch upstream --tags
   ```
2. Merge the release tag into a branch, not straight into main:
   ```
   git switch -c merge-X.Y.Z main
   git merge vX.Y.Z
   ```
3. Resolve conflicts so both upstream's change and the fork's feature survive. Go through every
   "How to verify after an upstream merge" checklist above even for files without conflicts:
   upstream may have moved code, added new download paths that also need `sourcePage`, or
   built something similar itself. Changelog: take upstream's CHANGELOG.md; the fork's lines stay
   in `changes/fork-*.md`.
4. Regenerate generated files and run the tests:
   ```
   MDM_WRITE_SCHEMA=1 cargo test -p mdm-ipc schema
   cargo fmt --all -- --check
   cargo test -p mdm-ipc -p mdm-nmhost -p mdm-tools -p mdm-app
   cargo clippy -p mdm-ipc -p mdm-nmhost -p mdm-tools -p mdm-app --all-targets
   node tools/extension/test.mjs
   ```
5. Update this file if paths, functions or tests changed, then merge the branch into main and push.
6. On the computer that runs MDM:
   - pull, rebuild the app and the native host (`cargo build --release`);
   - quit any installed MDM (including the menu bar / tray icon) so only the rebuilt one runs;
   - run the rebuilt `misterdownloadmanager-nmhost --register` so the browser starts the new native host;
   - in `chrome://extensions` (Developer mode on), reload the unpacked extension from this repo's `extension/` folder, and turn off any Web Store copy;
   - start a fresh download to test (older items keep what they had).

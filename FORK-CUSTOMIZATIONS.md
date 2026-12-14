# Fork customizations

This fork (https://github.com/kalasour/misterdownloadmanager) follows the original project,
https://github.com/anefzaoui/misterdownloadmanager ("upstream"). This file lists everything the
fork changes compared with upstream, so the changes can be checked again after every upstream
update.

- Fork point: upstream commit `87cf289f` (0.5.x line).
- List the fork's own commits with: `git log --oneline upstream/main..main` (or
  `git log 87cf289f..main` before the first upstream merge).

Keep this file up to date: when a change to the fork adds, renames or removes something listed
here, update this file in the same commit.

## Summary

| # | Feature | Parts touched | Commits |
|---|---------|---------------|---------|
| 1 | HLS segments disguised as images (fake PNG/JPEG headers) are repaired | tools crate, labserver | ab96b24e, 44af6b35, 6581dede |
| 2 | Videos from embedded players are named after the tab title, and the tab's page is saved and shown as "Source page" | extension, nmhost, ipc, app | 32987e5a, f378a289, d46c672c |
| 3 | Streams from the toolbar's media list and right-clicked .m3u8 links also keep the tab title and source page | extension, nmhost, app tests | 643e23b8 |

---

## 1. HLS repair for segments with fake image headers

### What it does
Some sites (seen on TikTok's image CDN and similar hosts) disguise HLS video segments as images:
each MPEG-TS segment starts with a fake PNG or JPEG header (about 70 bytes) and is served as
`image/png` / `image/jpeg`. yt-dlp joins the segments as they are, so the
junk ends up at every segment boundary and the saved video is corrupted or won't play.

With this change MDM:
- keeps yt-dlp's intermediate `.ts` file for HLS formats (`--keep-video`),
- strips the junk before the first TS sync byte (0x47) of every segment boundary,
- remuxes the clean TS to MP4 with `ffmpeg -f mpegts -i … -c copy -movflags +faststart`
  (forcing the input format works on ffmpeg 7/8 as well as 9),
- if the remux fails or no ffmpeg is found, keeps the repaired `.ts` (plays in VLC/mpv),
- writes notes in the download's log ("Repaired TS file: removed N bytes …", "Remuxed repaired TS to MP4").

ffmpeg < 9 case (commit 6581dede): older ffprobe reads the joined file as `png_pipe`,
so yt-dlp skips its own fix-up and leaves the raw PNG+TS join under the final `.mp4`
name with no `.ts` beside it. MDM now sniffs the first 8 KB of an `.mp4`/`.m4a`;
if it is really TS, it renames it to `.ts`, repairs it, and the remuxed MP4 takes the
original name back.

### Commits
- ab96b24e Fix corrupted HLS downloads when segments have fake image headers
- 44af6b35 Fix HLS downloads with fake image headers at segment boundaries
- 6581dede Fix HLS repair for PNG+TS joins saved as .mp4 by yt-dlp on ffmpeg < 9

### Files, functions and fields
- `crates/tools/src/segments.rs` (new module, `pub mod segments;` in `crates/tools/src/lib.rs`):
  `find_ts_sync`, `find_fmp4_start`, `strip_fake_header`, `strip_fake_header_owned`, `repair_ts_file`.
- `crates/tools/src/video.rs`:
  - `content_ext`: also returns `"ts"` for TS data behind a fake header.
  - `attempt`: calls `repair_hls_if_needed(&video, progress, ours)` after yt-dlp finishes, before subtitle checks.
  - new `repair_hls_if_needed`, `find_ffmpeg_from_path` (uses `FFMPEG_PATH` env var, then `which::which("ffmpeg")`), `remux_ts_to_mp4`.
  - `VideoJob` argument builder: pushes `--keep-video` when the format contains `hls`/`m3u8` and an ffmpeg is known; ffmpeg path comes from the `--ffmpeg-location` in `ours`.
- `crates/labserver/src/server.rs` and `streams.rs` (test server only): routes
  `/hls-png/master.m3u8`, `/hls-png/{track}/{file}`, `/hls-jpeg/master.m3u8`, `/hls-jpeg/{track}/{file}`;
  functions `fake_png_header`, `fake_jpeg_header`, `hls_png_file`, `hls_jpeg_file`, `hls_png_master`, `hls_jpeg_master`.
- `docs/video.md`: troubleshooting bullet "Video file is corrupted or won't play".

### New dependencies
- `which = "7.0.0"` in `crates/tools/Cargo.toml`, which pulls in `env_home` and `winsafe` (Cargo.lock).

### Tests that guard it
- Unit tests in `crates/tools/src/segments.rs`: `detects_valid_ts_stream_with_no_prefix`, `strips_fake_png_header_from_ts`, `strips_fake_jpeg_header_from_ts`, `finds_fmp4_ftyp_box`, `returns_original_for_unrecognized_data`, `owned_version_works_correctly`, `repairs_ts_file_with_fake_headers_at_segment_boundaries`, `repair_does_nothing_to_clean_ts_file`, `repair_handles_junk_in_middle_of_stream`.
- Integration tests in `crates/tools/tests/hls_fake_headers.rs`: `hls_with_fake_png_headers_produces_clean_ts`, `hls_with_fake_jpeg_headers_produces_clean_ts`, `raw_png_ts_join_named_mp4_with_no_ts_present`.

### How to verify after an upstream merge
- [ ] `grep -n 'pub mod segments' crates/tools/src/lib.rs` still finds the module.
- [ ] `grep -n 'repair_hls_if_needed' crates/tools/src/video.rs` shows the function **and** its call in the code that runs after yt-dlp finishes (upstream may have renamed `attempt`; the call must still be on the success path).
- [ ] `grep -n 'keep-video' crates/tools/src/video.rs` still finds our `--keep-video` push for HLS formats.
- [ ] `content_ext` still has the "fake headers prepended" branch.
- [ ] `cargo test -p mdm-tools segments` and `cargo test -p mdm-tools --test hls_fake_headers` pass.
- [ ] Manual: download a stream known to use fake image headers; the saved `.mp4` plays from start to end and the item's log shows "Repaired TS file".

---

## 2. Embedded-player videos: tab title as the name, source page saved and shown

### What it does
When a video plays in an embedded player (an iframe such as `player.example/embed/…` inside
`site.example/watch/…`), upstream named the download after the iframe's title, usually
"embed". With this change:
- the download is named after the **browser tab's title**;
- the tab's page address is sent along as `sourcePage` and stored on the download as `source_page`;
- **File Properties** shows a "Source page:" row (only when there is one), in addition to the
  normal address row, which still holds the temporary embed/stream link;
- the Referer stays the embed (player) page, because stream servers check it;
- a `sourcePage` that isn't `http(s)://` is dropped by the native host;
- an older extension that sends no `sourcePage` still works as before.

Covered entry points (extension): the floating "Download video" button, its quality menu
(look-up), and the right-click "Download video" menu on a player.

### Commits
- 32987e5a Fix video downloads from embedded iframe players to use tab title
- f378a289 Fix quality menu source_page: set top-level Command.source_page for context
- d46c672c Fix app build and keep source page and tab title for embedded quality-menu downloads

### Files, functions and fields
- **Extension** `extension/background.js`:
  - `videoTarget(m, page, sender)`: computes `inFrame` (`sender.frameId !== 0` or tab URL ≠ page), uses `tab.title` as `title` when in a frame (unless a post/feed), adds `sourcePage: tab.url`.
  - `videoLookup(m, page, sender)` and `pageMessage(m, sender)`: forward `v.sourcePage`.
  - context-menu handler (`ext.contextMenus.onClicked`, player branch): `inFrame` → `sourcePage: info.pageUrl`.
- **Native host** `crates/nmhost/src/main.rs`:
  - `struct Message`: field `source_page` (JSON `sourcePage`).
  - `struct LookupAsk`: field `source_page`.
  - `video_command`: copies `source_page` (only http/https) into `mdm_ipc::Command`.
  - `menu_command` (`MenuAsk::Lookup`): puts `source_page` both in `VideoLookup` and at the top level of `Command`.
- **IPC** `crates/ipc/src/lib.rs`:
  - `Command.source_page: Option<String>` (serde default, skipped when None).
  - `VideoLookup.source_page: Option<String>` (serde `rename = "sourcePage"`, default, skipped when None).
  - `docs/automation-api.schema.json`: both fields documented.
- **App** `crates/app/src`:
  - `model.rs`: `Item.source_page: Option<String>` (serde default, skipped when None); `Item::new` sets `None`.
  - `app.rs` (`add_video` path, around `push_item`): `let source_page = add.context.source_page.clone();` then `item.source_page = source_page;`.
  - `videolookup.rs` `context_of`: `source_page: ask.source_page.clone().or_else(|| cmd.source_page.clone())`.
  - `videodlg.rs` `page_title`: the tab title wins when `context.source_page.is_some()` (as well as upstream's `named_after_address` rule).
  - `properties.rs`: the "Source page:" row; the Login/Password/debrid/separator/Last try/error rows below it move down when it is shown.
  - `i18n/en.tsv`: string `Source page:`.
- `CHANGELOG.md`: a "Fixed" line.

### New dependencies
None.

### Tests that guard it
- ipc: `crates/ipc/src/lib.rs` – the video-lookup round-trip test (asserts `source_page` default, camelCase `sourcePage`, omitted when None, and `Command.source_page` round-trip).
- nmhost: `lookup_from_embed_with_source_page`.
- app: `videolookup::tests::lookup_from_embed_includes_source_page`, `videodlg::tests::an_embeds_stream_is_named_after_the_tab`.
- extension: `tools/extension/test.mjs` – the framed video-lookup assertion (`sourcePage: "https://blog.test/post"`).

### How to verify after an upstream merge
- [ ] `git grep -n -i 'source_page\|sourcePage' -- crates extension` shows the field in ipc `Command` and `VideoLookup`, nmhost `Message`/`LookupAsk`/`video_command`/`menu_command`, app `Item`, `context_of`, `page_title`, `properties.rs`, the place where the app creates the item for a video download, and background.js.
- [ ] Every place in background.js that sends `video: true` or `videoLookup` for a frame's video also sends `sourcePage` (new upstream entry points need it too).
- [ ] `cargo test -p mdm-ipc -p mdm-nmhost` and `cargo test -p mdm-app embed` / `source_page` pass; `node tools/extension/test.mjs` passes.
- [ ] Manual: on a page with an embedded player, use the floating button, the quality menu and right-click → Download video. Each file is named after the tab title; Properties shows the embed link **and** "Source page: <tab URL>".

---

## 3. Media list and right-clicked .m3u8 links keep the source page

### What it does
Two more ways of downloading a stream from an embedded player lost the tab's page:
- the toolbar popup's **Media on this page** list (a stream sniffed from a player's frame);
- right-clicking a link to an `.m3u8`/`.mpd` manifest inside a player's frame.

Both now send `sourcePage` (the tab URL) and use the tab title for the name; the
right-click case also uses the frame's page as the page/Referer. The app's Download video window
names such a stream after the tab title (`page_title` rule from feature 2).

### Commits
- 643e23b8 Keep the tab's title and source page for streams from embedded players in the media list and right-click menu

### Files, functions and fields
- `extension/background.js`:
  - `mediaDownload(tabId, url)`: adds `sourcePage: tab.url` when the frame's page isn't the tab's (http/https only).
  - context-menu handler, `MANIFEST.test(url)` branch: uses `info.frameUrl` as page, adds `referrer`/`sourcePage: info.pageUrl` when in a frame.
  - player branch: refactored to an `inFrame` flag.
- `crates/nmhost/src/main.rs`: test only.
- `crates/app/src/videodlg.rs`: test only.
- `tools/extension/test.mjs`: new assertions.

### New dependencies
None.

### Tests that guard it
- nmhost: `a_sniffed_stream_from_an_embed_keeps_its_source_page`.
- app: `videodlg::tests::an_embeds_stream_is_named_after_the_tab`.
- extension (`tools/extension/test.mjs`): "a framed manifest's link: the frame's page, the tab's as source page and name", "the tab's own link: its page, no source page apart", "the tab's own stream: no source page apart from its page", "the tab's page as the source page, its title the name" (in "media list: a frame's stream goes with the frame's page").

### How to verify after an upstream merge
- [ ] `grep -n sourcePage extension/background.js` shows it in `mediaDownload` and both context-menu branches.
- [ ] `node tools/extension/test.mjs` passes.
- [ ] Manual: on a page with an embedded HLS player, play the video, open the toolbar button → Media on this page → download the stream. Also right-click an .m3u8 link inside the player frame if the site has one. Name = tab title; Properties shows "Source page".

---

## Updating from upstream

Do **not** use the installed app's "Update now" button or the browser store's extension: both
install the official build and every customization above disappears.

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
3. Resolve conflicts so both upstream's change and the fork's feature survive. Go through the
   "How to verify after an upstream merge" checklists above even for files without conflicts:
   upstream may have moved code, or added new download paths that also need `sourcePage`.
4. Run the tests:
   ```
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

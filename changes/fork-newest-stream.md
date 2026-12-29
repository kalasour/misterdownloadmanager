### Browser add-on

- Ad-gated embedded players (for example VOE and its mirrors in a cross-origin iframe): after the
  real stream loads (more than about 1.5s after the first, including when that request is
  attributed to another frame), the Download video button, quality menu, right-click menu and
  Media on this page use that newest stream without a page refresh; the media list shows streams
  newest first.
- **Refresh video link** in the Download video menu (under Download best) and **Refresh links** in
  the popup re-collect the current tab's streams from every frame without reloading the page.

### Fixed

- **Android: Browser settings know the block lists are there** ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736)):
  after each start of the app, **Settings → Browser** said "Not downloaded yet" until the browser
  had been opened, though the lists were on the phone. It now says when they were updated. And with
  **Block ads and trackers** off, the lists are no longer loaded or downloaded; turning it on does.

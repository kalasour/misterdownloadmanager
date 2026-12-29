### Fixed

- **Browser add-on: WebM, FLAC and Opus files the browser would play go to MDM too**
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208)): a link to a WebM video or
  a FLAC song opened in the browser's own player while the same link to an MP4 or an MP3 went to MDM,
  though all of them are in **Options → File types**. In Safari, with **Also take files the browser
  would open** off, WebM, FLAC and Opus links now stay with the browser as MP4 and MP3 links do.

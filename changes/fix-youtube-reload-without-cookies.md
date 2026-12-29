### Fixed

- **YouTube's "The page needs to be reloaded" no longer stops a video look-up**
  ([#2973](https://github.com/anefzaoui/misterdownloadmanager/issues/2973),
  [#3299](https://github.com/anefzaoui/misterdownloadmanager/issues/3299); thanks to
  [@MaloveYQ](https://github.com/MaloveYQ) and [@an0nv33r](https://github.com/an0nv33r)): YouTube
  can answer this when it doubts the browser's sign-in passed with the video. MDM now looks the
  video up once more without the browser's cookies, as a private window would, and downloads it
  that way.

### Fixed

- **Browser add-on: the Download video button reads a stream's address whole on more pages**
  ([#1092](https://github.com/anefzaoui/misterdownloadmanager/issues/1092)): on a page that keeps its
  data as text inside a script (many sites built with Next.js do), the address of a video that hasn't
  played yet was sent to MDM with a backslash at its end, so the video wasn't found.

### Fixed

- **A failed video, started again, leaves a file of the same name alone**
  ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731)): when another program
  had saved a file under that video's name since, starting it again wrote over the subtitles there,
  or took that file for the video and said it was complete. It now takes the next free name. What
  it had downloaded itself, it still goes on from.

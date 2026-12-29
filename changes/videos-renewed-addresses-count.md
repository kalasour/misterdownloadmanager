### Fixed

- **A long video on a slow connection no longer fails because its addresses keep expiring** ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731)):
  when a site signs a video's pieces for a short time, MDM asks yt-dlp for new addresses and goes
  on. It did so five times at most for the whole video, which then failed with "the server answered
  403" or 404, even when every new list had worked. Now each piece has its own five, and one
  still refused after them stops the video. A video stopped while MDM waits for new addresses can
  no longer lack a piece once it goes on.

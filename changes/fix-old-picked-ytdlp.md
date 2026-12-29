### Fixed

- **A yt-dlp of yours that is too old no longer stops every video without a word**
  ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731)): **Use another
  program...** refuses one from before March 2023 and says which version MDM needs; MDM uses its
  own copy when such a program was chosen before. When a look-up fails the way an out-of-date
  yt-dlp does, **Download video from a page** and the browser's video menu name the yt-dlp you
  picked, and **Use MDM's own copy** in that window looks the page up again with MDM's.

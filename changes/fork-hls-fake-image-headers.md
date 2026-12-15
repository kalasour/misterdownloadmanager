### Fixed

- **HLS streams disguised as images play** (this fork): some sites put a fake PNG or JPEG header before each piece of a stream. MDM's engine now joins the pieces without those headers, and a download yt-dlp joined itself is repaired after it finishes (also on ffmpeg older than 9, which saved such a join as a broken .mp4).

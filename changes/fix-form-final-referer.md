### Fixed

- **Files behind a form refused with 403** ([#3298](https://github.com/anefzaoui/misterdownloadmanager/issues/3298)):
  when a site takes a form only once, MDM goes on from the address the browser reached. It now
  sends the Referer a browser sends, also when you resume after a restart.

package com.misterdownloadmanager.android

/**
 * What the browser says of its block lists ([Browser.Lists]), and when it does anything about
 * them by itself. Plain Kotlin (no Android class), so it can be checked on a computer's JVM.
 */
object BlockListsState {
    /**
     * Where the lists are, as Settings → Browser and the browser's settings say it: `ready` (on
     * the phone), `updating`, `failed` (none here and the last try failed) or `none` (not
     * downloaded yet).
     *
     * `loaded`: the blocker has them in this process, which it does once the browser opens.
     * `updated`: when they were last downloaded (seconds since 1970, kept in the browser's
     * preferences), 0 for never: lists downloaded in an earlier run are there before the browser
     * has opened in this one (#2736: they read as not downloaded).
     */
    fun of(loaded: Boolean, updating: Boolean, failed: Boolean, updated: Long): String = when {
        loaded -> "ready"
        updating -> "updating"
        failed -> "failed"
        updated > 0 -> "ready"
        else -> "none"
    }

    /**
     * Whether the lists are loaded, downloaded or tried again now: never by themselves while
     * blocking is off (nothing would use them); when
     * the person asks (`asked`, Update now), always.
     */
    fun wanted(adBlock: Boolean, asked: Boolean): Boolean = adBlock || asked
}

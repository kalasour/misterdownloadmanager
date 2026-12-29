package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The block lists as the settings say them, before and after the browser has opened (#2736). */
class BlockListsStateTest {
    private val yesterday = 1_798_000_000L

    @Test
    fun `lists downloaded in an earlier run are there before the browser opens`() {
        assertEquals("ready", BlockListsState.of(loaded = false, updating = false, failed = false, updated = yesterday))
    }

    @Test
    fun `lists never downloaded aren't`() {
        assertEquals("none", BlockListsState.of(loaded = false, updating = false, failed = false, updated = 0))
        assertEquals("updating", BlockListsState.of(loaded = false, updating = true, failed = false, updated = 0))
        assertEquals("failed", BlockListsState.of(loaded = false, updating = false, failed = true, updated = 0))
    }

    @Test
    fun `lists the blocker couldn't read, and that couldn't be downloaded again, aren't there`() {
        assertEquals("failed", BlockListsState.of(loaded = false, updating = false, failed = true, updated = yesterday))
    }

    @Test
    fun `lists in use stay there while they are updated, or when that fails`() {
        assertEquals("ready", BlockListsState.of(loaded = true, updating = true, failed = false, updated = yesterday))
        assertEquals("ready", BlockListsState.of(loaded = true, updating = false, failed = true, updated = yesterday))
    }

    @Test
    fun `nothing starts by itself while blocking is off`() {
        assertFalse(BlockListsState.wanted(adBlock = false, asked = false))
        assertTrue(BlockListsState.wanted(adBlock = false, asked = true))
        assertTrue(BlockListsState.wanted(adBlock = true, asked = false))
    }
}

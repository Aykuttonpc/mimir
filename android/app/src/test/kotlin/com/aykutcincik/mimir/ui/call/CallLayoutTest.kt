package com.aykutcincik.mimir.ui.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CallLayoutTest {
    private val box = 1000f to 600f

    @Test
    fun `karolar alani en iyi doldurur`() {
        assertEquals(1, columnsFor(1, 400f, 800f))
        assertEquals(1, columnsFor(2, 400f, 800f))
        assertEquals(2, columnsFor(4, 400f, 700f))
        assertEquals(2, columnsFor(8, 400f, 800f))
        assertEquals(2, columnsFor(2, 800f, 400f))
        assertEquals(4, columnsFor(8, 800f, 400f))
        assertEquals(1, columnsFor(5, 0f, 0f))
    }

    @Test
    fun `yalnizca azi kesilecek goruntu kutuyu doldurur`() {
        assertTrue(fills(640, 360, 160f, 90f))
        assertTrue(fills(640, 480, 160f, 90f))
        assertFalse(fills(360, 640, 160f, 90f))
        assertTrue(fills(0, 0, 160f, 90f))
    }

    @Test
    fun `sigan boy orani korur`() {
        assertEquals(1000f to 500f, fitInside(1280, 640, 1000f, 600f))
        assertEquals(300f to 600f, fitInside(640, 1280, 1000f, 600f))
    }

    @Test
    fun `yakinlasma parmagin altini yerinde tutar`() {
        val zoom = Zoom().by(2f, 0f, 0f, 100f, 50f, box, box)
        assertEquals(2f, zoom.scale)
        // Parmağın altındaki nokta: (nokta - kayma) / ölçek değişmez.
        assertEquals(100f, (100f - zoom.x) / zoom.scale, 0.01f)
        assertEquals(50f, (50f - zoom.y) / zoom.scale, 0.01f)
    }

    @Test
    fun `goruntu kutunun disina kacmaz`() {
        val far = Zoom(2f).by(1f, 9_000f, -9_000f, 0f, 0f, box, box)
        assertEquals(500f, far.x, 0.01f)
        assertEquals(-300f, far.y, 0.01f)
        assertEquals(Zoom.MAX, Zoom().by(100f, 0f, 0f, 0f, 0f, box, box).scale)
        val back = far.by(0.01f, 0f, 0f, 0f, 0f, box, box)
        assertEquals(1f, back.scale)
        assertEquals(0f, back.x, 0.01f)
        assertEquals(0f, back.y, 0.01f)
    }
}

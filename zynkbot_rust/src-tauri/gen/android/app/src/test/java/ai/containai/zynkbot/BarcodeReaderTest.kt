package ai.containai.zynkbot

import com.google.zxing.BarcodeFormat
import com.google.zxing.oned.EAN13Writer
import com.google.zxing.oned.EAN8Writer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BarcodeReaderTest {
    /** A barcode drawn as the camera would see it: black bars on white, grey margin around. */
    private fun picture(bars: com.google.zxing.common.BitMatrix, width: Int, height: Int): ByteArray {
        val luma = ByteArray(width * height) { 200.toByte() }
        val (x0, y0) = (width - bars.width) / 2 to (height - bars.height) / 2
        for (y in 0 until bars.height) for (x in 0 until bars.width) luma[(y0 + y) * width + x0 + x] = if (bars.get(x, y)) 20 else 235.toByte()
        return luma
    }

    @Test
    fun aGroceryBarcodeIsReadLevelAndOnItsSide() {
        val bars = EAN13Writer().encode("4006381333931", BarcodeFormat.EAN_13, 380, 120)
        val level = picture(bars, 640, 480)
        assertEquals("4006381333931", BarcodeReader.read(level, 640, 480))
        // The same barcode crossing the camera's rows, as with the phone held upright.
        val side = BarcodeReader.quarterTurn(level, 640, 480)
        assertEquals("4006381333931", BarcodeReader.read(side, 480, 640))
        val small = EAN8Writer().encode("96385074", BarcodeFormat.EAN_8, 260, 100)
        assertEquals("96385074", BarcodeReader.read(picture(small, 640, 480), 640, 480))
    }

    @Test
    fun aPictureWithNoBarcodeGivesNothing() {
        assertNull(BarcodeReader.read(ByteArray(640 * 480) { ((it * 31) % 251).toByte() }, 640, 480))
        assertNull(BarcodeReader.read(ByteArray(640 * 480) { 128.toByte() }, 640, 480))
    }
}

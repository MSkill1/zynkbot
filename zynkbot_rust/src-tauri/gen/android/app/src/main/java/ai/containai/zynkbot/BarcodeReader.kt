package ai.containai.zynkbot

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer

/**
 * Reads the number under a product barcode out of a grey picture (Matt, 2026-12-06: "our own
 * scanner would be the most secure"; Google's code scanner was the other way and needs Play
 * services, which a phone may not have). The decoder is ZXing's, built into the app: the
 * picture never leaves this process and is never written anywhere.
 *
 * Only the barcodes groceries carry are looked for (EAN-13, EAN-8, UPC-A, UPC-E), so a QR
 * code or a shipping label in view is not mistaken for a food.
 */
object BarcodeReader {
    private val hints = mapOf(
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.EAN_13, BarcodeFormat.EAN_8, BarcodeFormat.UPC_A, BarcodeFormat.UPC_E),
        DecodeHintType.TRY_HARDER to true,
    )

    /** The digits of a product barcode in the picture (one byte of brightness a pixel, row by
     *  row), or null. The picture is tried as it is and turned a quarter: the camera's rows
     *  run along the long side of the phone, and a barcode held level in front of an upright
     *  phone crosses them. */
    fun read(luma: ByteArray, width: Int, height: Int): String? =
        decode(luma, width, height) ?: decode(quarterTurn(luma, width, height), height, width)

    private fun decode(luma: ByteArray, width: Int, height: Int): String? = try {
        val picture = BinaryBitmap(HybridBinarizer(PlanarYUVLuminanceSource(luma, width, height, 0, 0, width, height, false)))
        MultiFormatReader().decode(picture, hints).text?.takeIf { t -> t.length in 8..14 && t.all { it.isDigit() } }
    } catch (e: Exception) { null }   // nothing found in this frame, or a misread that failed its check digit

    /** The picture turned a quarter clockwise: what was `width` wide is `height` wide. */
    fun quarterTurn(luma: ByteArray, width: Int, height: Int): ByteArray {
        val out = ByteArray(luma.size)
        for (y in 0 until height) for (x in 0 until width) out[x * height + (height - 1 - y)] = luma[y * width + x]
        return out
    }
}

package ai.containai.zynkbot

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.FrameLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import android.util.Size
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors

/**
 * The barcode scanner of the Diet snap-in: the camera's picture on the whole screen, one
 * line saying what to do, Cancel. Each frame goes to BarcodeReader and nowhere else; a
 * number read the same in two frames running is handed back (EXTRA_CODE) and the page
 * closes (one frame alone can be a misreading: a blurred or half-seen barcode now and then
 * passes its own check digit). The frames are asked for at 1280 by 720, since at the
 * camera's default of 640 by 480 a barcode held at arm's length is too few pixels wide.
 * The log gets how many digits were read, never the number. Nothing is saved and
 * nothing is sent from here: what happens to the number is the Food log's business, and it
 * looks it up only with "Look up packaged foods online" ticked.
 *
 * Started by MainActivity's AndroidBarcode bridge, which asks for the camera permission
 * first (the same one the "take a picture" button uses).
 */
class ScanActivity : ComponentActivity() {
    companion object { const val EXTRA_CODE = "code" }

    private val frames = Executors.newSingleThreadExecutor()
    @Volatile private var done = false
    private var last: String? = null      // what the frame before this one read (frames thread only)
    private var frameCount = 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dp = resources.displayMetrics.density
        val view = PreviewView(this)
        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        root.addView(view, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        root.addView(TextView(this).apply {
            text = "Point the camera at the barcode"
            setTextColor(Color.WHITE); textSize = 18f; gravity = Gravity.CENTER
            setBackgroundColor(0x99000000.toInt())
            setPadding((16 * dp).toInt(), (48 * dp).toInt(), (16 * dp).toInt(), (16 * dp).toInt())
        }, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP))
        root.addView(Button(this).apply {
            text = "Cancel"
            setOnClickListener { finish() }
        }, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { bottomMargin = (64 * dp).toInt() })
        setContentView(root)

        val future = ProcessCameraProvider.getInstance(this)
        future.addListener({
            try {
                val camera = future.get()
                val preview = Preview.Builder().build().also { it.setSurfaceProvider(view.surfaceProvider) }
                val size = ResolutionSelector.Builder()
                    .setResolutionStrategy(ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)).build()
                val analysis = ImageAnalysis.Builder().setResolutionSelector(size).setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
                analysis.setAnalyzer(frames) { frame -> frame.use { if (!done) look(it) } }
                camera.unbindAll()
                camera.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            } catch (e: Exception) {
                WakeLog.w("ScanActivity", "Camera could not start: ${e.message}")
                finish()
            }
        }, ContextCompat.getMainExecutor(this))
    }

    /** One frame: a number counts when the frame before it read the same one. */
    private fun look(frame: ImageProxy) {
        frameCount++
        if (frameCount == 1) WakeLog.i("ScanActivity", "Scanner frames are ${frame.width} by ${frame.height}")
        val code = read(frame)
        if (code != null && code == last) {
            WakeLog.i("ScanActivity", "Read a ${code.length}-digit barcode twice running, at frame $frameCount")
            finishWith(code)
        }
        last = code
    }

    /** The frame's brightness plane as BarcodeReader wants it: rows of exactly `width` bytes. */
    private fun read(frame: ImageProxy): String? {
        val plane = frame.planes[0]
        val (w, h, stride) = Triple(frame.width, frame.height, plane.rowStride)
        val buffer = plane.buffer
        val luma = ByteArray(w * h)
        for (y in 0 until h) {
            buffer.position(y * stride)
            buffer.get(luma, y * w, minOf(w, buffer.remaining()))
        }
        return BarcodeReader.read(luma, w, h)
    }

    private fun finishWith(code: String) {
        done = true
        runOnUiThread { setResult(RESULT_OK, Intent().putExtra(EXTRA_CODE, code)); finish() }
    }

    override fun onDestroy() { frames.shutdown(); super.onDestroy() }
}

package ai.containai.zynkbot

import android.app.Activity
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/**
 * The page that comes up over the lock screen when a timer or alarm goes off: one line
 * and a Stop button, the way the Clock app does it (full-screen intent from
 * TimerRingService's notification). Not the app itself, so nothing in the user's
 * threads shows while the phone is locked. Before this (Matt's Pixel, 2026-12-03) the
 * ring's notification carried a Stop button that the lock screen did not show, and
 * the phone had to be unlocked and the app opened to stop the ring.
 *
 * Closes itself when the ring ends for any other reason ("Hey Zynk", a tap in the app,
 * the 30 s cap), polling ZynkTimer.ringing twice a second.
 */
class TimerStopActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private val watch = object : Runnable {
        override fun run() { if (!ZynkTimer.ringing) finish() else main.postDelayed(this, 500) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) { setShowWhenLocked(true); setTurnScreenOn(true) }
        else @Suppress("DEPRECATION") window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val dp = resources.displayMetrics.density
        val line = intent?.getStringExtra("line") ?: "Your timer is done."
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#181A20"))
            setPadding((32 * dp).toInt(), 0, (32 * dp).toInt(), 0)
            addView(TextView(context).apply {
                text = line; textSize = 26f; setTextColor(Color.parseColor("#F8F8F2")); gravity = Gravity.CENTER
            })
            // The notes kept with a to-do reminder (2026-12-10).
            val note = intent?.getStringExtra("note").orEmpty().trim()
            if (note.isNotEmpty()) addView(TextView(context).apply {
                text = note; textSize = 18f; setTextColor(Color.parseColor("#9AA5C4")); gravity = Gravity.CENTER
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = (16 * dp).toInt() })
            addView(Button(context).apply {
                text = "Stop"; textSize = 22f; isAllCaps = false
                setTextColor(Color.parseColor("#282A36")); setBackgroundColor(Color.parseColor("#50FA7B"))
                setPadding((48 * dp).toInt(), (20 * dp).toInt(), (48 * dp).toInt(), (20 * dp).toInt())
                setOnClickListener { ZynkTimer.stopRinging(this@TimerStopActivity); finish() }
            }, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { topMargin = (40 * dp).toInt() })
        })
    }

    override fun onResume() { super.onResume(); main.post(watch) }
    override fun onPause() { super.onPause(); main.removeCallbacks(watch) }
}

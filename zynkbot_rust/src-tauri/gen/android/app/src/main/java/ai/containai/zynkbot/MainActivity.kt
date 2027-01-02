package ai.containai.zynkbot

import android.Manifest
import android.app.NotificationManager
import android.app.role.RoleManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.AlarmClock
import android.provider.DocumentsContract
import android.provider.Settings
import android.util.Log
import android.webkit.JavascriptInterface
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.BufferedInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.lang.ref.WeakReference
import java.net.HttpURLConnection
import java.net.URL
import java.util.zip.ZipInputStream


class MainActivity : TauriActivity() {

    companion object {
        private const val REQ_WRITE_STORAGE = 100
        private const val REQ_LOCAL_NETWORK = 101
        private const val REQ_NOTIFICATIONS = 102
        private const val REQ_RECORD_AUDIO = 200
        // ACCESS_LOCAL_NETWORK is Android 16+ (SDK 36). Using string literal because the
        // constant may not be present when compiling against older SDK stubs, and because
        // GrapheneOS enforces it more strictly than stock Android — see hotfix for LAN
        // access on Pixel 10 / Android 16 devices.
        private const val PERM_ACCESS_LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"

        // True only while the Activity is in the RESUMED state (app visible to user).
        // evaluateJavascript() silently drops when the WebView is paused (Activity in
        // background), so this flag is the only reliable way to know if JS is reachable.
        // No longer consulted for wake-word routing (every trigger is native since
        // 2026-09-07); kept for the lifecycle log and any future JS-reachability check.
        @Volatile var isInForeground = false

        // Separate tag so onResume/onPause transitions are easy to grep out of a
        // long test log. Added 2026-09-05: a TV-test run left isInForeground's true
        // state unverifiable for 16 minutes of screen-off time, with no way to tell
        // whether it correctly flipped false or got stuck — this closes that gap.
        private const val TAG_LIFECYCLE = "MainActivityLifecycle"

        // The Voice-settings dictation engine, mirrored out of localStorage by
        // ZynkbotPathsBridge.setVoiceInputSource so the native assistant session —
        // which never runs the WebView — can honour it too (2026-09-08).
        private const val POWER_PREFS = "zynkbot_power"
        private const val POWER_PREFS_STARTS = "starts"
        private const val POWER_PREFS_ASKED = "battery_exemption_asked"
        private const val VOICE_PREFS = "zynkbot_voice"
        private const val VOICE_PREFS_INPUT_SOURCE = "input_source"
        private val VOICE_INPUT_SOURCES = setOf("vosk", "openai")

        /** 'vosk' (default) or 'openai' — whatever the app last pushed. */
        fun voiceInputSource(context: Context): String =
            context.getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE)
                .getString(VOICE_PREFS_INPUT_SOURCE, "vosk") ?: "vosk"

        // Voice settings toggle "Play a tone when a trigger hears nothing". Off by default:
        // a false trigger then costs one chime instead of two sounds (Matt, 2026-09-12).
        private const val VOICE_PREFS_FRUITLESS_TONE = "fruitless_tone"
        fun fruitlessTone(context: Context): Boolean =
            context.getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE)
                .getBoolean(VOICE_PREFS_FRUITLESS_TONE, false)

        // Voice settings toggle "Raise the volume for spoken answers" (ReplyVolume). On
        // by default: a reply nobody can hear is the failure it exists to prevent.
        private const val VOICE_PREFS_RAISE_REPLY_VOLUME = "raise_reply_volume"
        fun raiseReplyVolume(context: Context): Boolean =
            context.getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE)
                .getBoolean(VOICE_PREFS_RAISE_REPLY_VOLUME, true)
    }

    private var webViewRef: WeakReference<WebView>? = null
    private var cameraOutputPath: String? = null

    // The Diet snap-in's barcode scanner: ScanActivity hands back the digits, or nothing when
    // the person cancels; the page gets them through window.__scanResolve.
    private fun answerScan(code: String?) {
        val wv = webViewRef?.get() ?: return
        val arg = if (code != null && code.isNotEmpty() && code.all { it.isDigit() }) "'$code'" else "null"
        wv.post { wv.evaluateJavascript("window.__scanResolve&&window.__scanResolve($arg);window.__scanResolve=null;", null) }
    }
    private val scanLauncher = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        answerScan(if (result.resultCode == RESULT_OK) result.data?.getStringExtra(ScanActivity.EXTRA_CODE) else null)
    }
    private val requestScanPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) scanLauncher.launch(Intent(this, ScanActivity::class.java)) else answerScan(null)
    }

    private val requestCameraPermission = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            launchCamera()
        } else {
            val wv = webViewRef?.get() ?: return@registerForActivityResult
            wv.post { wv.evaluateJavascript(
                "window.__camReject&&window.__camReject('Camera permission denied');window.__camResolve=null;window.__camReject=null;", null) }
        }
    }

    private val requestStoragePermission = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { _ ->
        pickFolderLauncher.launch(null)
    }

    private val pickFolderLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri ->
        val wv = webViewRef?.get() ?: return@registerForActivityResult
        val script = if (uri != null) {
            try {
                contentResolver.takePersistableUriPermission(
                    uri,
                    android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                )
            } catch (e: Exception) { }
            val path = resolveUri(uri) ?: uri.toString()
            val escaped = path.replace("\\", "\\\\").replace("'", "\\'")
            "window.__fpResolve&&window.__fpResolve('$escaped');window.__fpResolve=null;window.__fpReject=null;"
        } else {
            "window.__fpReject&&window.__fpReject('cancelled');window.__fpResolve=null;window.__fpReject=null;"
        }
        wv.post { wv.evaluateJavascript(script, null) }
    }

    // "Move to…" on the Current Model page (2026-10-23): the system "save as" picker chooses
    // where a model file goes, the file is streamed there, and the original is removed.
    // Android gives an app no other way to write outside its own storage without a
    // storage permission. A 2.5 GB model takes a minute or so; the page shows progress.
    private var pendingMoveSource: File? = null
    private val moveFileLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/octet-stream")
    ) { uri ->
        val wv = webViewRef?.get() ?: return@registerForActivityResult
        val src = pendingMoveSource
        pendingMoveSource = null
        val js = { s: String -> wv.post { wv.evaluateJavascript(s, null) } }
        if (uri == null || src == null) {
            js("window.__zmvReject&&window.__zmvReject('cancelled');window.__zmvResolve=null;window.__zmvReject=null;")
            return@registerForActivityResult
        }
        Thread {
            try {
                contentResolver.openOutputStream(uri)?.use { out -> src.inputStream().use { it.copyTo(out) } }
                    ?: throw IllegalStateException("could not open the destination")
                if (!src.delete()) Log.w("Zynkbot", "Model moved but the original could not be removed: ${src.name}")
                val escaped = uri.toString().replace("\\", "\\\\").replace("'", "\\'")
                js("window.__zmvResolve&&window.__zmvResolve('$escaped');window.__zmvResolve=null;window.__zmvReject=null;")
            } catch (e: Exception) {
                try { android.provider.DocumentsContract.deleteDocument(contentResolver, uri) } catch (_: Exception) {}
                val msg = (e.message ?: "failed").replace("\\", "\\\\").replace("'", "\\'")
                js("window.__zmvReject&&window.__zmvReject('$msg');window.__zmvResolve=null;window.__zmvReject=null;")
            }
        }.start()
    }

    // "Save on this phone" for a sealed copy of a conversation (Matt, 2026-12-18: the share
    // sheet on his phone listed apps to send to and no folder to save in). The system's own
    // Save screen: the person picks the place, and the text is written there and nowhere
    // else. The app keeps no copy, and nothing goes into the Zynkbot folder, which linked
    // devices can list, unless the person picks it. The page waits on window.__zsvResolve
    // (the saved file's name) and window.__zsvReject ('cancelled' or 'failed').
    private var pendingSaveText: String? = null
    private fun saveTextDone(script: String) {
        val wv = webViewRef?.get() ?: return
        wv.post { wv.evaluateJavascript("$script;window.__zsvResolve=null;window.__zsvReject=null;", null) }
    }
    private val saveTextLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/json")
    ) { uri ->
        val text = pendingSaveText
        pendingSaveText = null
        if (uri == null || text == null) {
            saveTextDone("window.__zsvReject&&window.__zsvReject('cancelled')")
            return@registerForActivityResult
        }
        Thread {
            try {
                contentResolver.openOutputStream(uri, "wt")?.use { out -> out.write(text.toByteArray(Charsets.UTF_8)) }
                    ?: throw IllegalStateException("could not open the place chosen")
                val name = try {
                    contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)
                        ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
                } catch (_: Exception) { null }
                saveTextDone("window.__zsvResolve&&window.__zsvResolve(${org.json.JSONObject.quote(name ?: "")})")
            } catch (e: Exception) {
                // Nothing half-written is left behind under the name the person chose.
                try { android.provider.DocumentsContract.deleteDocument(contentResolver, uri) } catch (_: Exception) {}
                Log.w("ZynkShare", "a text file could not be saved: ${e.javaClass.simpleName}")
                saveTextDone("window.__zsvReject&&window.__zsvReject('failed')")
            }
        }.start()
    }

    // File picker for adding files into ZynkbotShare
    // Add Files in the share browser: the phone's document picker in multi mode (long-press
    // the first file, tap the rest, then the picker's Select). Single-file until 2026-10-24,
    // when the first tap returned and the picker closed (Matt). Every chosen file is copied
    // into ZynkbotShare on a background thread; the page gets the count.
    private val pickFileLauncher = registerForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments()
    ) { uris -> copyPickedListIntoShare(uris) }

    // The same for pictures, through the phone's photo picker: it shows the pictures
    // themselves, where the documents picker lists them by file name (Matt, 2026-12-29:
    // "you have to know the names of the pictures ... is it possible to make it open the
    // gallery and transfer directly from there?").
    private val pickPicturesIntoShareLauncher = registerForActivityResult(
        ActivityResultContracts.PickMultipleVisualMedia(20)
    ) { uris -> copyPickedListIntoShare(uris) }

    /** What either picker handed back goes into ZynkbotShare; the page hears how many. */
    private fun copyPickedListIntoShare(uris: List<Uri>?) {
        val wv = webViewRef?.get() ?: return
        if (uris.isNullOrEmpty()) {
            wv.post { wv.evaluateJavascript(
                "window.__zfpReject&&window.__zfpReject('cancelled');window.__zfpResolve=null;window.__zfpReject=null;", null) }
            return
        }
        Thread {
            var added = 0
            var lastError: String? = null
            for (uri in uris) {
                try { copyPickedIntoShare(uri); added++ } catch (e: Exception) { lastError = e.message ?: "copy failed" }
            }
            if (added > 0) ZynkShareProvider.notifyFilesApp(this@MainActivity)
            val script = if (added == 0) {
                val msg = (lastError ?: "copy failed").replace("'", "\\'")
                "window.__zfpReject&&window.__zfpReject('$msg');window.__zfpResolve=null;window.__zfpReject=null;"
            } else {
                "window.__zfpResolve&&window.__zfpResolve('$added');window.__zfpResolve=null;window.__zfpReject=null;"
            }
            wv.post { wv.evaluateJavascript(script, null) }
        }.start()
    }

    /** One picked document copied into ZynkbotShare, never replacing a file already there
     *  ("(2)" it, as the Share receiver does). A file picked from the Zynkbot location itself
     *  is handed back as is: copying it onto itself emptied it (two 0-byte files on the
     *  Pixel, 2026-09-20), because the write truncates before the read starts. */
    private fun copyPickedIntoShare(uri: Uri): File {
        val destDir = zynkShareDir()
        destDir.mkdirs()
        if (uri.authority == ZynkShareProvider.AUTHORITY) {
            val existing = File(destDir, android.provider.DocumentsContract.getDocumentId(uri))
            if (existing.isFile && existing.canonicalPath.startsWith(destDir.canonicalPath + File.separator)) return existing
        }
        val fileName = contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val nameIndex = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
            cursor.moveToFirst()
            if (nameIndex >= 0) cursor.getString(nameIndex) else null
        } ?: uri.lastPathSegment ?: "file"
        val dest = ZynkShareProvider.uniqueFile(destDir, fileName)
        contentResolver.openInputStream(uri)?.use { input -> dest.outputStream().use { output -> input.copyTo(output) } }
        return dest
    }

    // Multi-select pickers for chat attachments. The generic "get content" route the
    // dialog plugin uses opens whichever gallery the phone prefers, and most of those
    // hand back one item; the dedicated photo picker (checkboxes) and the documents
    // picker in multi mode hand back lists (2026-09-05). Both resolve an array of
    // content:// URIs to the page, which reads them through AndroidPaths.
    private val pickImagesLauncher = registerForActivityResult(
        ActivityResultContracts.PickMultipleVisualMedia(20)
    ) { uris -> deliverPickedUris(uris) }

    private val pickDocumentsLauncher = registerForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments()
    ) { uris -> deliverPickedUris(uris) }

    private fun deliverPickedUris(uris: List<Uri>?) {
        val wv = webViewRef?.get() ?: return
        val script = if (uris.isNullOrEmpty()) {
            "window.__pickFilesReject&&window.__pickFilesReject('cancelled');window.__pickFilesResolve=null;window.__pickFilesReject=null;"
        } else {
            val arr = org.json.JSONArray()
            uris.forEach { arr.put(it.toString()) }
            val json = arr.toString().replace("\\", "\\\\").replace("'", "\\'")
            "window.__pickFilesResolve&&window.__pickFilesResolve(JSON.parse('$json'));window.__pickFilesResolve=null;window.__pickFilesReject=null;"
        }
        wv.post { wv.evaluateJavascript(script, null) }
    }

    private val takePictureLauncher = registerForActivityResult(
        ActivityResultContracts.TakePicture()
    ) { success ->
        val wv = webViewRef?.get() ?: return@registerForActivityResult
        val script = if (success && cameraOutputPath != null) {
            val escaped = cameraOutputPath!!.replace("\\", "\\\\").replace("'", "\\'")
            "window.__camResolve&&window.__camResolve('$escaped');window.__camResolve=null;window.__camReject=null;"
        } else {
            "window.__camReject&&window.__camReject('cancelled');window.__camResolve=null;window.__camReject=null;"
        }
        wv.post { wv.evaluateJavascript(script, null) }
    }

    inner class FolderPickerBridge {
        @JavascriptInterface
        fun pick() {
            runOnUiThread {
                // Photos come through the system photo picker, which needs no
                // permission, so READ_MEDIA_IMAGES is no longer declared (Google
                // Play asks for a justification otherwise). Only the pre-13 legacy
                // storage permission is still requested here.
                val permsNeeded = mutableListOf<String>()
                if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.S_V2) {
                    if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.READ_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED) {
                        permsNeeded.add(Manifest.permission.READ_EXTERNAL_STORAGE)
                    }
                }
                if (permsNeeded.isNotEmpty()) {
                    requestStoragePermission.launch(permsNeeded.toTypedArray())
                } else {
                    pickFolderLauncher.launch(null)
                }
            }
        }
    }

    inner class ZynkbotPathsBridge {
        /** A peer download or ➕ Add file landed in the share folder: refresh the Files app view. */
        @JavascriptInterface
        fun shareFileWritten(path: String) { ZynkShareProvider.notifyFilesApp(this@MainActivity) }

        /**
         * Put a copy of an image from the share folder into the photo gallery
         * (Pictures/Zynkbot). The share folder is app storage, which the gallery never
         * indexes, so this is offered after an image download. No permission needed:
         * an app may add its own media on Android 10+. Returns "" on success or an error.
         */
        @JavascriptInterface
        fun saveToGallery(path: String): String {
            return try {
                val src = File(path)
                if (!src.isFile) return "file not found"
                val ext = src.name.substringAfterLast('.', "").lowercase()
                val mime = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "image/*"
                val values = android.content.ContentValues().apply {
                    put(android.provider.MediaStore.Images.Media.DISPLAY_NAME, src.name)
                    put(android.provider.MediaStore.Images.Media.MIME_TYPE, mime)
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        put(android.provider.MediaStore.Images.Media.RELATIVE_PATH, "Pictures/Zynkbot")
                        put(android.provider.MediaStore.Images.Media.IS_PENDING, 1)
                    }
                }
                val collection = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q)
                    android.provider.MediaStore.Images.Media.getContentUri(android.provider.MediaStore.VOLUME_EXTERNAL_PRIMARY)
                else android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                val uri = contentResolver.insert(collection, values) ?: return "could not create gallery entry"
                contentResolver.openOutputStream(uri)?.use { out -> src.inputStream().use { it.copyTo(out) } }
                    ?: return "could not write gallery entry"
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    contentResolver.update(uri, android.content.ContentValues().apply {
                        put(android.provider.MediaStore.Images.Media.IS_PENDING, 0) }, null, null)
                }
                ""
            } catch (e: Exception) { e.message ?: "failed" }
        }

        /**
         * A picture the page holds in memory (a thumbnail in the thread, 2026-10-28) saved to
         * the gallery on a long press: written to a temp file, then the same path as above.
         * Returns "" on success, else the reason.
         */
        @JavascriptInterface
        fun saveImageBase64ToGallery(base64: String, mime: String): String {
            return try {
                val ext = when (mime.lowercase()) { "image/png" -> "png"; "image/webp" -> "webp"; else -> "jpg" }
                val name = "Zynkbot_" + java.text.SimpleDateFormat("yyyyMMdd_HHmmss", java.util.Locale.US).format(java.util.Date()) + "." + ext
                val tmp = File(cacheDir, name)
                tmp.writeBytes(android.util.Base64.decode(base64, android.util.Base64.DEFAULT))
                val r = saveToGallery(tmp.absolutePath)
                tmp.delete()
                r
            } catch (e: Exception) { e.message ?: "failed" }
        }

        /** Voice settings selector ('vosk' | 'openai'); anything else is ignored. */
        @JavascriptInterface
        fun setVoiceInputSource(src: String) {
            if (src !in VOICE_INPUT_SOURCES) return
            getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE).edit()
                .putString(VOICE_PREFS_INPUT_SOURCE, src).apply()
        }

        @JavascriptInterface
        fun setFruitlessTone(on: Boolean) {
            getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE).edit()
                .putBoolean(VOICE_PREFS_FRUITLESS_TONE, on).apply()
        }

        @JavascriptInterface
        fun setRaiseReplyVolume(on: Boolean) {
            getSharedPreferences(VOICE_PREFS, Context.MODE_PRIVATE).edit()
                .putBoolean(VOICE_PREFS_RAISE_REPLY_VOLUME, on).apply()
        }

        /** {"total","real","false","needed"} for the wake-clip export button. */
        @JavascriptInterface
        fun getWakeClipStats(): String = WakeWordService.clipStats(this@MainActivity).toString()

        /** Zips the wake-word clips and opens the system share sheet; the user chooses
         *  the destination (email, Drive, a messenger). Returns false if there is nothing. */
        @JavascriptInterface
        fun shareWakeClips(): Boolean {
            val zip = WakeWordService.zipClips(this@MainActivity) ?: return false
            val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", zip)
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "application/zip"
                putExtra(Intent.EXTRA_STREAM, uri)
                putExtra(Intent.EXTRA_SUBJECT, "Zynkbot wake-word clips")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            runOnUiThread { startActivity(Intent.createChooser(send, "Send wake-word clips")) }
            return true
        }

        /** A sealed copy of a conversation saved where the person chooses, through the system's
         *  own Save screen (2026-12-18). Returns false if the screen could not be asked for;
         *  the outcome comes through window.__zsvResolve / window.__zsvReject. */
        @JavascriptInterface
        fun saveTextFile(name: String, text: String): Boolean {
            pendingSaveText = text
            runOnUiThread {
                try { saveTextLauncher.launch(SharedTextFile.safeName(name)) }
                catch (e: Exception) {
                    pendingSaveText = null
                    Log.w("ZynkShare", "the Save screen could not be opened: ${e.javaClass.simpleName}")
                    saveTextDone("window.__zsvReject&&window.__zsvReject('failed')")
                }
            }
            return true
        }

        /** A problem report or a sealed copy of a conversation, as a file through the system
         *  share sheet (2026-12-09): the person chooses the app it goes to (email, a messenger).
         *  On some phones no app in that sheet saves to a folder; saveTextFile above is for that.
         *  The file is written into the app's cache, never into the Zynkbot
         *  folder, which linked devices can list. Returns false if it could not be made. */
        @JavascriptInterface
        fun shareTextFile(name: String, text: String, mime: String, subject: String): Boolean {
            return try {
                val f = SharedTextFile.write(cacheDir, name, text)
                val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", f)
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = if (mime.isBlank()) "text/plain" else mime
                    putExtra(Intent.EXTRA_STREAM, uri)
                    putExtra(Intent.EXTRA_SUBJECT, subject)
                    clipData = android.content.ClipData.newRawUri(f.name, uri)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                runOnUiThread { startActivity(Intent.createChooser(send, subject)) }
                true
            } catch (e: Exception) {
                Log.w("ZynkShare", "a text file could not be shared: ${e.javaClass.simpleName}")
                false
            }
        }

        /** Current Model page "Move to…": open the system save-as picker for this model
         *  file; the page waits on window.__zmvResolve / __zmvReject. */
        @JavascriptInterface
        fun moveFileTo(path: String): Boolean {
            val f = File(path)
            if (!f.isFile) return false
            pendingMoveSource = f
            runOnUiThread { moveFileLauncher.launch(f.name) }
            return true
        }

        /** Hold the screen on while a large ZynkLink transfer runs, either direction, so the
         *  app stays in front and the transfer is not frozen with the screen (2026-10-23: a
         *  2.5 GB model transfer died when the phones went dark). Released when it ends. */
        @JavascriptInterface
        fun keepScreenOn(on: Boolean) {
            runOnUiThread {
                val flag = android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
                if (on) window.addFlags(flag) else window.clearFlags(flag)
            }
        }

        @JavascriptInterface
        fun getShareDir(): String {
            return try {
                val dir = zynkShareDir()
                dir.mkdirs()
                dir.absolutePath
            } catch (e: Exception) { "" }
        }

        @JavascriptInterface
        fun pickFile() {
            runOnUiThread {
                pickFileLauncher.launch(arrayOf("*/*"))
            }
        }

        /** ZynkLink's shared folder: the phone's photo picker, several at once. */
        @JavascriptInterface
        fun pickPicturesIntoShare() {
            runOnUiThread {
                pickPicturesIntoShareLauncher.launch(
                    androidx.activity.result.PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
                )
            }
        }

        /** Chat attachments: the phone's photo picker, several at once. */
        @JavascriptInterface
        fun pickImages() {
            runOnUiThread {
                pickImagesLauncher.launch(
                    androidx.activity.result.PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)
                )
            }
        }

        /** Chat attachments: the documents picker in multi-select mode. */
        @JavascriptInterface
        fun pickDocuments() {
            runOnUiThread { pickDocumentsLauncher.launch(arrayOf("*/*")) }
        }

        @JavascriptInterface
        fun readFileBase64(uriStr: String): String {
            return try {
                val uri = Uri.parse(uriStr)
                val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return ""
                android.util.Base64.encodeToString(bytes, android.util.Base64.NO_WRAP)
            } catch (e: Exception) { "" }
        }

        /** Does this zip hold an entry of that name? Reads entry headers only. */
        private fun zipHolds(uri: Uri, entry: String): Boolean = try {
            contentResolver.openInputStream(uri)?.use { s ->
                java.util.zip.ZipInputStream(s).use { z ->
                    generateSequence { z.nextEntry }.any { it.name == entry }
                }
            } ?: false
        } catch (_: Exception) { false }

        /** What a picked file is, from its own first bytes: image / pdf / doc / docx / text / binary.
         *  A gallery photo Android could not name was read as text and sent as megabytes
         *  of garbage (2026-10-25); the name and the provider's type are not enough. */
        @JavascriptInterface
        fun probeFile(uriStr: String): String {
            return try {
                val uri = Uri.parse(uriStr)
                val head = contentResolver.openInputStream(uri)?.use { s -> val b = ByteArray(4096); val n = s.read(b); if (n <= 0) ByteArray(0) else b.copyOf(n) } ?: return "{\"kind\":\"binary\"}"
                fun ascii(off: Int, len: Int) = if (head.size >= off + len) String(head, off, len, Charsets.US_ASCII) else ""
                val kind = when {
                    head.size >= 3 && head[0] == 0xFF.toByte() && head[1] == 0xD8.toByte() -> "image"
                    head.size >= 4 && head[0] == 0x89.toByte() && ascii(1, 3) == "PNG" -> "image"
                    ascii(0, 4) == "GIF8" -> "image"
                    ascii(0, 4) == "RIFF" && ascii(8, 4) == "WEBP" -> "image"
                    ascii(0, 2) == "BM" -> "image"
                    ascii(4, 4) == "ftyp" -> "image"   // HEIC / HEIF / AVIF containers
                    ascii(0, 4) == "%PDF" -> "pdf"
                    // Word (2026-10-27): the old binary format has the OLE signature; the new
                    // one is a zip that holds word/document.xml.
                    head.size >= 8 && head[0] == 0xD0.toByte() && head[1] == 0xCF.toByte() && head[2] == 0x11.toByte() && head[3] == 0xE0.toByte() -> "doc"
                    ascii(0, 2) == "PK" && zipHolds(uri, "word/document.xml") -> "docx"
                    else -> {
                        val decodable = try {
                            val o = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
                            contentResolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, o) }
                            o.outWidth > 0
                        } catch (_: Exception) { false }
                        if (decodable) "image" else {
                            val nul = head.any { it == 0.toByte() }
                            val text = String(head, Charsets.UTF_8)
                            val bad = text.count { it == '\uFFFD' }
                            if (nul || bad * 10 > text.length.coerceAtLeast(1)) "binary" else "text"
                        }
                    }
                }
                "{\"kind\":\"$kind\"}"
            } catch (e: Exception) { "{\"kind\":\"binary\"}" }
        }

        /** The picture decoded by Android itself (JPEG, PNG, HEIC, whatever the phone can
         *  open), turned the right way up, scaled so the long side is at most maxSide, and
         *  returned as a JPEG in base64. "" if Android cannot decode it. */
        @JavascriptInterface
        fun readImageJpegBase64(uriStr: String, maxSide: Int): String {
            return try {
                val uri = Uri.parse(uriStr)
                val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
                contentResolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, bounds) }
                if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return ""
                var sample = 1
                while ((bounds.outWidth / sample) > maxSide * 2 || (bounds.outHeight / sample) > maxSide * 2) sample *= 2
                val opts = android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }
                var bmp = contentResolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, opts) } ?: return ""
                val longSide = maxOf(bmp.width, bmp.height)
                if (longSide > maxSide) {
                    val scale = maxSide.toFloat() / longSide
                    bmp = android.graphics.Bitmap.createScaledBitmap(bmp, (bmp.width * scale).toInt().coerceAtLeast(1), (bmp.height * scale).toInt().coerceAtLeast(1), true)
                }
                val rotation = try {
                    contentResolver.openInputStream(uri)?.use { stream ->
                        when (android.media.ExifInterface(stream).getAttributeInt(android.media.ExifInterface.TAG_ORIENTATION, android.media.ExifInterface.ORIENTATION_NORMAL)) {
                            android.media.ExifInterface.ORIENTATION_ROTATE_90 -> 90
                            android.media.ExifInterface.ORIENTATION_ROTATE_180 -> 180
                            android.media.ExifInterface.ORIENTATION_ROTATE_270 -> 270
                            else -> 0
                        }
                    } ?: 0
                } catch (_: Exception) { 0 }
                if (rotation != 0) {
                    val mx = android.graphics.Matrix().apply { postRotate(rotation.toFloat()) }
                    bmp = android.graphics.Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, mx, true)
                }
                val out = java.io.ByteArrayOutputStream()
                bmp.compress(android.graphics.Bitmap.CompressFormat.JPEG, 85, out)
                android.util.Base64.encodeToString(out.toByteArray(), android.util.Base64.NO_WRAP)
            } catch (e: Exception) { android.util.Log.w("AndroidPaths", "readImageJpegBase64: ${e.message}"); "" }
        }

        /** Copy a picked file into the app cache so Rust can read it by path (PDF text). */
        @JavascriptInterface
        fun copyToCache(uriStr: String): String {
            return try {
                val uri = Uri.parse(uriStr)
                val name = getFileName(uriStr).ifBlank { "attachment" }.replace(Regex("[^A-Za-z0-9._-]"), "_")
                val f = File(cacheDir, "attach_${System.currentTimeMillis()}_$name")
                contentResolver.openInputStream(uri)?.use { i -> FileOutputStream(f).use { o -> i.copyTo(o) } } ?: return ""
                f.absolutePath
            } catch (e: Exception) { "" }
        }

        /** MIME type the file's provider reports (e.g. "image/jpeg"), or "" if unknown. */
        @JavascriptInterface
        fun getMimeType(uriStr: String): String {
            return try { contentResolver.getType(Uri.parse(uriStr)) ?: "" } catch (e: Exception) { "" }
        }

        @JavascriptInterface
        fun getFileName(uriStr: String): String {
            return try {
                val uri = Uri.parse(uriStr)
                contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                    val idx = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
                    cursor.moveToFirst()
                    if (idx >= 0) cursor.getString(idx) else null
                } ?: uriStr.substringAfterLast('/').substringBefore('?')
            } catch (e: Exception) { uriStr.substringAfterLast('/').substringBefore('?') }
        }

        /**
         * Knowledge Base import: copy a picked document into the app-private KB folder
         * that the Rust scanner reads (files/zynkbot/knowledge_base/<userId>/). This is
         * the Play-compliant replacement for "all files access": the user picks files in
         * the system picker and Zynkbot keeps its own copy. Returns the new path, or ""
         * on failure. Called from the page's JS thread, so the copy is done inline.
         */
        @JavascriptInterface
        fun copyToKnowledgeBase(uriStr: String, userId: String): String {
            return try {
                val safeUser = userId.replace(Regex("[^A-Za-z0-9._-]"), "")
                if (safeUser.isEmpty()) return ""
                val uri = Uri.parse(uriStr)
                val destDir = File(File(filesDir, "zynkbot/knowledge_base"), safeUser)
                destDir.mkdirs()
                val name = getFileName(uriStr).replace('/', '_').ifBlank { "document" }
                var dest = File(destDir, name)
                // Never overwrite silently: "notes.txt" becomes "notes (2).txt".
                var n = 2
                while (dest.exists()) {
                    val dot = name.lastIndexOf('.')
                    val stem = if (dot > 0) name.substring(0, dot) else name
                    val ext = if (dot > 0) name.substring(dot) else ""
                    dest = File(destDir, "$stem ($n)$ext"); n++
                }
                contentResolver.openInputStream(uri)?.use { input ->
                    dest.outputStream().use { output -> input.copyTo(output) }
                } ?: return ""
                dest.absolutePath
            } catch (e: Exception) {
                Log.w("MainActivity", "KB import failed: ${e.message}")
                ""
            }
        }

        /** Open a web address in the phone's browser (Report a problem → GitHub issues). */
        @JavascriptInterface
        fun openUrl(url: String): Boolean {
            if (!(url.startsWith("https://") || url.startsWith("http://"))) return false
            return try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) })
                true
            } catch (e: Exception) { false }
        }

        /** For "Report a problem": make, model and Android version, nothing identifying. */
        @JavascriptInterface
        fun getDeviceInfo(): String =
            "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE} (SDK ${Build.VERSION.SDK_INT})"

        @JavascriptInterface
        fun readFileText(uriStr: String): String {
            return try {
                val uri = Uri.parse(uriStr)
                contentResolver.openInputStream(uri)?.use { it.bufferedReader(Charsets.UTF_8).readText() } ?: ""
            } catch (e: Exception) { "" }
        }

        /** Open the Files app on the Zynkbot location (ZynkShareProvider). */
        @JavascriptInterface
        fun openShareFolder() {
            runOnUiThread {
                val flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION
                val attempts = listOf(
                    // What Settings → Storage uses to open a location in the Files app. A plain
                    // ACTION_VIEW of the root "succeeded" but the Files app ignored it and
                    // showed the last folder instead (Pixel, 2026-09-20).
                    Intent("android.provider.action.BROWSE").apply {
                        setDataAndType(DocumentsContract.buildRootUri(ZynkShareProvider.AUTHORITY, ZynkShareProvider.ROOT_ID),
                            DocumentsContract.Root.MIME_TYPE_ITEM)
                        addFlags(flags)
                    },
                    Intent(Intent.ACTION_VIEW).apply {
                        setDataAndType(DocumentsContract.buildRootUri(ZynkShareProvider.AUTHORITY, ZynkShareProvider.ROOT_ID),
                            DocumentsContract.Root.MIME_TYPE_ITEM)
                        addFlags(flags)
                    },
                    Intent(Intent.ACTION_VIEW).apply {
                        setDataAndType(DocumentsContract.buildDocumentUri(ZynkShareProvider.AUTHORITY, ZynkShareProvider.ROOT_DOC_ID),
                            DocumentsContract.Document.MIME_TYPE_DIR)
                        addFlags(flags)
                    },
                    Intent("android.intent.action.VIEW_DOWNLOADS").apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) },
                )
                for (intent in attempts) {
                    try { startActivity(intent); return@runOnUiThread } catch (_: Exception) {}
                }
                android.widget.Toast.makeText(this@MainActivity, "Open the Files app and choose Zynkbot", android.widget.Toast.LENGTH_LONG).show()
            }
        }
    }

    inner class VoskBridge {
        // The page's mic button (2026-10-20 rebuild): one Dictation fed from the
        // wake-word service's stream when Hey Zynk is on, else from a stream of its
        // own. Live text (everything finished so far plus the utterance in progress)
        // on every change; the full text when the user taps stop. Since 2026-10-28 the
        // engine follows the Voice settings selector: OpenAI (streamed live through
        // OpenAiRealtime, with the clip upload as fallback) when selected and a key is on
        // file, else Vosk. Before that the page recorded OpenAI dictation itself through
        // getUserMedia and uploaded the clip on stop, with no live text.
        @Volatile private var dictation: Dictation? = null
        private var ownStream: MicStream? = null

        private val listener = object : Dictation.Listener {
            override fun onPartial(text: String) {
                fire("window.__voskLive&&window.__voskLive('${esc(text)}');")
                fire("window.__voskPartial&&window.__voskPartial('${esc(text)}');")
            }
            override fun onFinal(text: String?) {
                ownStream?.close(); ownStream = null
                dictation = null
                if (text == null) fire("window.__voskError&&window.__voskError('recognition error');")
                else fire("window.__voskResult&&window.__voskResult('${esc(text)}');")
            }
        }

        @JavascriptInterface
        fun isModelReady(): Boolean {
            val d = File(filesDir, "vosk-model")
            return d.exists() && d.isDirectory
        }

        @JavascriptInterface
        fun getModelDir(): String = File(filesDir, "vosk-model").absolutePath

        @JavascriptInterface
        fun startListening() {
            if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.RECORD_AUDIO)
                != PackageManager.PERMISSION_GRANTED) {
                runOnUiThread {
                    requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
                }
                fire("window.__voskError&&window.__voskError('Microphone permission not granted — please allow in the prompt then try again');")
                return
            }
            Thread {
                val source = voiceInputSource(this@MainActivity)
                val key = if (source == "openai") OpenAiDictation.apiKey(this@MainActivity) else null
                if (source == "openai" && key == null) {
                    fire("window.__voskError&&window.__voskError('No OpenAI API key — add one in Settings, or choose offline dictation');")
                    return@Thread
                }
                val engine = if (key != null) Dictation.Engine.WHISPER else Dictation.Engine.VOSK
                val model = if (engine == Dictation.Engine.VOSK) Dictation.voskModel(this@MainActivity) else null
                if (engine == Dictation.Engine.VOSK && model == null) {
                    fire("window.__voskError&&window.__voskError('Voice model not downloaded yet');")
                    return@Thread
                }
                Log.i("VoskBridge", "Dictation engine=${engine.name.lowercase()}")
                val d = Dictation(engine, model, key, timers = false, listener = listener,
                    stream = OpenAiDictation.streamingEnabled(this@MainActivity))
                dictation?.cancel()
                dictation = d
                // Step 2 of the rebuild feeds this from the wake-word service's stream
                // (WakeWordService.instance?.dictate(d, ownsTurn = false)). Until the page
                // stops calling WakeWordBridge.stop() when dictation starts, that would
                // abort the dictation; so for now the mic button keeps a stream of its own.
                val s = MicStream("VoskBridge")
                s.sink = d
                if (!s.open()) {
                    dictation = null
                    fire("window.__voskError&&window.__voskError('Microphone busy');")
                    return@Thread
                }
                ownStream = s
                fire("window.__voskStarted&&window.__voskStarted();")
            }.start()
        }

        @JavascriptInterface
        fun stopListening() {
            dictation?.stop()
        }

        @JavascriptInterface
        fun downloadModel() {
            Thread {
                try {
                    val modelDir = File(filesDir, "vosk-model")
                    val tempZip = File(cacheDir, "vosk-model.zip")

                    fire("window.__voskDownloadProgress&&window.__voskDownloadProgress(0);")

                    val conn = URL("https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip")
                        .openConnection() as HttpURLConnection
                    conn.connect()
                    val total = conn.contentLength.toLong()
                    var read = 0L
                    var lastPct = -1

                    FileOutputStream(tempZip).use { fos ->
                        conn.inputStream.use { inp ->
                            val buf = ByteArray(8192)
                            var n = inp.read(buf)
                            while (n != -1) {
                                fos.write(buf, 0, n)
                                read += n
                                if (total > 0) {
                                    val pct = ((read * 70) / total).toInt()
                                    if (pct != lastPct) {
                                        lastPct = pct
                                        fire("window.__voskDownloadProgress&&window.__voskDownloadProgress($pct);")
                                    }
                                }
                                n = inp.read(buf)
                            }
                        }
                    }

                    fire("window.__voskDownloadProgress&&window.__voskDownloadProgress(70);")
                    modelDir.deleteRecursively()
                    modelDir.mkdirs()

                    ZipInputStream(BufferedInputStream(FileInputStream(tempZip))).use { zis ->
                        var entry = zis.nextEntry
                        while (entry != null) {
                            val rel = entry.name.split("/", limit = 2).let { if (it.size > 1) it[1] else "" }
                            if (rel.isNotEmpty()) {
                                val out = File(modelDir, rel)
                                if (entry.isDirectory) out.mkdirs()
                                else { out.parentFile?.mkdirs(); FileOutputStream(out).use { zis.copyTo(it) } }
                            }
                            zis.closeEntry()
                            entry = zis.nextEntry
                        }
                    }

                    tempZip.delete()
                    fire("window.__voskDownloadProgress&&window.__voskDownloadProgress(100);")
                    fire("window.__voskModelReady&&window.__voskModelReady();")
                } catch (e: Exception) {
                    fire("window.__voskDownloadError&&window.__voskDownloadError('${esc(e.message ?: "download failed")}');")
                }
            }.start()
        }

        private fun parseText(h: String?): String {
            if (h.isNullOrEmpty()) return ""
            return try { org.json.JSONObject(h).optString("text", "").trim() } catch (_: Exception) { "" }
        }

        // Newlines too: the cloud model's text can hold one, which would end the JS string.
        private fun esc(s: String) = s.replace("\\", "\\\\").replace("'", "\\'").replace("\n", "\\n").replace("\r", "\\r")

        private fun fire(js: String) {
            val wv = webViewRef?.get() ?: return
            wv.post { wv.evaluateJavascript(js, null) }
        }
    }

    inner class WakeWordBridge {
        private val modelDir get() = File(filesDir, "wake-word-models")

        /** Current mic state (see MicState): the page shows "starting up" while the models
         *  load, so nobody says "Hey Zynk" into a detector that is not up yet (2026-10-25). */
        @JavascriptInterface
        fun wakeState(): String = WakeWordService.instance?.stateName() ?: "off"

        /** The page answered a "Hey Zynk" question: label the trigger clip real, as the
         *  screen-off path does, so the clip count grows from ordinary use (2026-09-20). */
        @JavascriptInterface
        fun markAnswered() { WakeWordService.reportOutcome(true) }

        /** The page sent a question no wake brought (typed, or dictated with the button). If
         *  the voice profile rejected a "Hey Zynk" in the last ten seconds, that clip was the
         *  owner, not heard; it is labelled real for the next retrain (2026-12-04). */
        @JavascriptInterface
        fun noteAsked() { WakeWordService.noteAsked() }

        /** Voice enrollment (2026-10-22): the Voice page's "Teach Zynkbot your voice" card.
         *  Status is {state: none|active|done, count, needed, enforcing, profile}. The card
         *  asks every 1.5 s while open; a teaching wake counts only then (2026-11-03). */
        @JavascriptInterface
        fun enrollmentStatus(): String = WakeWordService.enrollmentStatus(this@MainActivity).toString()
        @JavascriptInterface
        fun startEnrollment() { WakeWordService.startEnrollment(this@MainActivity) }

        /** True once after the listening notification was tapped while a teaching is
         *  unfinished (2027-01-02): the page then opens its Voice screen, where a teaching
         *  "Hey Zynk" counts. The page asks when it starts and each time it is told to. */
        @JavascriptInterface
        fun takeOpenVoicePage(): Boolean { val v = openVoicePagePending; openVoicePagePending = false; return v }

        // The three ONNX models ship inside the APK under assets/wake-word-models/
        // (~3 MB). They are copied out to filesDir rather than read in place because
        // ONNX Runtime's createSession needs a real filesystem path, and assets live
        // inside the APK archive. Bundling means wake word works offline on first
        // launch instead of requiring a network fetch from a GitHub release.
        // silero_vad.onnx (speech-or-not gate, 2026-10-19) and generic_negatives.json (the
        // on-phone verifier trainer's shipped negative set) ride along; an older install
        // that lacks them is "not ready" and gets them extracted the same way.
        private val modelFiles = listOf("melspectrogram.onnx", "embedding_model.onnx", "hey_zynk.onnx", "silero_vad.onnx", "generic_negatives.json")

        private fun modelsPresent(): Boolean =
            modelFiles.all { val f = File(modelDir, it); f.exists() && f.length() > 0L }

        /** Copy any missing model out of assets. Idempotent, and small enough to run inline. */
        private fun extractModelsFromAssets() {
            modelDir.mkdirs()
            for (name in modelFiles) {
                val dest = File(modelDir, name)
                if (dest.exists() && dest.length() > 0L) continue
                assets.open("wake-word-models/$name").use { input ->
                    FileOutputStream(dest).use { output -> input.copyTo(output) }
                }
            }
        }

        @JavascriptInterface
        fun isModelReady(): Boolean {
            if (modelsPresent()) return true
            // Extract on demand, so the "voice models needed" panel never has to appear.
            return try {
                extractModelsFromAssets()
                modelsPresent()
            } catch (_: Exception) {
                false
            }
        }

        /** The app's Stop button: cut native speech now. The web-side stopTts() only
         *  ever stopped the WebView's own audio, so a native reply was unstoppable
         *  short of force-closing the app (OnePlus, 2026-09-04). */
        @JavascriptInterface
        fun stopSpeaking() {
            NativeVoiceAnswerer.stopSpeaking()
        }

        @JavascriptInterface
        fun isNativeSpeaking(): Boolean = NativeVoiceAnswerer.speaking

        /** The listener's state: off, loading, listening, dictating, turn, paused. */
        @JavascriptInterface
        fun state(): String = WakeWordService.instance?.state()?.name?.lowercase() ?: "off"

        /** Hands-free exchanges finished since the page last asked, as a JSON array of
         *  {sessionId, question, answer, at}. The page appends those belonging to the
         *  thread on screen. Nudged via window.__nativeTurns when one completes, and
         *  drained again on resume because a nudge to a paused WebView is lost. */
        @JavascriptInterface
        fun drainNativeTurns(): String = NativeVoiceAnswerer.drainTurnsJson()

        /** Breadcrumbs from the page into logcat (tag ZynkWeb). WebView console output
         *  was not reaching logcat on the OnePlus, and some bugs (chat autoscroll) leave
         *  no other trace. */
        @JavascriptInterface
        fun log(message: String) { Log.i("ZynkWeb", message) }

        @JavascriptInterface
        fun start(threshold: Float) {
            if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.RECORD_AUDIO)
                != PackageManager.PERMISSION_GRANTED) {
                fire("window.__wakeWordError&&window.__wakeWordError('Microphone permission required');")
                return
            }
            // Push native speaking state into the WebView so Stop enables/disables with it.
            NativeVoiceAnswerer.onSpeakingChanged = { on ->
                fire("window.__nativeSpeaking&&window.__nativeSpeaking(${if (on) "true" else "false"});")
            }
            NativeVoiceAnswerer.onTurnCompleted = { fire("window.__nativeTurns&&window.__nativeTurns();") }
            // The listener's state, pushed on every change (2026-10-20 rebuild).
            WakeWordService.onStateChanged = { s -> fire("window.__wakeWordState&&window.__wakeWordState('$s');") }
            ZynkTimer.onChanged = { fire("window.__timerChanged&&window.__timerChanged();") }
            WakeBoot.setHeyZynkEnabled(this@MainActivity, true, threshold)
            WakeBoot.cancelNotice(this@MainActivity)
            val intent = Intent(this@MainActivity, WakeWordService::class.java).apply {
                putExtra("threshold", threshold)
                putExtra("modelDir", modelDir.absolutePath)
            }
            // The page's JS keeps running while the app is in the background, so this
            // can be called with the app not visible; Android 12+ then throws
            // ForegroundServiceStartNotAllowedException at the caller. Report it to
            // the page instead of crashing.
            try {
                ContextCompat.startForegroundService(this@MainActivity, intent)
            } catch (e: Exception) {
                Log.w("WakeWordBridge", "Could not start the wake-word service now: ${e.javaClass.simpleName}: ${e.message}")
                fire("window.__wakeWordError&&window.__wakeWordError('Wake word could not start while the app is in the background; open the app and try again');")
            }
        }

        @JavascriptInterface
        fun stop() {
            WakeBoot.setHeyZynkEnabled(this@MainActivity, false, 0.72f)
            stopService(Intent(this@MainActivity, WakeWordService::class.java))
        }

        /** "Start listening when the phone starts" (Voice page). */
        @JavascriptInterface fun startOnBoot(): Boolean = WakeBoot.startOnBoot(this@MainActivity)
        @JavascriptInterface fun setStartOnBoot(on: Boolean) { WakeBoot.setStartOnBoot(this@MainActivity, on) }

        // Kept under its original name because App.jsx calls WakeWordBridge.downloadModels().
        // Nothing is downloaded in the normal path any more — the models are unpacked from
        // the APK, which is effectively instant. The remote fetch survives only as a
        // fallback for a build that somehow shipped without the assets.
        @JavascriptInterface
        fun downloadModels() {
            Thread {
                try {
                    fire("window.__wakeWordDownloadProgress&&window.__wakeWordDownloadProgress(0);")

                    try {
                        extractModelsFromAssets()
                    } catch (assetError: Exception) {
                        modelDir.mkdirs()
                        val base = "https://github.com/MSkill1/zynkbot/releases/download/wake-word-models"
                        modelFiles.forEachIndexed { idx, name ->
                            val dest = File(modelDir, name)
                            if (!dest.exists()) {
                                downloadFile("$base/$name", dest) { pct ->
                                    val overall = (idx * 33 + pct / 3)
                                    fire("window.__wakeWordDownloadProgress&&window.__wakeWordDownloadProgress($overall);")
                                }
                            }
                        }
                    }

                    fire("window.__wakeWordDownloadProgress&&window.__wakeWordDownloadProgress(100);")
                    fire("window.__wakeWordModelReady&&window.__wakeWordModelReady();")
                } catch (e: Exception) {
                    val msg = (e.message ?: "model setup failed").replace("'", "\\'")
                    fire("window.__wakeWordDownloadError&&window.__wakeWordDownloadError('$msg');")
                }
            }.start()
        }

        private fun downloadFile(url: String, dest: File, progress: (Int) -> Unit) {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connect()
            val total = conn.contentLength.toLong()
            var read = 0L
            FileOutputStream(dest).use { fos ->
                conn.inputStream.use { inp ->
                    val buf = ByteArray(8192)
                    var n = inp.read(buf)
                    while (n != -1) {
                        fos.write(buf, 0, n)
                        read += n
                        if (total > 0) progress(((read * 100) / total).toInt())
                        n = inp.read(buf)
                    }
                }
            }
        }

        private fun fire(js: String) {
            val wv = webViewRef?.get() ?: return
            wv.post { wv.evaluateJavascript(js, null) }
        }
    }

    /** Typed or dictated clock commands from the page. Since 2026-10-25 they run through
     *  VoiceCommands/ZynkTimer, the same code as hands-free, and each call returns the
     *  line to show (and speak) in the chat. */
    inner class VoiceCommandBridge {
        private fun run(cmd: VoiceCommands.Cmd): String {
            val ok = VoiceCommands.execute(this@MainActivity, cmd)
            if (ok && (cmd is VoiceCommands.Cmd.Timer || cmd is VoiceCommands.Cmd.Alarm)) offerFullScreenSwitch()
            return if (ok) VoiceCommands.confirmation(this@MainActivity, cmd) else VoiceCommands.FAILED_LINE
        }
        /** The Stop page over the lock screen (TimerStopActivity) needs the full-screen
         *  permission, which Android 14+ lets Google Play or the user switch off. Once, after
         *  the first timer or alarm set in the app, open that switch when it is off; the ring
         *  and its notification work either way. */
        private fun offerFullScreenSwitch() {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return
            val prefs = getSharedPreferences("zynk_timer", Context.MODE_PRIVATE)
            if (prefs.getBoolean("asked_full_screen", false)) return
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            if (nm.canUseFullScreenIntent()) return
            prefs.edit().putBoolean("asked_full_screen", true).apply()
            runOnUiThread {
                try {
                    android.widget.Toast.makeText(this@MainActivity, "Allow Zynkbot to show its Stop page when a timer goes off", android.widget.Toast.LENGTH_LONG).show()
                    startActivity(Intent(android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, android.net.Uri.parse("package:$packageName")))
                } catch (e: Exception) { android.util.Log.w("VoiceCmd", "full-screen settings: ${e.message}") }
            }
        }
        @JavascriptInterface fun setTimer(seconds: Int): String = run(VoiceCommands.Cmd.Timer(seconds))
        @JavascriptInterface fun setAlarm(hour: Int, minute: Int, label: String): String = run(VoiceCommands.Cmd.Alarm(hour, minute))
        @JavascriptInterface fun startStopwatch(): String = run(VoiceCommands.Cmd.Stopwatch)
        @JavascriptInterface fun cancelTimer(seconds: Int): String = run(VoiceCommands.Cmd.CancelTimer(seconds))
        @JavascriptInterface fun cancelTimerById(id: Int) { ZynkTimer.cancelById(this@MainActivity, "timer", id) }
        @JavascriptInterface fun cancelAlarm(hour: Int, minute: Int): String = run(VoiceCommands.Cmd.CancelAlarm(hour, minute))
        @JavascriptInterface fun cancelAlarmById(id: Int) { ZynkTimer.cancelById(this@MainActivity, "alarm", id) }
        @JavascriptInterface fun checkAlarm(): String = run(VoiceCommands.Cmd.CheckAlarm)
        @JavascriptInterface fun checkTimer(): String = run(VoiceCommands.Cmd.CheckTimer)
        @JavascriptInterface fun stopStopwatch(): String = run(VoiceCommands.Cmd.StopwatchStop)
        @JavascriptInterface fun resetStopwatch(): String = run(VoiceCommands.Cmd.StopwatchReset)
        @JavascriptInterface fun checkStopwatch(): String = run(VoiceCommands.Cmd.CheckStopwatch)
        @JavascriptInterface fun stopRinging() { ZynkTimer.stopRinging(this@MainActivity) }
        @JavascriptInterface fun timerState(): String = ZynkTimer.stateJson(this@MainActivity)
        @JavascriptInterface fun canScheduleExact(): Boolean = ZynkTimer.canScheduleExact(this@MainActivity)
        /** The "Alarms & reminders" switch for this app (Android 12+). */
        @JavascriptInterface
        fun openExactAlarmSettings() {
            runOnUiThread {
                try {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        startActivity(Intent(android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, android.net.Uri.parse("package:$packageName")))
                    }
                } catch (e: Exception) { android.util.Log.w("VoiceCmd", "exact alarm settings: ${e.message}") }
            }
        }
    }

    private fun launchCamera() {
        try {
            val photoFile = File.createTempFile("zynk_photo_", ".jpg", cacheDir)
            cameraOutputPath = photoFile.absolutePath
            val uri = FileProvider.getUriForFile(
                this,
                "${packageName}.fileprovider",
                photoFile
            )
            takePictureLauncher.launch(uri)
        } catch (e: Exception) {
            val wv = webViewRef?.get() ?: return
            val msg = (e.message ?: "camera failed").replace("'", "\\'")
            wv.post { wv.evaluateJavascript(
                "window.__camReject&&window.__camReject('$msg');window.__camResolve=null;window.__camReject=null;", null) }
        }
    }

    inner class AndroidBarcodeBridge {
        @JavascriptInterface
        fun scan() {
            runOnUiThread {
                if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
                    requestScanPermission.launch(Manifest.permission.CAMERA)
                } else {
                    scanLauncher.launch(Intent(this@MainActivity, ScanActivity::class.java))
                }
            }
        }
    }

    inner class AndroidCameraBridge {
        @JavascriptInterface
        fun takePicture() {
            runOnUiThread {
                if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.CAMERA)
                    != PackageManager.PERMISSION_GRANTED) {
                    requestCameraPermission.launch(Manifest.permission.CAMERA)
                } else {
                    launchCamera()
                }
            }
        }
    }

    private fun resolveUri(uri: Uri): String? {
        return try {
            val docId = DocumentsContract.getTreeDocumentId(uri)
            val colon = docId.indexOf(':')
            if (colon >= 0) {
                val volume = docId.substring(0, colon)
                val path = docId.substring(colon + 1)
                when (volume) {
                    "primary" -> "/storage/emulated/0/$path"
                    else -> "/storage/$volume/$path"
                }
            } else null
        } catch (e: Exception) { null }
    }

    // Class-level helpers used by lifecycle methods (inner class versions are private)
    private fun fireJs(js: String) {
        val wv = webViewRef?.get() ?: return
        wv.post { wv.evaluateJavascript(js, null) }
    }
    private fun escJs(s: String) = s.replace("\\", "\\\\").replace("'", "\\'")

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)   // onResume reads the extras (open_assistant_picker)
    }

    // Back used to finish the activity, and Tauri's Android runtime then exits the whole
    // process — taking the sync server and the hands-free service's Rust side with it, so
    // the phone neither served nor synced until the app was opened again (first outbox
    // device pass, 2026-10-01). Send the app to the background instead, as Home does; the
    // foreground service and the server keep running.
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (!moveTaskToBack(true)) super.onBackPressed()
    }

    /**
     * Ask once, from the second start onward, to leave Zynkbot out of battery
     * optimisation. Without it Android (OnePlus/ColorOS most of all) freezes or kills
     * the app a few hours after it leaves the screen, and sync stops until it is
     * opened again: on 2026-10-07 the OnePlus logged nothing from 07:55 to 10:21 UTC
     * and no other device could reach it (KI-087). "Unrestricted" only lets the app
     * keep doing what it does on screen — three small sync requests a minute — it
     * does not make it do more. The second start, not the first, so onboarding's own
     * permission dialogs are not crowded. The system dialog does the explaining;
     * declining is remembered and never asked again (Settings → Battery can change it).
     * Google Play restricts REQUEST_IGNORE_BATTERY_OPTIMIZATIONS to apps whose core
     * function needs it; sync between the user's own devices is that case, and it goes
     * on the Play declaration list with the foreground-service types (roadmap).
     */
    private fun maybeAskBatteryExemption() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        val prefs = getSharedPreferences(POWER_PREFS, Context.MODE_PRIVATE)
        val starts = prefs.getInt(POWER_PREFS_STARTS, 0) + 1
        prefs.edit().putInt(POWER_PREFS_STARTS, starts).apply()
        if (prefs.getBoolean(POWER_PREFS_ASKED, false) || starts < 2) return
        val pm = getSystemService(Context.POWER_SERVICE) as android.os.PowerManager
        if (pm.isIgnoringBatteryOptimizations(packageName)) return
        prefs.edit().putBoolean(POWER_PREFS_ASKED, true).apply()
        try {
            @Suppress("BatteryLife")
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
            Log.i(TAG_LIFECYCLE, "battery exemption: asked (start #$starts)")
        } catch (e: Exception) {
            Log.w(TAG_LIFECYCLE, "battery exemption: could not open the system dialog: $e")
        }
    }

    override fun onResume() {
        super.onResume()
        isInForeground = true
        // Coming back from another app the keyboard was up over the settings (Matt,
        // 2026-10-25): drop focus so it stays down until the message box is tapped.
        try { webViewRef?.get()?.evaluateJavascript("document.activeElement&&document.activeElement.blur&&document.activeElement.blur();window.__zynkResumed&&window.__zynkResumed();", null) } catch (_: Exception) {}
        Log.i(TAG_LIFECYCLE, "onResume — isInForeground=true")
        ZynkNotify.cancel(this)
        maybeAskBatteryExemption()
        // A file arrived through the Files app or the Share button while we were away.
        if (ZynkShareProvider.takeChanged(this)) {
            webViewRef?.get()?.let { wv ->
                wv.post { wv.evaluateJavascript("window.__zynkShareChanged&&window.__zynkShareChanged();", null) }
            }
        }
        // Android may have destroyed and recreated this window's surface while we
        // were in another activity (16 s in Settings during onboarding did it — the
        // window came back NO_SURFACE -> DRAW_PENDING). Tauri's base activity only
        // resumes plugins; nothing asked the WebView to draw into the new surface,
        // so it stayed black until the next touch generated input (OnePlus fresh
        // install, 2026-09-11, twice). Make sure it is running and force a frame.
        // Resume-side only: pausing the WebView in onPause would stop the JS the
        // hands-free path relies on while the app is in the background.
        webViewRef?.get()?.let { wv ->
            wv.onResume()
            wv.resumeTimers()
            wv.post {
                wv.requestLayout()
                wv.invalidate()
                // Hands-free exchanges finished while the page was paused are queued
                // in NativeVoiceAnswerer; the nudge sent at the time may have landed
                // on a WebView that was not running JS. Ask again now that it is.
                wv.evaluateJavascript("window.__nativeTurns&&window.__nativeTurns();", null)
            }
        }
        // The surface may not exist yet at this point; onWindowFocusChanged finishes
        // the job once it does (see there).
        surfaceMayBeStale = true
        // Back from the system assistant-settings screen: resume the permission
        // queue exactly where it paused, so onboarding continues in order instead
        // of having raced ahead while the settings screen was up.
        if (awaitingAssistantPick) {
            awaitingAssistantPick = false
            val held = getSystemService(RoleManager::class.java)
                ?.isRoleHeld(RoleManager.ROLE_ASSISTANT) == true
            Log.i("MainActivity", "Back from assistant settings — role held: $held")
            runNextPermissionRequest()
        }
        // Mid-reply and the user opened the app: the in-app Stop button takes over,
        // so drop the assistant session's Z overlay (it would sit over the UI).
        ZynkAssistantSession.current?.hideOverlay()
        // The wake service's "Hands-free needs setup" notification was tapped (KI-051):
        // open the Default-apps picker straight away.
        if (intent?.getBooleanExtra("open_assistant_picker", false) == true) {
            intent.removeExtra("open_assistant_picker")
            openAssistantPicker()
        }
        // The listening notification was tapped while a teaching is unfinished (2027-01-02).
        // The mark is kept for a page that is still starting; a page that is up is told now.
        if (intent?.getBooleanExtra("open_voice_page", false) == true) {
            intent.removeExtra("open_voice_page")
            openVoicePagePending = true
            webViewRef?.get()?.let { wv -> wv.post { wv.evaluateJavascript("window.__openVoicePage&&window.__openVoicePage();", null) } }
        }
    }

    // Set by onResume, consumed by the first onWindowFocusChanged(true) after it.
    @Volatile private var surfaceMayBeStale = false
    // Set by onResume when the listening notification was tapped during an unfinished
    // teaching; taken once by the page (WakeWordBridge.takeOpenVoicePage).
    @Volatile private var openVoicePagePending = false

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!hasFocus || !surfaceMayBeStale) return
        surfaceMayBeStale = false
        // KI-040, second attempt. The invalidate posted from onResume was not enough:
        // Android recreates the window surface AFTER onResume, on the next traversal,
        // so that invalidate can land before there is a surface to draw into, and the
        // WebView's renderer never produces a frame until the first touch (OnePlus
        // fresh install, 2026-09-11 and again 2026-09-12 coming back from the
        // assistant-settings screen: black until tapped). Focus arrives only once the
        // window is attached with its surface. A one-frame visibility toggle makes the
        // compositor render the WebView now, without waiting for input. It runs once
        // per return (the flag), so it does not blink on ordinary focus changes.
        webViewRef?.get()?.let { wv ->
            Log.i("MainActivity", "KI-040: window surface was recreated — forcing a WebView frame")
            // Third attempt (OnePlus/OxygenOS, 2026-09-13): the visibility toggle made the
            // window draw, but the WebView's renderer still produced no frame until a touch.
            // During onboarding the next permission prompt lands on top within 70 ms of the
            // return and focus flaps three times, so the nudge runs now and once more after
            // the dust settles.
            forceWebViewFrame(wv)
            wv.postDelayed({ forceWebViewFrame(wv) }, 400)
        }
    }

    /** Pause/resume the WebView so its compositor re-attaches to the current surface,
     *  blink it for one frame, then make the page paint from inside: a resize event
     *  forces a layout and a compositor commit whatever the view system believes. */
    private fun forceWebViewFrame(wv: WebView) {
        wv.post {
            wv.onPause()
            wv.onResume()
            wv.visibility = View.INVISIBLE
            wv.post {
                wv.visibility = View.VISIBLE
                wv.invalidate()
                wv.evaluateJavascript("window.dispatchEvent(new Event('resize'));", null)
            }
        }
    }

    override fun onPause() {
        super.onPause()
        isInForeground = false
        Log.i(TAG_LIFECYCLE, "onPause — isInForeground=false")
    }

    override fun onWebViewCreate(webView: WebView) {
        webViewRef = WeakReference(webView)
        webView.addJavascriptInterface(FolderPickerBridge(), "AndroidFolderPicker")
        webView.addJavascriptInterface(ZynkbotPathsBridge(), "AndroidPaths")
        webView.addJavascriptInterface(AndroidCameraBridge(), "AndroidCamera")
        webView.addJavascriptInterface(AndroidBarcodeBridge(), "AndroidBarcode")
        webView.addJavascriptInterface(VoskBridge(), "VoskBridge")
        webView.addJavascriptInterface(WakeWordBridge(), "WakeWordBridge")
        webView.addJavascriptInterface(VoiceCommandBridge(), "VoiceCommandBridge")
        ZynkTimer.onChanged = { val wv = webView; wv.post { wv.evaluateJavascript("window.__timerChanged&&window.__timerChanged();", null) } }
        // The page's Stop follows the phone's own voice from the moment the page exists, not
        // only once the page has started the listener: a reply that begins in between, or with
        // "Hey Zynk" off (a spoken timer line), would otherwise never show a Stop (KI-187).
        NativeVoiceAnswerer.onSpeakingChanged = { on ->
            val wv = webView
            wv.post { wv.evaluateJavascript("window.__nativeSpeaking&&window.__nativeSpeaking(${if (on) "true" else "false"});", null) }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        Log.i(TAG_LIFECYCLE, "onCreate, shell fennel-harbor-2203")
        // Rust posts the memory-card notification through this bridge (2026-10-26).
        try { ZynkCore.nativeInit(applicationContext) } catch (e: Throwable) { Log.w(TAG_LIFECYCLE, "nativeInit: ${e.message}") }
        // Reserve the status bar and the gesture bar. Edge-to-edge is mandatory on
        // Android 15+ (targetSdk 36), and the page cannot pad for them itself:
        // env(safe-area-inset-top) is 0 on a phone without a display cutout, so
        // App.css's fallback never applies. A WebView ignores its own padding when it
        // renders (build26 tried that; the header still sat under the clock), so the
        // inset goes on the content frame that holds the WebView, painted in the app's
        // background so both strips blend in.
        val content = findViewById<android.view.ViewGroup>(android.R.id.content)
        content.setBackgroundColor(0xFF181A20.toInt())
        androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(content) { v, insets ->
            val bars = insets.getInsets(
                androidx.core.view.WindowInsetsCompat.Type.systemBars() or
                androidx.core.view.WindowInsetsCompat.Type.displayCutout()
            )
            v.setPadding(0, bars.top, 0, bars.bottom)
            insets
        }
        // The app itself never shows over the lock screen: a locked phone shows its lock
        // screen, whatever was open when it went to sleep. Until 2026-12-19 this place asked
        // to be shown when locked and to turn the screen on. That was left from August, when
        // a wake with the screen off handed its words to this activity. Since 2026-11-04 the
        // assistant session answers "Hey Zynk" and nothing opens this activity over a locked
        // screen, but the lines stayed, and the whole app could be used without unlocking
        // whenever it had been on screen when the phone went to sleep (Mike, issue 37).
        // Only the timer's Stop page (TimerStopActivity) shows over the lock screen.
        // LockScreenTest holds this.
        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.P &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.WRITE_EXTERNAL_STORAGE)
            != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), REQ_WRITE_STORAGE)
        } else {
            ensureShareDir()
        }
        // Requested one at a time: Android only shows one permission dialog per
        // Activity at once, and a navigate-away Settings screen (manage storage)
        // yanks focus from any dialog still pending. Firing all four together
        // silently dropped the microphone request — the one the wake word needs.
        // Microphone goes first since it's the most important permission in the app.
        permissionQueue.addLast { requestRecordAudioIfNeeded() }
        permissionQueue.addLast { requestNotificationPermissionIfNeeded() }
        permissionQueue.addLast { requestAssistantRoleIfNeeded() }
        permissionQueue.addLast { requestLocalNetworkPermissionIfNeeded() }
        // "All files access" (MANAGE_EXTERNAL_STORAGE) is no longer requested: Google
        // Play only grants it to file managers and the like. Files reach ZynkbotShare
        // and the Knowledge Base through the system picker (pickFile / pickDocuments +
        // copyToKnowledgeBase), which needs no permission. See KI-015.
        runNextPermissionRequest()
        extractVoskModelIfNeeded()
        startSyncService()
    }

    // Ask, once per install, to become the phone's digital assistant. This is what
    // gives lock-screen answers and lets the wake-word service survive a reboot
    // without the app being reopened. Uses the launcher API like the other pickers in
    // this file so the sequenced queue advances on the dialog's result (accept,
    // decline, or dismiss alike). Skipped if the role is already held or unavailable.
    //
    // Set when the user is sent to the system assistant-settings screen: the
    // permission queue PAUSES until onResume() sees them back. Fresh-install report
    // (OnePlus, 2026-09-11): the queue used to advance the moment settings opened,
    // so pressing Back landed in the installer mid-download with the role unset —
    // and the only guidance had been a Toast that vanished under the settings screen.
    private var awaitingAssistantPick = false

    private val requestAssistantRole = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        // Some Android builds refuse the role dialog outright (GrapheneOS Pixel on Android 17,
        // 2026-09-09: "Role is not requestable: android.app.role.ASSISTANT") and the
        // request returns at once with nothing shown. Then the only way to get the
        // role is the system's own picker — explain with a persistent dialog (a Toast
        // is gone in seconds and leaves no instructions), and only open settings on
        // an explicit tap so the user knows where they are going and why.
        val rm = getSystemService(RoleManager::class.java)
        if (rm != null && !rm.isRoleHeld(RoleManager.ROLE_ASSISTANT)) {
            try {
                android.app.AlertDialog.Builder(this)
                    .setTitle("Make Zynkbot your assistant")
                    .setMessage(
                        "To answer \"Hey Zynk\" from the lock screen, Zynkbot must be " +
                        "the phone's digital assistant.\n\n" +
                        "On the next screen: tap Digital assistant app, then tap the " +
                        "current assistant (usually Google) to see the list, and choose " +
                        "Zynkbot. Press Back until you are back in Zynkbot.\n\n" +
                        "You can also do this later: Settings → Apps → " +
                        "Default apps → Digital assistant app.")
                    .setPositiveButton("Open settings") { _, _ ->
                        awaitingAssistantPick = true
                        if (!openAssistantPicker()) {
                            awaitingAssistantPick = false
                            runNextPermissionRequest()
                        }
                        // Otherwise the queue resumes in onResume() when the user returns.
                    }
                    .setNegativeButton("Not now") { _, _ -> runNextPermissionRequest() }
                    .setOnCancelListener { runNextPermissionRequest() }
                    .show()
                return@registerForActivityResult
            } catch (e: Exception) {
                Log.w("MainActivity", "Assistant fallback dialog failed: ${e.message}")
            }
        }
        runNextPermissionRequest()
    }

    private fun requestAssistantRoleIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val prefs = getSharedPreferences("zynkbot_setup", MODE_PRIVATE)
            val rm = getSystemService(RoleManager::class.java)
            val asked = prefs.getBoolean("asked_assistant_role", false)
            if (rm != null && !asked
                && rm.isRoleAvailable(RoleManager.ROLE_ASSISTANT)
                && !rm.isRoleHeld(RoleManager.ROLE_ASSISTANT)) {
                prefs.edit().putBoolean("asked_assistant_role", true).apply()
                try {
                    requestAssistantRole.launch(rm.createRequestRoleIntent(RoleManager.ROLE_ASSISTANT))
                    return
                } catch (e: Exception) {
                    Log.w("MainActivity", "Assistant role request failed: ${e.message}")
                }
            }
        }
        runNextPermissionRequest()
    }

    // The screen that actually lets the user CHOOSE an assistant. Verified on the
    // OnePlus (OxygenOS, Android 16, 2026-09-11): the native role request is refused
    // ("Role is not requestable: android.app.role.ASSISTANT" — same as GrapheneOS),
    // and Settings.ACTION_VOICE_INPUT_SETTINGS opens Settings$ManageAssistActivity,
    // an overview that only SHOWS the current assistant with no way to pick another —
    // two fresh installs dead-ended there. MANAGE_DEFAULT_APPS_SETTINGS opens
    // PermissionController's default-app category list; "Digital assistant app" on
    // it is the per-role radio list with Zynkbot in it (the dialog text says so).
    // This is the screen a third-party app can reach: the direct per-role intent
    // (MANAGE_DEFAULT_APP + role name) opens the list itself but is privileged —
    // "requires android.permission.MANAGE_ROLE_HOLDERS" from an app; it only worked
    // from `adb shell am start` because the shell has that permission — so it is not
    // attempted. The old overview stays as a last resort for devices without the
    // category list.
    private fun openAssistantPicker(): Boolean {
        val attempts = listOf(
            Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS),
            Intent(Settings.ACTION_VOICE_INPUT_SETTINGS),
        )
        for (intent in attempts) {
            try {
                startActivity(intent)
                Log.i("MainActivity", "Opened assistant picker via ${intent.action}")
                return true
            } catch (e: Exception) {
                Log.w("MainActivity", "Assistant picker ${intent.action} failed: ${e.message}")
            }
        }
        return false
    }

    private val permissionQueue = ArrayDeque<() -> Unit>()

    private fun runNextPermissionRequest() {
        permissionQueue.removeFirstOrNull()?.invoke()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_WRITE_STORAGE &&
            grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
            ensureShareDir()
        }
        if (requestCode == REQ_RECORD_AUDIO || requestCode == REQ_NOTIFICATIONS || requestCode == REQ_LOCAL_NETWORK) {
            runNextPermissionRequest()
        }
    }

    /** The share folder is Zynkbot's own storage location now (ZynkShareProvider, KI-015). */
    private fun zynkShareDir(): File = ZynkShareProvider.shareDir(this)

    private fun ensureShareDir() {
        zynkShareDir()
        migrateOldShareFolder()
        // A .gguf in the Zynkbot folder stays there (2026-10-23). Until then it was moved
        // into the models folder at startup, which took it out of the share and made it
        // impossible to pass on over Wi-Fi (Matt). "Add to my models" in the ZynkLink
        // file list links it into the models folder instead (Rust add_model_from_file).
    }

    /**
     * Until 2026-09-19 the share folder was Download/ZynkbotShare. Move the files we
     * own there into the new location once. Files other apps had put there were never
     * visible to us and cannot be moved; the user re-adds them. The page repoints the
     * share record itself when it sees the new path (ZynkLinkPanel).
     */
    private fun migrateOldShareFolder() {
        val prefs = getSharedPreferences("zynkbot_share", Context.MODE_PRIVATE)
        if (prefs.getBoolean("old_share_migrated", false)) return
        Thread {
            try {
                val old = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "ZynkbotShare")
                val dest = zynkShareDir()
                var moved = 0
                for (f in old.listFiles() ?: emptyArray()) {
                    if (!f.isFile || f.name.endsWith(".part")) continue
                    val target = ZynkShareProvider.uniqueFile(dest, f.name)
                    val ok = f.renameTo(target) || try {
                        f.inputStream().use { i -> target.outputStream().use { o -> i.copyTo(o) } }; f.delete(); true
                    } catch (_: Exception) { target.delete(); false }
                    if (ok) moved++
                }
                if (moved > 0) { Log.i("Zynkbot", "Share: moved $moved file(s) from Download/ZynkbotShare"); ZynkShareProvider.markChanged(this) }
            } catch (e: Exception) {
                Log.w("Zynkbot", "Share migration skipped: ${e.message}")
            }
            prefs.edit().putBoolean("old_share_migrated", true).apply()
        }.start()
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_NOTIFICATIONS)
                return
            }
        }
        runNextPermissionRequest()
    }

    // Android 16 (SDK 36) makes LAN access a runtime permission. Without an explicit
    // request, GrapheneOS keeps the auto-grant in REVOKE_WHEN_REQUESTED state and
    // silently blocks connections to 192.168.x.x / 10.x.x.x, breaking ZynkSync pairing.
    // Requesting it here converts the compat auto-grant into a user-affirmed grant.
    private fun requestLocalNetworkPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= 36) {
            try {
                if (ContextCompat.checkSelfPermission(this, PERM_ACCESS_LOCAL_NETWORK)
                    != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(arrayOf(PERM_ACCESS_LOCAL_NETWORK), REQ_LOCAL_NETWORK)
                    return
                }
            } catch (_: Exception) {
                // Older devices without the permission constant will throw — ignore.
            }
        }
        runNextPermissionRequest()
    }

    private fun extractVoskModelIfNeeded() {
        val modelDir = File(filesDir, "vosk-model")
        if (modelDir.exists() && modelDir.list()?.isNotEmpty() == true) return
        Thread {
            try {
                copyAssetDir("vosk-model", modelDir)
            } catch (e: Exception) {
                android.util.Log.e("VoskModel", "Failed to extract bundled model: ${e.message}")
            }
        }.start()
    }

    private fun copyAssetDir(assetPath: String, destDir: File) {
        val children = assets.list(assetPath) ?: return
        if (children.isEmpty()) {
            destDir.parentFile?.mkdirs()
            assets.open(assetPath).use { input -> FileOutputStream(destDir).use { input.copyTo(it) } }
        } else {
            destDir.mkdirs()
            for (child in children) {
                copyAssetDir("$assetPath/$child", File(destDir, child))
            }
        }
    }

    private fun requestRecordAudioIfNeeded() {
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
        } else {
            runNextPermissionRequest()
        }
    }

    private fun startSyncService() {
        val intent = Intent(this, SyncForegroundService::class.java)
        try {
            ContextCompat.startForegroundService(this, intent)
        } catch (e: Exception) {
            // Android 12+ refuses a foreground-service start from the background
            // (ForegroundServiceStartNotAllowedException). The sync server itself
            // runs in the Rust core regardless; only the notification is lost.
            Log.w(TAG_LIFECYCLE, "Sync foreground service not started: ${e.javaClass.simpleName}: ${e.message}")
        }
    }
}

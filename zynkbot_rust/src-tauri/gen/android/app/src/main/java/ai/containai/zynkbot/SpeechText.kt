package ai.containai.zynkbot

/**
 * Two small rules of the phone's own voice, kept apart from the Android classes so that
 * they can be tested on the desktop (KI-195, 2026-12-16).
 *
 * 1. A web address is not for the ear. The speech engine spells one out a character at a
 *    time, so a reply with a search result's address went on for minutes. What is said
 *    instead is the name of the site: "https://www.example.com/a/b?c=d" becomes
 *    "example.com". The chat keeps the whole address. The page's copy of this rule is in
 *    useVoiceSession.js (cleanForSpeech).
 *
 * 2. How long the answerer waits for the engine. It used to wait 60 seconds from the end
 *    of the reply, whatever the engine was doing; a reply longer than that was still being
 *    spoken when the wait ran out, the app reported "not speaking", and the page's Stop
 *    went away with speech still coming out. Now the wait lasts as long as the engine
 *    gives a sign of speech, and ends only after [SpeechWait.STALL_MS] without one, or at
 *    [SpeechWait.MAX_MS] in all. When it ends that way the engine is silenced, so speech
 *    never outlives its Stop.
 */
internal object SpeechText {
    private val ADDRESS = Regex("(?i)\\b(?:https?://|www\\.)([^\\s/?#<>()\\[\\]\"']+)[^\\s<>()\\[\\]\"']*")
    private const val ENDS = ".,;:!?"

    fun withoutAddresses(text: String): String = ADDRESS.replace(text) { m ->
        val site = m.groupValues[1].lowercase().removePrefix("www.").substringBefore(':').trimEnd { it in ENDS }
        // The full stop or comma that closed the sentence stays, so the engine still pauses.
        val tail = m.value.takeLastWhile { it in ENDS }
        if (site.isEmpty()) " " else site + tail
    }
}

internal object SpeechWait {
    /** No sign of speech for this long: the engine has stopped without saying so. */
    const val STALL_MS = 60_000L
    /** No answer is read for longer than this. */
    const val MAX_MS = 20 * 60_000L

    /** True when the wait should end with sentences still unsaid. [lastSign] is the last
     *  moment the engine began, finished or was found speaking a sentence. */
    fun givesUp(now: Long, started: Long, lastSign: Long, stallMs: Long = STALL_MS, maxMs: Long = MAX_MS): Boolean =
        now - lastSign >= stallMs || now - started >= maxMs

    /** The watchdog's question: is a turn that has been open for [openMs] stuck? Past
     *  [turnMaxMs] it is, unless the answer is still being spoken; a spoken answer gets
     *  [MAX_MS] more and no longer. */
    fun turnExpired(openMs: Long, soundNow: Boolean, turnMaxMs: Long): Boolean =
        openMs > turnMaxMs && (!soundNow || openMs > turnMaxMs + MAX_MS)
}

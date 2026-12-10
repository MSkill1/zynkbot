package ai.containai.zynkbot

/**
 * What of a model's reply is ever handed to the speech engine. Kept apart from the engine so
 * it can be tested without a phone.
 *
 * A model that judges hands-free words "not for it" replies `NO_QUERY`. That verdict is for
 * the app and is never spoken. Until 2026-12-09 it was: the answerer dropped the text and then
 * handed the whole reply to `finish`, which, finding nothing spoken and nothing waiting, took
 * the reply back and said the words "no query" (KI-166; Matt: "it just said no query").
 */
internal object SpokenReply {
    const val NO_QUERY = "NO_QUERY"

    /** The reply is the verdict that the words were not for the assistant. */
    fun isVerdict(reply: String): Boolean = reply.trim().startsWith(NO_QUERY)

    /**
     * What `finish` takes from the whole reply when nothing of it was streamed: the reply
     * itself for a model that does not stream, and nothing at all once the text was dropped
     * or when the reply is the verdict.
     */
    fun atFinish(fullReply: String, nothingStreamed: Boolean, dropped: Boolean): String =
        if (!nothingStreamed || dropped || isVerdict(fullReply)) "" else fullReply
}

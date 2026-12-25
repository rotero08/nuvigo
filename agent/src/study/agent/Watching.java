package study.agent;

import java.time.OffsetDateTime;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Tells the program what is being watched and where its credits start, for the logs in trackers. TrackingTransformer.java
 * has Nuvio call this whenever it keeps how far a video is: at its start, every minute, after a jump and at its end.
 */
public final class Watching {
    /** One after another, and never on the thread that draws. */
    private static final ExecutorService POST = Executors.newSingleThreadExecutor(work -> {
        Thread thread = new Thread(work, "study tools watching");
        thread.setDaemon(true);
        return thread;
    });
    private static final String[] TEXTS = {"contentType", "parentMetaId", "videoId", "title", "poster"}, NUMBERS = {"seasonNumber", "episodeNumber"};

    private Watching() {}

    /** `session` is what plays, `snapshot` how far it is, `end` where the credits start, in percent, or null. */
    public static void saved(Object session, Object snapshot, Double end) {
        try {
            StringBuilder text = new StringBuilder("{");
            for (String name : TEXTS) text.append(Backend.quote(name)).append(':').append(Backend.quote(get(session, name))).append(',');
            for (String name : NUMBERS) text.append(Backend.quote(name)).append(':').append(get(session, name) instanceof Integer n ? n : null).append(',');
            for (String name : new String[] {"durationMs", "positionMs"}) text.append(Backend.quote(name)).append(':').append(get(snapshot, name) instanceof Long n ? n : null).append(',');
            text.append("\"end\":").append(end == null || !Double.isFinite(end) ? null : end);
            // The program has no other way to know the day where the user is.
            text.append(",\"offset\":").append(OffsetDateTime.now().getOffset().getTotalSeconds()).append('}');
            POST.execute(() -> Backend.post("watching", text.toString()));
        } catch (Throwable t) {
            Log.warn("tracking", t);
            Backend.flag("tracking", t);
        }
    }

    private static Object get(Object from, String field) throws ReflectiveOperationException {
        return from.getClass().getMethod("get" + Character.toUpperCase(field.charAt(0)) + field.substring(1)).invoke(from);
    }
}

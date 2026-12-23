package nuviomemento.agent;

import java.lang.reflect.Method;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.BooleanSupplier;

/** Tells the backend which subtitles the user's addons offer, so any of them can be the second one. */
final class AddonSubtitles {
    private static final AtomicBoolean RUNNING = new AtomicBoolean();
    private static final String[] FIELDS = {"id", "url", "language", "display", "addonName", "label", "title"};

    private AddonSubtitles() {}

    static void watch(ClassLoader loader, BooleanSupplier finished) {
        if (!RUNNING.compareAndSet(false, true)) return;
        Thread thread = new Thread(() -> {
            try {
                Class<?> type = Class.forName("com.nuvio.app.features.player.SubtitleRepository", true, loader);
                Object repository = type.getField("INSTANCE").get(null);
                Object flow = type.getMethod("getAddonSubtitles").invoke(repository);
                Method value = Class.forName("kotlinx.coroutines.flow.StateFlow", false, loader).getMethod("getValue");
                Object last = null;
                do {
                    Object now = value.invoke(flow);
                    if (now != last && now instanceof List<?> list) {
                        if (Backend.post("addon-subtitles", json(list)) != null) last = now;
                    }
                    Thread.sleep(1000);
                } while (!finished.getAsBoolean());
            } catch (Throwable t) {
                Log.warn("addon subtitles", t);
                Backend.flag("addon-subtitles", t);
            } finally {
                RUNNING.set(false);
            }
        }, "nuvio-memento-addon-subtitles");
        thread.setDaemon(true);
        thread.start();
    }

    private static String json(List<?> list) throws ReflectiveOperationException {
        StringBuilder out = new StringBuilder("[");
        for (Object item : list) {
            if (out.length() > 1) out.append(',');
            out.append('{');
            boolean first = true;
            for (String field : FIELDS) {
                Object value;
                try {
                    value = item.getClass()
                        .getMethod("get" + Character.toUpperCase(field.charAt(0)) + field.substring(1)).invoke(item);
                } catch (NoSuchMethodException gone) {
                    continue;
                }
                if (!first) out.append(',');
                first = false;
                out.append(Backend.quote(field)).append(':').append(Backend.quote(value));
            }
            out.append('}');
        }
        return out.append(']').toString();
    }
}

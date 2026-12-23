package nuviomemento.agent;

import java.lang.reflect.Method;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/** Called by the wrapped methods of NativePlayerBridge. Must never throw. */
public final class Hooks {
    private static final Map<String, String> PAGES = new ConcurrentHashMap<>();
    private static final Map<Long, Integer> PLAYERS = new ConcurrentHashMap<>();
    private static final AtomicInteger NEXT = new AtomicInteger(1);
    private static final AtomicBoolean REPORTED = new AtomicBoolean();

    private Hooks() {}

    /** Returns the arguments to use, or null to skip the native call. */
    public static Object[] before(String name, Object bridge, Object[] args) {
        try {
            switch (name) {
                case "create" -> {
                    if (!hasPage(args) && REPORTED.compareAndSet(false, true)) {
                        Backend.flag("page-address", "arguments of these types: " + types(args));
                    }
                    return withOurPage(args);
                }
                case "warmupWebView2" -> {
                    return withOurPage(args);
                }
                case "dispose" -> {
                    Integer id = args.length > 0 ? PLAYERS.remove(args[0]) : null;
                    if (id != null) Backend.post("disposed", "{\"player\":" + id + "}");
                }
                case "setSubtitleVisible" -> {
                    Integer id = PLAYERS.get(args[0]);
                    if (id != null && args[args.length - 1] instanceof Boolean visible) {
                        String answer = Backend.post("visible", "{\"player\":" + id + ",\"visible\":" + visible + "}");
                        if ("handled".equals(answer)) return null;
                    }
                }
                default -> {}
            }
        } catch (Throwable t) {
            Log.warn("hook before " + name, t);
        }
        return args;
    }

    public static Object after(String name, Object bridge, Object[] args, Object result) {
        try {
            switch (name) {
                case "create" -> {
                    if (result instanceof Long handle) {
                        if (handle != 0) attach(handle, bridge);
                    } else {
                        Backend.flag("create", "it answers with " + (result == null ? "nothing" : result.getClass().getName()));
                    }
                }
                case "subtitleTracksJson" -> {
                    if (result instanceof String json && PLAYERS.containsKey(args[0])) {
                        return hideSecondary(json, property(bridge, (Long) args[0], "secondary-sid"));
                    }
                }
                default -> {}
            }
        } catch (Throwable t) {
            Log.warn("hook after " + name, t);
        }
        return result;
    }

    private static boolean isPage(Object argument) {
        return argument instanceof String s && s.startsWith("file:") && s.endsWith("/controls.html");
    }

    private static boolean hasPage(Object[] args) {
        for (Object argument : args) if (isPage(argument)) return true;
        return false;
    }

    private static Object[] withOurPage(Object[] args) {
        for (int i = 0; i < args.length; i++) {
            if (isPage(args[i])) {
                String s = (String) args[i];
                String page = PAGES.get(s);
                if (page == null) {
                    page = Backend.post("page", s);
                    if (page == null || !page.startsWith("file:")) return args;
                    PAGES.put(s, page);
                }
                Object[] changed = args.clone();
                changed[i] = page;
                return changed;
            }
        }
        return args;
    }

    /** Only the types: the values are private. */
    private static String types(Object[] args) {
        StringBuilder out = new StringBuilder();
        for (Object argument : args) {
            if (!out.isEmpty()) out.append(", ");
            String name = argument == null ? "null" : argument.getClass().getSimpleName();
            out.append(name.isEmpty() ? "Object" : name);
        }
        return out.toString();
    }

    private static void attach(long handle, Object bridge) {
        int id = NEXT.getAndIncrement();
        String ipc = Backend.ipcPrefix + id;
        String library;
        try {
            library = Mpv.openIpc(handle, ipc);
        } catch (Throwable t) {
            Log.warn("mpv", t);
            Backend.flag("mpv", t);
            return;
        }
        PLAYERS.put(handle, id);
        Backend.post("created", "{\"player\":" + id + ",\"ipc\":" + Backend.quote(ipc)
            + ",\"libmpv\":" + Backend.quote(library) + "}");
        AddonSubtitles.watch(bridge.getClass().getClassLoader(), PLAYERS::isEmpty);
    }

    /** mpv marks both subtitle tracks as selected. Nuvio only knows about one, so it is shown one. */
    static String hideSecondary(String json, String secondary) {
        if (secondary == null || secondary.isEmpty() || !Character.isDigit(secondary.charAt(0))) return json;
        int at = json.indexOf("\"id\":\"" + secondary + "\"");
        if (at < 0) return json;
        int next = json.indexOf("{\"index\":", at);
        int selected = json.indexOf("\"selected\":true", at);
        if (selected < 0 || (next >= 0 && selected > next)) return json;
        return json.substring(0, selected) + "\"selected\":false" + json.substring(selected + "\"selected\":true".length());
    }

    private static String property(Object bridge, long handle, String name) throws ReflectiveOperationException {
        Method method = bridge.getClass().getMethod("stringProperty", long.class, String.class);
        return (String) method.invoke(bridge, handle, name);
    }
}

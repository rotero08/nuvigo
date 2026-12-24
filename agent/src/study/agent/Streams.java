package study.agent;

import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Makes a video open with the stream that was chosen last, and the next episode with one of the same kind. Nuvio can
 * do both, but only for those who find the two switches in its playback settings, and only with addons that say which
 * of their streams belong together. StreamsTransformer.java has Nuvio call these.
 */
public final class Streams {
    /** What the add-on says about a stream, among it the group of streams that belong together. */
    private static final String HINTS = "behaviorHints", GROUP = "bingeGroup";

    private static final Pattern RESOLUTION = Pattern.compile("(?i)(?<![a-z0-9])(?:(\\d{3,4})[pi]|(4k|uhd)|(fhd|full ?hd))(?![a-z0-9])");
    private static final Pattern CHANGES = Pattern.compile("(?i)s\\d+\\s*[ex]\\d+|\\d+(?:[.,]\\d+)*|[\\s|·•-]+");

    private static volatile Copier stream, hints;

    private Streams() {}

    /** A switch that is on until somebody turns it off in Nuvio's settings. */
    public static Boolean on(Boolean chosen) {
        return chosen == null ? Boolean.TRUE : chosen;
    }

    /**
     * How many seconds Nuvio waits for a stream of the same kind before it shows the list. Its own three seconds are
     * short for an addon that has to search first. They stay when Nuvio picks any stream after them.
     */
    public static Integer patience(String mode, Integer chosen) {
        return chosen == null && (mode == null || mode.equals("MANUAL")) ? Integer.valueOf(8) : chosen;
    }

    public static List<?> grouped(List<?> streams) {
        if (streams == null || streams.isEmpty()) return streams;
        List<Object> all = new ArrayList<>(streams.size());
        for (Object one : streams) all.add(grouped(one));
        return all;
    }

    /** The stream with a group, if its addon has not given it one. */
    public static Object grouped(Object one) {
        try {
            if (stream == null) stream = new Copier(one.getClass(), HINTS);
            Object said = stream.get(one, HINTS);
            if (hints == null) hints = new Copier(said.getClass(), GROUP);
            if (hints.get(said, GROUP) instanceof String group && !group.isBlank()) return one;
            String text = stream.get(one, "description") + "\n" + hints.get(said, "filename");
            return stream.with(one, hints.with(said, group((String) stream.get(one, "addonId"), (String) stream.get(one, "name"), text)));
        } catch (Throwable t) {
            failed(t);
            return one;
        }
    }

    /** What stays the same from one episode to the next: the addon, the resolution, and the name without its numbers. */
    static String group(String addon, String name, String text) {
        String named = name == null ? "" : name;
        Matcher found = RESOLUTION.matcher(named + "\n" + text);
        String resolution = !found.find() ? "" : found.group(1) != null ? found.group(1) : found.group(2) != null ? "2160" : "1080";
        return "study|" + addon + "|" + resolution + "|" + CHANGES.matcher(RESOLUTION.matcher(named).replaceAll(" ")).replaceAll(" ").strip().replaceAll(" +", " ").toLowerCase();
    }

    /** Whether the settings allow to look for streams before they are asked for. */
    public static boolean ahead() {
        return "on".equals(Backend.post("search-ahead", ""));
    }

    public static void failed(Throwable t) {
        Log.warn("streams", t);
        Backend.flag("streams", t);
    }

    /**
     * Copies one of Nuvio's data classes with another value for one field. Its fields are the parameters of its copy
     * function in the same order, however many there are, so a new one in Nuvio changes nothing here.
     */
    private static final class Copier {
        private final Class<?> type;
        private final Method copy;
        private final Object[] arguments;
        private final int place;

        Copier(Class<?> type, String changed) throws NoSuchMethodException, NoSuchFieldException {
            this.type = type;
            List<Field> fields = Arrays.stream(type.getDeclaredFields()).filter(f -> !Modifier.isStatic(f.getModifiers())).toList();
            int at = fields.indexOf(type.getDeclaredField(changed)), masks = (fields.size() + 31) / 32;
            List<Class<?>> shape = new ArrayList<>(List.of(type));
            for (Field field : fields) shape.add(field.getType());
            for (int i = 0; i < masks; i++) shape.add(int.class);
            shape.add(Object.class);
            copy = type.getMethod("copy$default", shape.toArray(Class<?>[]::new));
            place = 1 + at;
            arguments = new Object[shape.size()];
            for (int i = 1; i <= fields.size(); i++) arguments[i] = nothing(shape.get(i));
            // A bit says that the value stays as it is.
            for (int i = 0; i < masks; i++) arguments[1 + fields.size() + i] = at / 32 == i ? ~(1 << at % 32) : -1;
        }

        private static Object nothing(Class<?> type) {
            return type == boolean.class ? (Object) false : type == int.class ? (Object) 0 : type == long.class ? (Object) 0L
                : type == float.class ? (Object) 0f : type == double.class ? (Object) 0d : null;
        }

        Object get(Object from, String field) throws ReflectiveOperationException {
            return type.getMethod("get" + Character.toUpperCase(field.charAt(0)) + field.substring(1)).invoke(from);
        }

        Object with(Object from, Object value) throws IllegalAccessException, InvocationTargetException {
            Object[] all = arguments.clone();
            all[0] = from;
            all[place] = value;
            return copy.invoke(null, all);
        }
    }
}

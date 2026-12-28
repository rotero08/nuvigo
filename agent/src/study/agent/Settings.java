package study.agent;

/** What the pages in Nuvio's settings tell the agent when something goes wrong in them. */
public final class Settings {
    /** The Kotlin that draws our pages. */
    private static final String[] PARTS = {"study.door.", "study.page."};

    /** The study tools are on the screen, so an exception there is most likely theirs. */
    public static volatile boolean shown;

    private static boolean watching;

    private Settings() {}

    public static void log(Throwable t) {
        Log.warn("settings", t);
    }

    /** Keeps our pages away from this version of Nuvio until one of the two is updated. */
    public static void failed(Throwable t) {
        log(t);
        String found = t + place(t, PARTS);
        new Thread(() -> Backend.flag("settings", found), "study tools flag").start();
    }

    /** Whether something of ours was running. */
    public static boolean ours(Throwable t) {
        return !place(t, PARTS).isEmpty();
    }

    /** Where in one of these parts something was thrown, or nothing if it was elsewhere. */
    static String place(Throwable t, String... parts) {
        for (Throwable cause = t; cause != null; cause = cause.getCause()) {
            for (StackTraceElement frame : cause.getStackTrace()) {
                for (String part : parts) if (frame.getClassName().startsWith(part)) return ", in " + frame;
            }
        }
        return "";
    }

    /** Compose closes the window after an exception and passes it on to here. The next start is then without what threw it. */
    static synchronized void watch() {
        if (watching) return;
        watching = true;
        Thread.UncaughtExceptionHandler before = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, t) -> {
            if (!place(t, "study.advice.").isEmpty()) Advice.failed(t);
            else if (!place(t, "study.title.").isEmpty()) TitleTransformer.failed(t);
            else if (ours(t) || shown && thread.getName().startsWith("AWT-EventQueue")) failed(t);
            if (before != null) {
                before.uncaughtException(thread, t);
            } else {
                System.err.print("Exception in thread \"" + thread.getName() + "\" ");
                t.printStackTrace();
            }
        });
    }
}

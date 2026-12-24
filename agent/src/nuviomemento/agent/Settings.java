package nuviomemento.agent;

/** What the pages in Nuvio's settings tell the agent when something goes wrong in them. */
public final class Settings {
    /** The study tools are on the screen, so an exception there is most likely theirs. */
    public static volatile boolean shown;

    private Settings() {}

    public static void log(Throwable t) {
        Log.warn("settings", t);
    }

    /** Keeps our pages away from this version of Nuvio until one of the two is updated. */
    public static void failed(Throwable t) {
        log(t);
        String found = t + place(t);
        new Thread(() -> Backend.flag("settings", found), "nuvio-memento flag").start();
    }

    /** Whether something of ours was running. */
    public static boolean ours(Throwable t) {
        return !place(t).isEmpty();
    }

    private static String place(Throwable t) {
        for (Throwable cause = t; cause != null; cause = cause.getCause()) {
            for (StackTraceElement frame : cause.getStackTrace()) {
                if (frame.getClassName().startsWith("nuviomemento.door.") || frame.getClassName().startsWith("nuviomemento.page.")) return ", in " + frame;
            }
        }
        return "";
    }

    /** Compose closes the window after an exception and passes it on to here. The next start is then without our pages. */
    static void watch() {
        Thread.UncaughtExceptionHandler before = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, t) -> {
            if (ours(t) || shown && thread.getName().startsWith("AWT-EventQueue")) failed(t);
            if (before != null) {
                before.uncaughtException(thread, t);
            } else {
                System.err.print("Exception in thread \"" + thread.getName() + "\" ");
                t.printStackTrace();
            }
        });
    }
}

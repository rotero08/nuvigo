package study.agent;

final class Log {
    private static final boolean DEBUG = "1".equals(System.getenv("STUDY_TOOLS_DEBUG"));

    private Log() {}

    static void info(String message) {
        if (DEBUG) System.err.println("[Nuvigo] " + message);
    }

    static void warn(String message, Throwable t) {
        System.err.println("[Nuvigo] " + message + (t == null ? "" : ": " + t));
        if (DEBUG && t != null) t.printStackTrace();
    }
}

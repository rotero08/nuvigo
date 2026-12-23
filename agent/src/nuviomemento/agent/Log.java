package nuviomemento.agent;

final class Log {
    private static final boolean DEBUG = "1".equals(System.getenv("NUVIO_MEMENTO_DEBUG"));

    private Log() {}

    static void info(String message) {
        if (DEBUG) System.err.println("[nuvio-memento] " + message);
    }

    static void warn(String message, Throwable t) {
        System.err.println("[nuvio-memento] " + message + (t == null ? "" : ": " + t));
        if (DEBUG && t != null) t.printStackTrace();
    }
}

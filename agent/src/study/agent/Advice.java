package study.agent;

import java.util.function.Consumer;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Keeps up with what the program recommends and knows about the learner (src/advice.rs), for agent/advice/Advice.kt.
 * AdviceTransformer.java has Nuvio call that.
 */
public final class Advice {
    private static final Pattern REVISION = Pattern.compile("\"revision\":(\\d+)");

    /** Something went wrong, so Nuvio stays as it is from now on. */
    public static volatile boolean broken;

    private static String state;
    private static Consumer<String> listener;

    private Advice() {}

    static void start() {
        Thread thread = new Thread(Advice::follow, "study tools advice");
        thread.setDaemon(true);
        thread.start();
    }

    /** The program answers when something has changed. */
    private static void follow() {
        String known = "0";
        while (true) {
            long start = System.nanoTime();
            String said = ask("{\"do\":\"get\",\"after\":" + known + "}", 30);
            Matcher revision = REVISION.matcher(said == null ? "" : said);
            if (revision.find()) {
                known = revision.group(1);
                hear(said);
            } else if (System.nanoTime() - start < 1_000_000_000) {
                try {
                    Thread.sleep(3000);
                } catch (InterruptedException e) {
                    return;
                }
            }
        }
    }

    private static synchronized void hear(String said) {
        state = said;
        if (listener != null) listener.accept(said);
    }

    /** What the program says now, and from then on everything that changes. */
    public static synchronized void listen(Consumer<String> to) {
        listener = to;
        if (state != null) to.accept(state);
    }

    /** Asks the program, and waits for its answer. It is null without one. */
    public static String ask(String question, int seconds) {
        return Backend.post("advice", question, seconds * 1000);
    }

    /** Keeps our part of these pages away from this version of Nuvio until one of the two is updated. */
    public static void failed(Throwable t) {
        broken = true;
        Log.warn("advice", t);
        String found = t + Settings.place(t, "study.advice.");
        new Thread(() -> Backend.flag("advice", found), "study tools flag").start();
    }
}

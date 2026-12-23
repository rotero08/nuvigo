package nuviomemento.agent;

import java.util.List;
import java.util.function.Function;

final class Needs {
    private Needs() {}

    static List<String> missing(Function<String, byte[]> classes) {
        return List.of();
    }

    static String some(List<String> missing) {
        return String.join(", ", missing);
    }
}

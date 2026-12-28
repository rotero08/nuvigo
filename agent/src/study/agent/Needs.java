package study.agent;

import java.io.IOException;
import java.io.InputStream;
import java.lang.classfile.Attributes;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;

/**
 * Compares what our code in Kotlin uses with the Nuvio that is running, before anything of it is used.
 * A method that is gone would end in an exception while Compose draws, and close Nuvio's window.
 *
 * The build collects what it uses into files (agent/tools), so nobody has to keep a list. A line without a space
 * at the start is a class, and the lines below it are about that class: whether it is a "class" or an "interface",
 * its members with name and type ("static", "method", "static-field", "field"), and if ours extend it, "open" and
 * the "abstract" methods that ours bring for it.
 */
final class Needs {
    /** For the pages in Nuvio's settings, for the search ahead, for recommendations and numbers, for the quick start of the home, and for the page of a title. */
    static final String PAGES = "study/needs.txt", STREAMS = "study/needs-streams.txt", ADVICE = "study/needs-advice.txt", HOME = "study/needs-home.txt", TITLE = "study/needs-title.txt";

    private final Function<String, byte[]> files;
    private final Map<String, Shape> shapes = new HashMap<>();

    /** `files` has the class files, by their name in the jars. */
    Needs(Function<String, byte[]> files) {
        this.files = files;
    }

    /** What a class file says about its class. The members are kept with their flags. */
    private record Shape(int flags, boolean sealed, List<String> above, Map<String, Integer> members) {
        boolean is(int flag) {
            return (flags & flag) != 0;
        }
    }

    record Found(String in, int flags) {
        boolean is(int flag) {
            return (flags & flag) != 0;
        }
    }

    /** Everything in one of the files that is not as it was at the build. */
    List<String> missing(String file) throws IOException {
        List<String> missing = new ArrayList<>();
        try (InputStream in = ClassLoader.getSystemResourceAsStream(file)) {
            if (in == null) return List.of("our own " + file);
            String name = null;
            Shape shape = null;
            boolean open = false;
            Set<String> ours = new HashSet<>();
            for (String line : (new String(in.readAllBytes(), StandardCharsets.UTF_8) + "end").split("\n")) {
                if (!line.startsWith(" ")) {
                    if (shape != null && open) {
                        for (String method : wanted(name)) if (!ours.contains(method)) missing.add("an own " + member(name, method));
                    }
                    name = line;
                    open = false;
                    ours.clear();
                    shape = line.equals("end") ? null : shape(name);
                    if (shape == null ? !line.equals("end") : !shape.is(ClassFile.ACC_PUBLIC)) missing.add(name.replace('/', '.'));
                    continue;
                }
                if (shape == null) continue;
                String[] word = line.substring(1).split(" ");
                boolean fits = switch (word[0]) {
                    case "class" -> !shape.is(ClassFile.ACC_INTERFACE);
                    case "interface" -> shape.is(ClassFile.ACC_INTERFACE);
                    case "open" -> {
                        open = true;
                        yield !shape.is(ClassFile.ACC_FINAL) && !shape.sealed;
                    }
                    case "abstract" -> ours.add(word[1] + " " + word[2]);
                    default -> {
                        Found found = find(name, word[1] + " " + word[2]);
                        yield found != null && found.is(ClassFile.ACC_PUBLIC | ClassFile.ACC_PROTECTED) && found.is(ClassFile.ACC_STATIC) == word[0].startsWith("static");
                    }
                };
                if (!fits) missing.add(word.length < 3 ? name.replace('/', '.') + " as " + word[0] : member(name, word[1]));
            }
        }
        return missing;
    }

    private static String member(String type, String name) {
        return type.replace('/', '.') + "." + name.split(" ")[0];
    }

    /** Where a member of a class comes from: the class itself or something above it. `member` is its name and type. */
    Found find(String type, String member) {
        Shape shape = shape(type);
        if (shape == null) return null;
        Integer flags = shape.members.get(member);
        if (flags != null) return new Found(type, flags);
        if (member.startsWith("<")) return null;
        for (String above : shape.above) {
            Found found = find(above, member);
            if (found != null) return found;
        }
        return null;
    }

    /** The methods that a class has to bring if it extends this one. */
    Set<String> wanted(String type) {
        Set<String> wanted = new LinkedHashSet<>(), done = new HashSet<>();
        look(type, wanted, done);
        wanted.removeAll(done);
        return wanted;
    }

    private void look(String type, Set<String> wanted, Set<String> done) {
        Shape shape = shape(type);
        if (shape == null) return;
        shape.members.forEach((member, flags) -> {
            if (member.contains("(") && (flags & ClassFile.ACC_STATIC) == 0) ((flags & ClassFile.ACC_ABSTRACT) != 0 ? wanted : done).add(member);
        });
        for (String above : shape.above) look(above, wanted, done);
    }

    private Shape shape(String name) {
        return shapes.computeIfAbsent(name, n -> {
            byte[] bytes = files.apply(n);
            if (bytes == null) return null;
            ClassModel model = ClassFile.of().parse(bytes);
            List<String> above = new ArrayList<>();
            model.superclass().ifPresent(c -> above.add(c.asInternalName()));
            model.interfaces().forEach(c -> above.add(c.asInternalName()));
            Map<String, Integer> members = new HashMap<>();
            model.methods().forEach(m -> members.put(m.methodName().stringValue() + " " + m.methodType().stringValue(), m.flags().flagsMask()));
            model.fields().forEach(f -> members.put(f.fieldName().stringValue() + " " + f.fieldType().stringValue(), f.flags().flagsMask()));
            return new Shape(model.flags().flagsMask(), model.findAttribute(Attributes.permittedSubclasses()).isPresent(), above, members);
        });
    }
}

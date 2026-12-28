package study.agent;

import java.io.IOException;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.Opcode;
import java.lang.classfile.instruction.ConstantInstruction;
import java.lang.classfile.instruction.ExceptionCatch;
import java.lang.classfile.instruction.FieldInstruction;
import java.lang.classfile.instruction.InvokeDynamicInstruction;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.classfile.instruction.NewMultiArrayInstruction;
import java.lang.classfile.instruction.NewObjectInstruction;
import java.lang.classfile.instruction.NewReferenceArrayInstruction;
import java.lang.classfile.instruction.TypeCheckInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDesc;
import java.lang.constant.DirectMethodHandleDesc;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Stream;

/**
 * A step of the build, with the Nuvio that our Kotlin was compiled against on its class path. Writes everything that
 * it uses from outside into the files of Needs.java, and then tries what the agent does with them in Nuvio.
 */
public final class Collect {
    private final Needs needs = new Needs(SettingsTransformer::read);
    private final Map<String, Set<String>> found = new TreeMap<>();

    /** The argument is the folder with our classes. */
    public static void main(String[] arguments) throws IOException {
        Path classes = Path.of(arguments[0]);
        write(classes, Needs.PAGES, "door", "page");
        write(classes, Needs.STREAMS, "streams");
        write(classes, Needs.ADVICE, "advice");
        write(classes, Needs.HOME, "home");
        write(classes, Needs.TITLE, "title");
        SettingsTransformer.change(SettingsTransformer.read(SettingsTransformer.SCREEN));
        BrandTransformer.check();
        StreamsTransformer.check();
        AdviceTransformer.check();
        HomeTransformer.check();
        TitleTransformer.check();
        TrackingTransformer.check();
    }

    private static void write(Path classes, String list, String... parts) throws IOException {
        Collect collect = new Collect();
        for (String part : parts) {
            try (Stream<Path> files = Files.walk(classes.resolve("study").resolve(part))) {
                for (Path file : files.filter(f -> f.toString().endsWith(".class")).toList()) collect.read(ClassFile.of().parse(file));
            }
        }
        StringBuilder text = new StringBuilder();
        collect.found.forEach((name, lines) -> {
            text.append(name).append('\n');
            lines.forEach(line -> text.append(' ').append(line).append('\n'));
        });
        Files.writeString(classes.resolve(list), text);
        List<String> missing = new Needs(SettingsTransformer::read).missing(list);
        if (!missing.isEmpty()) throw new IllegalStateException("what our code uses is not where it was compiled: " + missing);
    }

    private void read(ClassModel ours) {
        ours.superclass().ifPresent(type -> open(type.asInternalName()));
        ours.interfaces().forEach(type -> open(type.asInternalName()));
        ours.methods().stream().flatMap(m -> m.code().stream()).flatMap(code -> code.elementStream()).forEach(element -> {
            switch (element) {
                case InvokeInstruction call -> member(call.owner().asInternalName(), call.isInterface(), call.opcode() == Opcode.INVOKESTATIC ? "static" : "method",
                    call.name().stringValue(), call.type().stringValue());
                case FieldInstruction field -> member(field.owner().asInternalName(), null, field.opcode() == Opcode.GETSTATIC || field.opcode() == Opcode.PUTSTATIC
                    ? "static-field" : "field", field.name().stringValue(), field.type().stringValue());
                case InvokeDynamicInstruction lambda -> {
                    open(internal(lambda.typeSymbol().returnType()));
                    for (ConstantDesc argument : lambda.bootstrapArgs()) {
                        if (argument instanceof DirectMethodHandleDesc m) {
                            boolean still = m.kind() == DirectMethodHandleDesc.Kind.STATIC || m.kind() == DirectMethodHandleDesc.Kind.INTERFACE_STATIC;
                            member(internal(m.owner()), m.isOwnerInterface(), still ? "static" : "method", m.methodName(), m.lookupDescriptor());
                        }
                    }
                }
                case TypeCheckInstruction check -> lines(check.type().asInternalName());
                case NewObjectInstruction made -> lines(made.className().asInternalName());
                case NewReferenceArrayInstruction made -> lines(made.componentType().asInternalName());
                case NewMultiArrayInstruction made -> lines(made.arrayType().asInternalName());
                case ConstantInstruction constant when constant.constantValue() instanceof ClassDesc type -> lines(internal(type));
                case ExceptionCatch caught -> caught.catchType().ifPresent(type -> lines(type.asInternalName()));
                default -> { }
            }
        });
    }

    private static String internal(ClassDesc type) {
        String text = type.descriptorString();
        return text.startsWith("L") ? text.substring(1, text.length() - 1) : text;
    }

    /** The lines about a class. What Java and the agent bring is not of interest, and gets lines that nobody reads. */
    private Set<String> lines(String type) {
        String name = type.startsWith("[") ? type.replaceFirst("^\\[+L?", "").replace(";", "") : type;
        boolean outside = name.contains("/") && !name.matches("(java|javax|jdk|study)/.*");
        return outside ? found.computeIfAbsent(name, n -> new TreeSet<>()) : new TreeSet<>();
    }

    private void member(String type, Boolean contract, String kind, String name, String shape) {
        if (type.startsWith("[")) return;
        Set<String> lines = lines(type);
        if (contract != null) lines.add(contract ? "interface" : "class");
        // Something from above may move. src/flags.rs, which sees less than the agent, leaves it out.
        Needs.Found at = needs.find(type, name + " " + shape);
        lines.add(kind + " " + name + " " + shape + (at == null || at.in().equals(type) ? "" : " from " + at.in()));
    }

    private void open(String type) {
        Set<String> lines = lines(type);
        lines.add("open");
        for (String method : needs.wanted(type)) lines.add("abstract " + method);
    }
}

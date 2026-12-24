package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.classfile.instruction.ReturnInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;
import java.util.concurrent.FutureTask;

/**
 * Has Nuvio play the stream that was chosen last and look for streams early, in memory. Streams.java and
 * agent/streams/Ahead.kt say what the calls that are added here do. Without them, everything is as in Nuvio.
 */
final class StreamsTransformer implements ClassFileTransformer {
    private static final String FEATURES = "com/nuvio/app/features/", STORAGE = FEATURES + "player/PlayerSettingsStorage";
    private static final String CHOICES = FEATURES + "player/PlayerSettingsRepository";
    private static final String PARSER = FEATURES + "streams/StreamParser", PLUGINS = FEATURES + "streams/StreamFetchSupportKt";
    private static final String DETAILS = FEATURES + "details/MetaDetailsScreenKt", CARDS = FEATURES + "home/components/HomeContinueWatchingSectionKt";

    /** What is changed in each class, as it is called there. */
    private static final Map<String, Set<String>> PLACES = Map.of(
        CHOICES, Set.of("loadStreamReuseLastLinkEnabled", "loadStreamAutoPlayReuseBingeGroup", "loadStreamAutoPlayTimeoutSeconds"),
        PARSER, Set.of("parse"),
        PLUGINS, Set.of("toStreamItem"),
        DETAILS, Set.of("canPlay"),
        CARDS, Set.of("HomeContinueWatchingSection"));

    private static final ClassDesc STREAMS = ClassDesc.of("study.agent.Streams"), AHEAD = ClassDesc.of("study.streams.Ahead");
    private static final ClassDesc TEXT = ConstantDescs.CD_String, NUMBER = ConstantDescs.CD_Integer, SWITCH = ConstantDescs.CD_Boolean;
    private static final ClassDesc ITEM = ClassDesc.ofInternalName(FEATURES + "streams/StreamItem");
    private static final ClassDesc AVAILABILITY = ClassDesc.ofInternalName(FEATURES + "streams/PlaybackAvailability");
    private static final MethodTypeDesc CAN_PLAY = MethodTypeDesc.of(ConstantDescs.CD_boolean, TEXT, TEXT, TEXT, NUMBER, NUMBER);

    /** Reads what other classes extend from their files: a class cannot be loaded while it is changed. */
    private static final ClassFile FILES = ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader())));

    /** What Ahead.kt uses and does not find. */
    private final FutureTask<List<String>> missing = new FutureTask<>(() -> new Needs(SettingsTransformer::read).missing(Needs.STREAMS));

    void start() {
        Thread thread = new Thread(missing, "study tools streams");
        thread.setDaemon(true);
        thread.start();
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (name == null || !PLACES.containsKey(name)) return null;
        try {
            if (name.equals(DETAILS) || name.equals(CARDS)) {
                missing.run();
                if (!missing.get().isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.get()));
            }
            return change(name, bytes);
        } catch (Throwable t) {
            Log.warn("streams", t);
            Backend.flag("streams", t instanceof IllegalStateException ? t.getMessage() : name + ": " + t);
            return null;
        }
    }

    static byte[] change(String name, byte[] bytes) {
        Set<String> left = new TreeSet<>(PLACES.get(name));
        ClassModel model = FILES.parse(bytes);
        byte[] changed = FILES.transformClass(model, (builder, element) -> {
            CodeTransform change = element instanceof MethodModel method && method.code().isPresent() ? change(name, method, left) : null;
            if (change == null) {
                builder.with(element);
            } else {
                builder.transformMethod((MethodModel) element, MethodTransform.transformingCode(change));
            }
        });
        if (!left.isEmpty()) throw new IllegalStateException(name + " is without " + String.join(", ", left));
        return changed;
    }

    /** How the code of a method changes, or null if it does not. */
    private static CodeTransform change(String name, MethodModel method, Set<String> left) {
        String called = method.methodName().stringValue();
        MethodTypeDesc type = method.methodTypeSymbol();
        return switch (name) {
            case PARSER -> called.equals("parse") && type.returnType().equals(ConstantDescs.CD_List) && left.remove(called)
                ? returning(code -> code.invokestatic(STREAMS, "grouped", MethodTypeDesc.of(ConstantDescs.CD_List, ConstantDescs.CD_List))) : null;
            case PLUGINS -> called.equals("toStreamItem") && type.returnType().equals(ITEM) && left.remove(called)
                ? returning(code -> code.invokestatic(STREAMS, "grouped", MethodTypeDesc.of(ConstantDescs.CD_Object, ConstantDescs.CD_Object)).checkcast(ITEM)) : null;
            case CARDS -> called.startsWith("HomeContinueWatchingSection-") && type.parameterCount() > 0 && type.parameterType(0).equals(ConstantDescs.CD_List)
                && type.parameterList().contains(TEXT) && left.remove("HomeContinueWatchingSection") ? new CodeTransform() {
                    @Override
                    public void atStart(CodeBuilder code) {
                        code.aload(code.parameterSlot(0)).aload(code.parameterSlot(type.parameterList().indexOf(TEXT)))
                            .invokestatic(AHEAD, "cards", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_List, TEXT));
                    }

                    @Override
                    public void accept(CodeBuilder code, CodeElement element) {
                        code.with(element);
                    }
                } : null;
            default -> method.code().orElseThrow().elementStream().noneMatch(e -> called(e) != null) ? null : (code, element) -> {
                String what = called(element);
                if (what != null) left.remove(what);
                switch (what) {
                    case null -> code.with(element);
                    case "canPlay" -> code.invokestatic(AHEAD, what, CAN_PLAY.insertParameterTypes(0, AVAILABILITY));
                    // The storage is on the stack, and also knows how Nuvio picks streams.
                    case "loadStreamAutoPlayTimeoutSeconds" -> code.dup()
                        .invokevirtual(ClassDesc.ofInternalName(STORAGE), "loadStreamAutoPlayMode", MethodTypeDesc.of(TEXT)).swap().with(element)
                        .invokestatic(STREAMS, "patience", MethodTypeDesc.of(NUMBER, TEXT, NUMBER));
                    default -> code.with(element).invokestatic(STREAMS, "on", MethodTypeDesc.of(SWITCH, SWITCH));
                }
            };
        };
    }

    private static CodeTransform returning(java.util.function.Consumer<CodeBuilder> before) {
        return (code, element) -> {
            if (element instanceof ReturnInstruction) before.accept(code);
            code.with(element);
        };
    }

    /** The call that changes, if this is one, with everything about it as we know it. */
    private static String called(CodeElement element) {
        if (!(element instanceof InvokeInstruction call)) return null;
        String owner = call.owner().asInternalName(), name = call.name().stringValue();
        MethodTypeDesc wanted = switch (name) {
            case "loadStreamReuseLastLinkEnabled", "loadStreamAutoPlayReuseBingeGroup" -> owner.equals(STORAGE) ? MethodTypeDesc.of(SWITCH) : null;
            case "loadStreamAutoPlayTimeoutSeconds" -> owner.equals(STORAGE) ? MethodTypeDesc.of(NUMBER) : null;
            case "canPlay" -> owner.equals(FEATURES + "streams/PlaybackAvailability") ? CAN_PLAY : null;
            default -> null;
        };
        return call.typeSymbol().equals(wanted) ? name : null;
    }

    /** For the build: every class that is changed. */
    static void check() {
        for (String name : PLACES.keySet()) {
            for (VerifyError error : FILES.verify(change(name, SettingsTransformer.read(name)))) throw error;
        }
    }
}

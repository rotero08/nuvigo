package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.Opcode;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.classfile.instruction.ReturnInstruction;
import java.lang.classfile.instruction.TypeCheckInstruction;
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
 * Has Nuvio show the stream that was used last on top of its list, look for streams early, and choose the subtitle for
 * the language that is learned, in memory. Streams.java, StudyLast.kt, and Ahead.kt and Subtitles.kt in agent/streams/
 * say what the calls that are added here do. Without them, everything is as in Nuvio.
 */
final class StreamsTransformer implements ClassFileTransformer {
    private static final String FEATURES = "com/nuvio/app/features/";
    private static final String LIST = FEATURES + "streams/StreamsScreenKt", SEARCH = FEATURES + "streams/StreamsRepository";
    private static final String PLAYER = FEATURES + "player/PlayerScreenRuntimeTrackActionsKt", TRACKS = FEATURES + "player/PlayerTrackSelectionKt";
    private static final String PARSER = FEATURES + "streams/StreamParser", PLUGINS = FEATURES + "streams/StreamFetchSupportKt";
    private static final String DETAILS = FEATURES + "details/MetaDetailsScreenKt", CARDS = FEATURES + "home/components/HomeContinueWatchingSectionKt";

    /** What is changed in each class, as it is called there. */
    private static final Map<String, Set<String>> PLACES = Map.of(
        LIST, Set.of("sharedStream", "rememberLazyListState"),
        SEARCH, Set.of("load"),
        PLAYER, Set.of("tryAutoSelectPreferredSubtitleFromAvailableTracks"),
        TRACKS, Set.of("resolveSubtitleAutoSelectionPlan"),
        PARSER, Set.of("parse"),
        PLUGINS, Set.of("toStreamItem"),
        DETAILS, Set.of("canPlay"),
        CARDS, Set.of("HomeContinueWatchingSection"));

    private static final ClassDesc STREAMS = ClassDesc.of("study.agent.Streams"), AHEAD = ClassDesc.of("study.streams.Ahead"), LAST = ClassDesc.of("study.streams.StudyLast"), SUBTITLES = ClassDesc.of("study.streams.Subtitles");
    private static final ClassDesc TEXT = ConstantDescs.CD_String, NUMBER = ConstantDescs.CD_Integer;
    private static final ClassDesc ITEM = ClassDesc.ofInternalName(FEATURES + "streams/StreamItem");
    private static final ClassDesc AVAILABILITY = ClassDesc.ofInternalName(FEATURES + "streams/PlaybackAvailability");
    private static final ClassDesc SHARED = ClassDesc.ofInternalName(FEATURES + "streams/SharedStream"), FOUND = ClassDesc.ofInternalName(FEATURES + "streams/StreamsUiState");
    private static final ClassDesc RUNTIME = ClassDesc.ofInternalName(FEATURES + "player/PlayerScreenRuntime");
    private static final ClassDesc PLACE = ClassDesc.of("androidx.compose.foundation.lazy.LazyListState");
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
            if (Set.of(DETAILS, CARDS, LIST, SEARCH, PLAYER, TRACKS).contains(name)) {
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
                && type.parameterList().contains(TEXT) && left.remove("HomeContinueWatchingSection") ? first(code ->
                    code.aload(code.parameterSlot(0)).aload(code.parameterSlot(type.parameterList().indexOf(TEXT)))
                        .invokestatic(AHEAD, "cards", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_List, TEXT))) : null;
            case LIST -> called.equals("StreamList") && type.parameterCount() > 0 && type.parameterType(0).equals(FOUND) ? (code, element) -> {
                    code.with(element);
                    if (element instanceof TypeCheckInstruction check && check.opcode() == Opcode.CHECKCAST && check.type().asSymbol().equals(SHARED) && left.remove("sharedStream")) {
                        code.aload(code.parameterSlot(0)).invokestatic(LAST, "shared", MethodTypeDesc.of(SHARED, SHARED, FOUND));
                    } else if (element instanceof InvokeInstruction call && call.name().equalsString("rememberLazyListState") && call.typeSymbol().returnType().equals(PLACE) && left.remove("rememberLazyListState")) {
                        code.dup().invokestatic(LAST, "list", MethodTypeDesc.of(ConstantDescs.CD_void, PLACE));
                    }
                } : null;
            case PLAYER -> type.parameterCount() > 0 && type.parameterType(0).equals(RUNTIME) && left.remove(called) ? first(code ->
                    code.aload(code.parameterSlot(0)).invokestatic(SUBTITLES, "choosing", MethodTypeDesc.of(ConstantDescs.CD_void, ConstantDescs.CD_Object))) : null;
            // The first list has the languages for the sound, and the second one those for the subtitle.
            case TRACKS -> type.parameterCount() == 4 && type.parameterType(2).equals(ConstantDescs.CD_List) && left.remove(called) ? first(code ->
                    code.aload(code.parameterSlot(2)).invokestatic(SUBTITLES, "languages", MethodTypeDesc.of(ConstantDescs.CD_List, ConstantDescs.CD_List)).astore(code.parameterSlot(2))
                        .iload(code.parameterSlot(3)).aload(code.parameterSlot(2)).invokestatic(SUBTITLES, "onlyForced", MethodTypeDesc.of(ConstantDescs.CD_boolean, ConstantDescs.CD_boolean, ConstantDescs.CD_List)).istore(code.parameterSlot(3))) : null;
            // The one with all that a search needs: the kind, the video, the title, the season, the episode, and two switches.
            case SEARCH -> called.equals("load") && type.equals(MethodTypeDesc.of(ConstantDescs.CD_void, TEXT, TEXT, TEXT, NUMBER, NUMBER, ConstantDescs.CD_boolean, ConstantDescs.CD_boolean)) && left.remove("load") ? first(code -> {
                    for (int i = 1; i <= 4; i++) code.aload(code.parameterSlot(i));
                    code.invokestatic(LAST, "asked", MethodTypeDesc.of(ConstantDescs.CD_void, TEXT, TEXT, NUMBER, NUMBER));
                }) : null;
            default -> method.code().orElseThrow().elementStream().noneMatch(e -> called(e) != null) ? null : (code, element) -> {
                String what = called(element);
                if (what != null) left.remove(what);
                if (what == null) code.with(element);
                else code.invokestatic(AHEAD, what, CAN_PLAY.insertParameterTypes(0, AVAILABILITY));
            };
        };
    }

    /** Does something before all else. */
    private static CodeTransform first(java.util.function.Consumer<CodeBuilder> before) {
        return new CodeTransform() {
            @Override
            public void atStart(CodeBuilder code) {
                before.accept(code);
            }

            @Override
            public void accept(CodeBuilder code, CodeElement element) {
                code.with(element);
            }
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
        return name.equals("canPlay") && owner.equals(FEATURES + "streams/PlaybackAvailability") && call.typeSymbol().equals(CAN_PLAY) ? name : null;
    }

    /** For the build: every class that is changed. */
    static void check() {
        for (String name : PLACES.keySet()) {
            for (VerifyError error : FILES.verify(change(name, SettingsTransformer.read(name)))) throw error;
        }
    }
}

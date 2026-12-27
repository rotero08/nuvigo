package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.TypeKind;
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
 * Gives Nuvio's home rows of recommendations and a few numbers, and the page of a title a line about its Japanese, in
 * memory. agent/advice/Advice.kt says what the calls that are added here do. They pass on what they get while all of it
 * is off, which it is until somebody switches it on.
 */
final class AdviceTransformer implements ClassFileTransformer {
    private static final String CORE = "com/nuvio/app/core/ui/", HOME = "com/nuvio/app/features/home/", DETAILS = "com/nuvio/app/features/details/components/";
    private static final String ROWS = HOME + "HomeCatalogDefinitionsKt", PAGE = HOME + "HomeScreenKt", HEAD = CORE + "ShelfComponentsKt";
    private static final String WIDE = DETAILS + "DesktopDetailHeroKt", NARROW = DETAILS + "DetailMetaInfoKt";
    private static final String ALL = "com/nuvio/app/features/catalog/CatalogScreenKt", POSTER = HOME + "components/HomePosterCardKt", PREVIEW = HOME + "components/HomePosterHoverPreviewKt";

    /** The year of a title in a row. In the classes below it is on its way to the screen, in others into the library. */
    private static final String YEAR = "getReleaseInfo";

    /** What is changed in each class, with the start of its name there. */
    private static final Map<String, String> PLACES = Map.of(
        ROWS, "buildHomeCatalogDefinitions", PAGE, "NuvioScreen-", HEAD, "NuvioViewAllPill", WIDE, "DesktopHeroMetaRow", NARROW, "AnimatedVisibility",
        POSTER, YEAR, PREVIEW, YEAR, ALL, YEAR);

    private static final ClassDesc ADVICE = ClassDesc.of("study.advice.Advice"), LIST = ConstantDescs.CD_List;
    private static final ClassDesc COMPOSER = ClassDesc.of("androidx.compose.runtime.Composer"), CONTENT = ClassDesc.of("kotlin.jvm.functions.Function1");
    private static final ClassDesc CLICK = ClassDesc.of("kotlin.jvm.functions.Function0"), SIZE = ClassDesc.ofInternalName(CORE + "NuvioViewAllPillSize");
    private static final ClassDesc TITLE = ClassDesc.of("com.nuvio.app.features.details.MetaDetails"), POSTERS = ClassDesc.ofInternalName(HOME + "MetaPreview");

    /** Reads what other classes extend from their files: a class cannot be loaded while it is changed. */
    private static final ClassFile FILES = ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader())));

    /** What Advice.kt uses and does not find. */
    private final FutureTask<List<String>> missing = new FutureTask<>(() -> new Needs(SettingsTransformer::read).missing(Needs.ADVICE));

    void start() {
        Thread thread = new Thread(missing, "study tools advice check");
        thread.setDaemon(true);
        thread.start();
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (name == null || !PLACES.containsKey(name) || Advice.broken) return null;
        try {
            missing.run();
            if (!missing.get().isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.get()));
            byte[] changed = change(name, bytes);
            Settings.watch();
            return changed;
        } catch (Throwable t) {
            // The others are of no use without this one. Only the posters can be without what is said below them.
            Advice.broken |= !PLACES.get(name).equals(YEAR);
            Log.warn("advice", t);
            Backend.flag("advice", t instanceof IllegalStateException ? t.getMessage() : name + ": " + t);
            return null;
        }
    }

    static byte[] change(String name, byte[] bytes) {
        Set<String> left = new TreeSet<>(Set.of(PLACES.get(name)));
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
        String place = PLACES.get(name);
        if (name.equals(ROWS)) {
            boolean rows = method.methodName().equalsString(place) && method.methodTypeSymbol().equals(MethodTypeDesc.of(LIST, LIST)) && left.remove(place);
            return !rows ? null : (code, element) -> {
                if (element instanceof ReturnInstruction) code.invokestatic(ADVICE, "rows", MethodTypeDesc.of(LIST, LIST));
                code.with(element);
            };
        }
        if (place.equals(YEAR)) {
            return method.code().orElseThrow().elementStream().noneMatch(AdviceTransformer::year) ? null : (code, element) -> {
                if (!year(element)) {
                    code.with(element);
                    return;
                }
                left.remove(place);
                code.invokestatic(ADVICE, "below", MethodTypeDesc.of(ConstantDescs.CD_String, POSTERS));
            };
        }
        return method.code().orElseThrow().elementStream().noneMatch(e -> called(name, method, e) != null) ? null : (code, element) -> {
            MethodTypeDesc type = called(name, method, element);
            if (type == null) {
                code.with(element);
                return;
            }
            left.remove(place);
            // Everything that is on the stack for the call goes aside, and back for it.
            int[] at = new int[type.parameterCount()];
            for (int i = at.length - 1; i >= 0; i--) {
                TypeKind kind = TypeKind.from(type.parameterType(i));
                code.storeLocal(kind, at[i] = code.allocateLocal(kind));
            }
            int composer = at[type.parameterList().indexOf(COMPOSER)];
            switch (name) {
                case PAGE -> {
                    int content = at[type.parameterList().indexOf(CONTENT)];
                    code.aload(content).invokestatic(ADVICE, "home", MethodTypeDesc.of(CONTENT, CONTENT)).astore(content);
                }
                case HEAD -> code.aload(at[0]).aload(at[1]).aload(composer).iconst_0()
                    .invokestatic(ADVICE, "numbers", MethodTypeDesc.of(ConstantDescs.CD_void, CLICK, SIZE, COMPOSER, ConstantDescs.CD_int));
                case NARROW -> title(code, code.parameterSlot(0), false, composer);
                default -> { }
            }
            for (int i = 0; i < at.length; i++) code.loadLocal(TypeKind.from(type.parameterType(i)), at[i]);
            code.with(element);
            if (name.equals(WIDE)) title(code, at[0], true, composer);
        };
    }

    private static boolean year(CodeElement element) {
        return element instanceof InvokeInstruction call && call.name().equalsString(YEAR) && call.owner().asSymbol().equals(POSTERS);
    }

    /** `apart` leaves a space above the line, where Nuvio has none between its parts. */
    private static void title(CodeBuilder code, int title, boolean apart, int composer) {
        code.aload(title).loadConstant(apart ? 1 : 0).aload(composer).iconst_0()
            .invokestatic(ADVICE, "title", MethodTypeDesc.of(ConstantDescs.CD_void, TITLE, ConstantDescs.CD_boolean, COMPOSER, ConstantDescs.CD_int));
    }

    /** The type of the call that changes, if this is one, with everything about it that is used here. */
    private static MethodTypeDesc called(String name, MethodModel method, CodeElement element) {
        if (!(element instanceof InvokeInstruction call) || !call.name().stringValue().startsWith(PLACES.get(name))) return null;
        String owner = call.owner().asInternalName(), in = method.methodName().stringValue();
        MethodTypeDesc type = call.typeSymbol();
        List<ClassDesc> parts = type.parameterList();
        boolean fits = type.returnType().equals(ConstantDescs.CD_void) && parts.contains(COMPOSER) && switch (name) {
            case PAGE -> owner.equals(CORE + "ComponentsKt") && parts.indexOf(CONTENT) >= 0 && parts.indexOf(CONTENT) == parts.lastIndexOf(CONTENT);
            case HEAD -> owner.equals(HEAD) && in.equals("NuvioShelfSectionHeader") && parts.size() > 2 && parts.get(0).equals(CLICK) && parts.get(1).equals(SIZE);
            // Compose keeps a function that draws a part again, and that calls it, too.
            case WIDE -> owner.equals(WIDE) && in.startsWith("DesktopDetailHero") && parts.getFirst().equals(TITLE);
            case NARROW -> owner.equals("androidx/compose/animation/AnimatedVisibilityKt") && in.startsWith("DetailMetaInfo-")
                && method.methodTypeSymbol().parameterCount() > 0 && method.methodTypeSymbol().parameterType(0).equals(TITLE);
            default -> false;
        };
        return fits ? type : null;
    }

    /** For the build: every class that is changed. */
    static void check() {
        for (String name : PLACES.keySet()) {
            for (VerifyError error : FILES.verify(change(name, SettingsTransformer.read(name)))) throw error;
        }
    }
}

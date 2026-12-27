package study.agent;

import java.lang.classfile.AccessFlags;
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
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;
import java.util.concurrent.FutureTask;

/**
 * Gives Nuvio's home rows of recommendations and a few numbers, and every title the difficulty of its Japanese next to
 * the rating of IMDb, in memory. agent/advice/Advice.kt says what the calls that are added here do. They pass on what
 * they get while all of it is off, which it is until somebody switches it on.
 */
final class AdviceTransformer implements ClassFileTransformer {
    private static final String CORE = "com/nuvio/app/core/ui/", HOME = "com/nuvio/app/features/home/", DETAILS = "com/nuvio/app/features/details/components/";
    private static final String ROWS = HOME + "HomeCatalogDefinitionsKt", ORDER = HOME + "HomeCatalogSettingsRepository", PAGE = HOME + "HomeScreenKt", HEAD = CORE + "ShelfComponentsKt";
    private static final String WIDE = DETAILS + "DesktopDetailHeroKt", NARROW = DETAILS + "DetailMetaInfoKt";
    private static final String LARGE = HOME + "components/HomeHeroMetaRowsKt", PREVIEW = HOME + "components/HomePosterHoverPreviewKt";
    private static final String POSTER = HOME + "components/HomePosterCardKt", GRID = HOME + "components/PosterGridKt";
    private static final String ALL = "com/nuvio/app/features/catalog/CatalogScreenKt";

    /** The posters in a folder are in a class without a name of its own, which can be another one in the next version. */
    private static final String FOLDER = "com/nuvio/app/features/collection/FolderDetailScreenKt$";

    /**
     * Nuvio reads the order of the rows in here, and says that it has done so before it has. Somebody on another thread
     * then gets an empty one, and may even save that.
     */
    private static final String LOADING = "ensureLoaded";

    /** The year of a title in a row. In the classes below it is on its way to the screen, in others into the library. */
    private static final String YEAR = "getReleaseInfo";

    /** What draws the rating of IMDb. */
    private static final String LABEL = "ImdbRatingSourceLabel", RATING = "HeroImdbRating";

    /** What is changed in each class, with the start of its name there. */
    private static final Map<String, Set<String>> PLACES = Map.ofEntries(
        Map.entry(ROWS, Set.of("buildHomeCatalogDefinitions")), Map.entry(ORDER, Set.of("applyFromRemote", LOADING)), Map.entry(PAGE, Set.of("NuvioScreen-")), Map.entry(HEAD, Set.of("NuvioViewAllPill")),
        Map.entry(WIDE, Set.of("DesktopHeroMetaRow", LABEL)), Map.entry(NARROW, Set.of("AnimatedVisibility")),
        Map.entry(LARGE, Set.of(RATING)), Map.entry(PREVIEW, Set.of("previewMetadataLine")),
        Map.entry(POSTER, Set.of(YEAR)), Map.entry(GRID, Set.of(YEAR)), Map.entry(ALL, Set.of(YEAR)));

    /** Without these the others are of no use. */
    private static final Set<String> NEEDED = Set.of(ROWS, PAGE, HEAD);

    private static final ClassDesc ADVICE = ClassDesc.of("study.advice.Advice"), LIST = ConstantDescs.CD_List;
    private static final ClassDesc COMPOSER = ClassDesc.of("androidx.compose.runtime.Composer"), CONTENT = ClassDesc.of("kotlin.jvm.functions.Function1");
    private static final ClassDesc CLICK = ClassDesc.of("kotlin.jvm.functions.Function0"), SIZE = ClassDesc.ofInternalName(CORE + "NuvioViewAllPillSize");
    private static final ClassDesc TITLE = ClassDesc.of("com.nuvio.app.features.details.MetaDetails"), POSTERS = ClassDesc.ofInternalName(HOME + "MetaPreview");
    private static final ClassDesc ACCOUNT = ClassDesc.ofInternalName(HOME + "SyncHomeCatalogPayload");
    private static final ClassDesc FLAG = ConstantDescs.CD_boolean;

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
        if (name == null || !(PLACES.containsKey(name) || name.startsWith(FOLDER)) || Advice.broken) return null;
        try {
            if (name.startsWith(FOLDER) && FILES.parse(bytes).methods().stream().flatMap(m -> m.code().stream()).flatMap(c -> c.elementStream()).noneMatch(AdviceTransformer::year)) return null;
            missing.run();
            if (!missing.get().isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.get()));
            byte[] changed = change(name, bytes);
            Settings.watch();
            return changed;
        } catch (Throwable t) {
            Advice.broken |= NEEDED.contains(name);
            Log.warn("advice", t);
            Backend.flag("advice", t instanceof IllegalStateException ? t.getMessage() : name + ": " + t);
            return null;
        }
    }

    private static Set<String> places(String name) {
        return PLACES.getOrDefault(name, Set.of(YEAR));
    }

    static byte[] change(String name, byte[] bytes) {
        Set<String> left = new TreeSet<>(places(name));
        ClassModel model = FILES.parse(bytes);
        byte[] changed = FILES.transformClass(model, (builder, element) -> {
            if (name.equals(ORDER) && element instanceof MethodModel method && method.methodName().equalsString(LOADING) && left.remove(LOADING)) {
                // Others wait until it is done.
                builder.transformMethod(method, (own, part) -> {
                    if (part instanceof AccessFlags flags) own.withFlags(flags.flagsMask() | ClassFile.ACC_SYNCHRONIZED);
                    else own.with(part);
                });
                return;
            }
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
        String own = method.methodName().stringValue(), place = places(name).iterator().next();
        MethodTypeDesc says = method.methodTypeSymbol();
        if (name.equals(ROWS)) {
            boolean rows = own.equals(place) && says.equals(MethodTypeDesc.of(LIST, LIST)) && left.remove(place);
            return !rows ? null : (code, element) -> {
                if (element instanceof ReturnInstruction) code.invokestatic(ADVICE, "rows", MethodTypeDesc.of(LIST, LIST));
                code.with(element);
            };
        }
        if (name.equals(ORDER)) {
            boolean order = says.equals(MethodTypeDesc.of(ConstantDescs.CD_void, ACCOUNT)) && left.remove(own);
            return !order ? null : new CodeTransform() {
                @Override
                public void atStart(CodeBuilder code) {
                    code.aload(code.parameterSlot(0)).invokestatic(ADVICE, "order", MethodTypeDesc.of(ACCOUNT, ACCOUNT)).astore(code.parameterSlot(0));
                }

                @Override
                public void accept(CodeBuilder code, CodeElement element) {
                    code.with(element);
                }
            };
        }
        if (name.equals(PREVIEW)) {
            boolean line = own.equals(place) && says.equals(MethodTypeDesc.of(ConstantDescs.CD_String, POSTERS)) && left.remove(place);
            return !line ? null : (code, element) -> {
                if (element instanceof ReturnInstruction) code.aload(code.parameterSlot(0)).invokestatic(ADVICE, "preview", MethodTypeDesc.of(ConstantDescs.CD_String, ConstantDescs.CD_String, POSTERS));
                code.with(element);
            };
        }
        if (name.equals(LARGE)) {
            boolean rows = own.equals("HomeHeroMetaRows") && says.parameterCount() > 5 && says.parameterList().subList(0, 4).equals(List.of(POSTERS, FLAG, FLAG, FLAG));
            return !rows ? null : beside(method, RATING, 0, left, (code, row, composer) -> code.aload(code.parameterSlot(0)).iload(code.parameterSlot(2)).iload(code.parameterSlot(3))
                .loadConstant(row).aload(composer).iconst_0().invokestatic(ADVICE, "rating", MethodTypeDesc.of(ConstantDescs.CD_void, POSTERS, FLAG, FLAG, FLAG, COMPOSER, ConstantDescs.CD_int)));
        }
        if (name.equals(WIDE) && own.equals("DesktopHeroMetaRow") && says.parameterCount() > 0 && says.parameterType(0).equals(TITLE)) {
            return beside(method, LABEL, 1, left, (code, row, composer) -> code.aload(code.parameterSlot(0)).aload(composer).iconst_0()
                .invokestatic(ADVICE, "rating", MethodTypeDesc.of(ConstantDescs.CD_void, TITLE, COMPOSER, ConstantDescs.CD_int)));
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
            left.remove(name.equals(WIDE) ? "DesktopHeroMetaRow" : place);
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

    /** Adds a call that draws something at the end of a row. */
    private interface Beside {
        void add(CodeBuilder code, int row, int composer);
    }

    /**
     * Adds something at the end of every row that has the rating of IMDb in it, or, with `up`, in something that is in
     * the row. Compose begins and ends a row with a call each, and what is in it is drawn in between.
     */
    private static CodeTransform beside(MethodModel method, String label, int up, Set<String> left, Beside what) {
        List<int[]> open = new ArrayList<>();
        Map<Integer, Integer> rows = new HashMap<>();
        Set<int[]> found = Collections.newSetFromMap(new IdentityHashMap<>());
        int ends = 0;
        for (CodeElement element : method.code().orElseThrow().elementList()) {
            if (!(element instanceof InvokeInstruction call)) continue;
            String called = call.name().stringValue();
            if (called.equals("startReusableNode")) {
                open.add(new int[0]);
            } else if (called.startsWith(label) && open.size() > up) {
                found.add(open.get(open.size() - 1 - up));
            } else if (called.equals("endNode") && !open.isEmpty()) {
                if (found.contains(open.removeLast())) rows.put(ends, rows.size());
                ends++;
            }
        }
        if (rows.isEmpty() || !open.isEmpty()) return null;
        left.remove(label);
        int[] at = {0};
        return (code, element) -> {
            Integer row = element instanceof InvokeInstruction call && call.name().equalsString("endNode") ? rows.get(at[0]++) : null;
            if (row != null) {
                // What draws is on the stack already.
                int composer = code.allocateLocal(TypeKind.REFERENCE);
                code.astore(composer);
                what.add(code, row, composer);
                code.aload(composer);
            }
            code.with(element);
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
        if (!(element instanceof InvokeInstruction call) || PLACES.get(name).stream().noneMatch(call.name().stringValue()::startsWith)) return null;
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

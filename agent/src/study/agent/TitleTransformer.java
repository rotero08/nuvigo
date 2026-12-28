package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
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
import java.util.concurrent.FutureTask;

/**
 * Has the page of a title show at once what is known of it, in memory (agent/title/Title.kt): every title that Nuvio
 * makes for a poster is remembered, and the page draws that in place of the sign that turns while an addon is asked.
 */
final class TitleTransformer implements ClassFileTransformer {
    private static final String POSTER = "com/nuvio/app/features/home/MetaPreview", PAGE = "com/nuvio/app/features/details/MetaDetailsScreenKt";
    private static final String SCREEN = "MetaDetailsScreen", SIGN = "NuvioLoadingIndicator";
    private static final ClassDesc TITLE = ClassDesc.of("study.title.TitleKt"), COMPOSER = ClassDesc.of("androidx.compose.runtime.Composer"), MODIFIER = ClassDesc.of("androidx.compose.ui.Modifier");

    /** Reads what other classes extend from their files: a class cannot be loaded while it is changed. */
    private static final ClassFile FILES = ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader())));

    private static volatile boolean broken;

    /** What Title.kt uses and does not find. */
    private final FutureTask<List<String>> missing = new FutureTask<>(() -> new Needs(SettingsTransformer::read).missing(Needs.TITLE));

    void start() {
        Thread thread = new Thread(missing, "study tools title check");
        thread.setDaemon(true);
        thread.start();
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (name == null || broken || !(name.equals(POSTER) || name.equals(PAGE))) return null;
        try {
            missing.run();
            if (!missing.get().isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.get()));
            byte[] changed = change(name, bytes);
            Settings.watch();
            return changed;
        } catch (Throwable t) {
            broken = true;
            Log.warn("title", t);
            Backend.flag("title", t instanceof IllegalStateException ? t.getMessage() : name + ": " + t);
            return null;
        }
    }

    /** Keeps this away from this version of Nuvio until one of the two is updated. */
    static void failed(Throwable t) {
        Log.warn("title", t);
        String found = t + Settings.place(t, "study.title.");
        new Thread(() -> Backend.flag("title", found), "study tools flag").start();
    }

    private static byte[] change(String name, byte[] bytes) {
        int[] changes = {0};
        byte[] changed = FILES.transformClass(FILES.parse(bytes), (builder, element) -> {
            CodeTransform change = element instanceof MethodModel method && method.code().isPresent() ? name.equals(POSTER) ? made(method) : drawn(method) : null;
            if (change == null) {
                builder.with(element);
            } else {
                changes[0]++;
                builder.transformMethod((MethodModel) element, MethodTransform.transformingCode(change));
            }
        });
        if (changes[0] == 0) throw new IllegalStateException(name.equals(POSTER) ? "nothing makes a " + POSTER : SCREEN + " is without " + SIGN);
        return changed;
    }

    /** The constructor that fills the title. Others pass on to it. */
    private static CodeTransform made(MethodModel method) {
        boolean fills = method.methodName().equalsString(ConstantDescs.INIT_NAME)
            && method.code().orElseThrow().elementStream().anyMatch(e -> e instanceof InvokeInstruction call && call.name().equalsString(ConstantDescs.INIT_NAME) && call.owner().asSymbol().equals(ConstantDescs.CD_Object));
        return !fills ? null : (code, element) -> {
            if (element instanceof ReturnInstruction) code.aload(0).invokestatic(TITLE, "saw", MethodTypeDesc.of(ConstantDescs.CD_void, ClassDesc.ofInternalName(POSTER)));
            code.with(element);
        };
    }

    /** The page, whose first two arguments are the kind of a title and its ID. */
    private static CodeTransform drawn(MethodModel method) {
        List<ClassDesc> takes = method.methodTypeSymbol().parameterList();
        boolean page = method.methodName().equalsString(SCREEN) && takes.size() > 2 && takes.subList(0, 2).equals(List.of(ConstantDescs.CD_String, ConstantDescs.CD_String))
            && method.code().orElseThrow().elementStream().filter(TitleTransformer::sign).count() == 1;
        return !page ? null : (code, element) -> {
            if (!sign(element)) {
                code.with(element);
                return;
            }
            // What the sign gets is on the stack: where it belongs, how it looks, and what draws it.
            List<ClassDesc> parts = ((InvokeInstruction) element).typeSymbol().parameterList();
            int[] at = new int[parts.size()];
            for (int i = at.length - 1; i >= 0; i--) {
                TypeKind kind = TypeKind.from(parts.get(i));
                code.storeLocal(kind, at[i] = code.allocateLocal(kind));
            }
            code.aload(at[0]).aload(code.parameterSlot(0)).aload(code.parameterSlot(1)).aload(at[parts.indexOf(COMPOSER)]).iconst_0()
                .invokestatic(TITLE, "Waiting", MethodTypeDesc.of(ConstantDescs.CD_void, MODIFIER, ConstantDescs.CD_String, ConstantDescs.CD_String, COMPOSER, ConstantDescs.CD_int));
        };
    }

    private static boolean sign(CodeElement element) {
        return element instanceof InvokeInstruction call && call.name().stringValue().startsWith(SIGN)
            && call.typeSymbol().parameterList().contains(COMPOSER) && call.typeSymbol().parameterType(0).equals(MODIFIER);
    }

    /** For the build: whether it works with the Nuvio that is there. */
    static void check() {
        for (String name : List.of(POSTER, PAGE)) {
            for (VerifyError error : FILES.verify(change(name, SettingsTransformer.read(name)))) throw error;
        }
    }
}

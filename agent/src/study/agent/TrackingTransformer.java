package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.Set;
import java.util.TreeSet;

/** Has Nuvio say what is being watched whenever it keeps how far a video is, in memory. Watching.java passes it on. */
final class TrackingTransformer implements ClassFileTransformer {
    private static final String FEATURES = "com/nuvio/app/features/", TARGET = FEATURES + "watchprogress/WatchProgressRepository";
    private static final Set<String> METHODS = Set.of("upsertPlaybackProgress", "flushPlaybackProgress");
    private static final ClassDesc SESSION = ClassDesc.ofInternalName(FEATURES + "watchprogress/WatchProgressPlaybackSession");
    private static final ClassDesc SNAPSHOT = ClassDesc.ofInternalName(FEATURES + "player/PlayerPlaybackSnapshot");
    private static final ClassDesc ANY = ConstantDescs.CD_Object, DECIMAL = ConstantDescs.CD_Double;

    /** Reads what other classes extend from their files: a class cannot be loaded while it is changed. */
    private static final ClassFile FILES = ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader())));

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (!TARGET.equals(name)) return null;
        try {
            return change(bytes);
        } catch (Throwable t) {
            Log.warn("tracking", t);
            Backend.flag("tracking", t instanceof IllegalStateException ? t.getMessage() : t);
            return null;
        }
    }

    static byte[] change(byte[] bytes) {
        Set<String> left = new TreeSet<>(METHODS);
        byte[] changed = FILES.transformClass(FILES.parse(bytes), (builder, element) -> {
            if (element instanceof MethodModel method && says(method) && left.remove(method.methodName().stringValue())) {
                builder.transformMethod(method, MethodTransform.transformingCode(telling(method.methodTypeSymbol())));
            } else {
                builder.with(element);
            }
        });
        if (!left.isEmpty()) throw new IllegalStateException(TARGET + " is without " + String.join(", ", left) + " as it was");
        return changed;
    }

    /** One of the two methods, with a session, a snapshot and the start of the credits among its arguments. */
    private static boolean says(MethodModel method) {
        var types = method.methodTypeSymbol().parameterList();
        return METHODS.contains(method.methodName().stringValue()) && types.contains(SESSION) && types.contains(SNAPSHOT) && types.contains(DECIMAL);
    }

    private static CodeTransform telling(MethodTypeDesc type) {
        return new CodeTransform() {
            @Override
            public void atStart(CodeBuilder code) {
                for (ClassDesc wanted : new ClassDesc[] {SESSION, SNAPSHOT, DECIMAL}) code.aload(code.parameterSlot(type.parameterList().indexOf(wanted)));
                code.invokestatic(ClassDesc.of("study.agent.Watching"), "saved", MethodTypeDesc.of(ConstantDescs.CD_void, ANY, ANY, DECIMAL));
            }

            @Override
            public void accept(CodeBuilder code, CodeElement element) {
                code.with(element);
            }
        };
    }

    /** For the build. */
    static void check() {
        for (VerifyError error : FILES.verify(change(SettingsTransformer.read(TARGET)))) throw error;
    }
}

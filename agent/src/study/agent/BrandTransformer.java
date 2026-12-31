package study.agent;

import java.io.IOException;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.instruction.ConstantInstruction;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

/** Puts our name and pictures in the place of Nuvio's, in memory. What it does not find stays as it is in Nuvio. */
final class BrandTransformer implements ClassFileTransformer {
    private static final ClassDesc BRAND = ClassDesc.of("study.agent.Brand");
    private static final ClassDesc STREAM = ClassDesc.of("java.io.InputStream");
    private static final Map<String, String> NAME = Map.of("Nuvio", Brand.NAME);

    /** The title of the window, the icon next to the clock, the media keys of the system, and who keeps the screen on. */
    private static final Map<String, Map<String, String>> TEXTS = Map.of(
        "com/nuvio/app/ComposableSingletons$MainKt", NAME,
        "com/nuvio/app/core/window/DesktopSystemTrayIcon", NAME,
        "com/nuvio/app/features/player/LinuxScreenSaverInhibitor$Companion", NAME,
        "com/nuvio/app/features/player/LinuxMprisPlayer",
        Map.of("Nuvio", Brand.NAME, "nuvio", Brand.ID, "org.mpris.MediaPlayer2.nuvio", "org.mpris.MediaPlayer2." + Brand.ID));

    /** They read the icons, the wordmark and the animation at the start. */
    private static final Set<String> READERS = Set.of(
        "com/nuvio/app/MainKt", "com/nuvio/app/features/settings/WindowIconsKt", "org/jetbrains/compose/resources/JvmResourceReader");

    /**
     * Two things that are for Nuvio alone, and say with isSupported() whether they are there: the choice of another
     * icon, which changes the shortcuts of Nuvio and starts it again, and the crash reports to its developers, who
     * should not have to look for mistakes that may be ours.
     */
    private static final Set<String> OFF = Set.of(
        "com/nuvio/app/features/settings/AppIconPlatform", "com/nuvio/app/features/settings/SentrySettingsRepository");

    /** Called with the window before the system shows it. */
    private static final String WINDOW = "com/nuvio/app/features/player/desktop/DesktopWindowChromeKt", PREPARE = "configureMacosWindowBeforePeer";

    /** The page about the program says below the logo who has made Nuvio, which is not who made this. The licences stay. */
    private static final String ABOUT = "com/nuvio/app/features/settings/AboutSettingsPageKt", MAKERS = "getCompose_about_made_with";

    /** Reads what other classes extend from their files: a class cannot be loaded while it is changed. */
    private static final ClassFile FILES = ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader())));

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (name == null || !(TEXTS.containsKey(name) || READERS.contains(name) || OFF.contains(name) || WINDOW.equals(name) || ABOUT.equals(name))) return null;
        try {
            byte[] changed = change(name, bytes);
            if (changed == null) Backend.flag("brand", name + " has nothing to change");
            return changed;
        } catch (Throwable t) {
            Log.warn("brand", t);
            Backend.flag("brand", name + ": " + t);
            return null;
        }
    }

    /** Null if there was nothing to change. */
    static byte[] change(String name, byte[] bytes) {
        ClassModel model = FILES.parse(bytes);
        boolean[] found = {false};
        byte[] changed = FILES.transformClass(model, (builder, element) -> {
            if (!(element instanceof MethodModel method) || method.code().isEmpty()) {
                builder.with(element);
            } else if (OFF.contains(name) && method.methodName().equalsString("isSupported") && method.methodType().equalsString("()Z")) {
                found[0] = true;
                builder.withMethod("isSupported", method.methodTypeSymbol(), method.flags().flagsMask(), m -> m.withCode(code -> code.iconst_0().ireturn()));
            } else if (WINDOW.equals(name) && method.methodName().equalsString(PREPARE) && method.methodTypeSymbol().parameterCount() == 1) {
                found[0] = true;
                builder.transformMethod(method, MethodTransform.transformingCode(new CodeTransform() {
                    @Override
                    public void atStart(CodeBuilder code) {
                        code.aload(0).invokestatic(BRAND, "window", MethodTypeDesc.of(ConstantDescs.CD_void, ClassDesc.of("java.awt.Window")));
                    }

                    @Override
                    public void accept(CodeBuilder code, CodeElement one) {
                        code.with(one);
                    }
                }));
            } else if (ABOUT.equals(name) && method.code().get().elementStream().anyMatch(e -> calls(e, MAKERS))) {
                found[0] = true;
                boolean[] next = {false};
                builder.transformMethod(method, MethodTransform.transformingCode((code, one) -> {
                    code.with(one);
                    if (calls(one, MAKERS)) next[0] = true;
                    else if (next[0] && calls(one, "stringResource")) {
                        next[0] = false;
                        code.pop().loadConstant("");
                    }
                }));
            } else if (method.code().get().elementStream().anyMatch(e -> text(name, e) != null || reads(name, e))) {
                found[0] = true;
                builder.transformMethod(method, MethodTransform.transformingCode((code, one) -> {
                    String text = text(name, one);
                    if (text != null) {
                        code.loadConstant(text);
                    } else if (reads(name, one)) {
                        ClassDesc from = ((InvokeInstruction) one).owner().asSymbol();
                        code.invokestatic(BRAND, "open", MethodTypeDesc.of(STREAM, from, ConstantDescs.CD_String));
                    } else {
                        code.with(one);
                    }
                }));
            } else {
                builder.with(element);
            }
        });
        return found[0] ? changed : null;
    }

    /** For the build: every class that is changed, with the pictures that are read instead of Nuvio's. */
    static void check() throws IOException {
        Set<String> names = new TreeSet<>(TEXTS.keySet());
        names.addAll(READERS);
        names.addAll(OFF);
        names.add(WINDOW);
        names.add(ABOUT);
        for (String name : names) {
            byte[] changed = change(name, SettingsTransformer.read(name));
            if (changed == null) throw new IllegalStateException(name + " has nothing to change");
            for (VerifyError error : FILES.verify(changed)) throw error;
        }
        Brand.check();
    }

    private static String text(String name, CodeElement element) {
        Map<String, String> texts = TEXTS.get(name);
        return texts != null && element instanceof ConstantInstruction constant && constant.constantValue() instanceof String text ? texts.get(text) : null;
    }

    private static boolean calls(CodeElement element, String name) {
        return element instanceof InvokeInstruction call && call.name().equalsString(name);
    }

    private static boolean reads(String name, CodeElement element) {
        return READERS.contains(name) && element instanceof InvokeInstruction call && call.name().equalsString("getResourceAsStream")
            && (call.owner().asInternalName().equals("java/lang/ClassLoader") || call.owner().asInternalName().equals("java/lang/Class"));
    }
}

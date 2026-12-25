package study.agent;

import java.io.IOException;
import java.io.InputStream;
import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.CodeBuilder;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeTransform;
import java.lang.classfile.MethodModel;
import java.lang.classfile.MethodTransform;
import java.lang.classfile.TypeKind;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.constant.MethodTypeDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.FutureTask;

/**
 * Puts the study tools into Nuvio's settings, in memory. Nuvio's settings screen then calls the functions of
 * agent/door/Door.kt in the place of some of its own, and those pass everything on.
 *
 * An exception while Compose draws would take Nuvio's window down, so all of it is tried before Nuvio opens its
 * settings: everything our pages use has to be there, and the changed screen has to pass Java's verifier.
 * If not, the settings stay as they are and the flag "settings" is raised.
 */
final class SettingsTransformer implements ClassFileTransformer {
    private static final String FOLDER = "com/nuvio/app/features/settings/";
    static final String SCREEN = FOLDER + "SettingsScreenKt";

    private static final ClassDesc DOOR = ClassDesc.of("study.door.DoorKt");
    private static final ClassDesc HOLDER = ClassDesc.of("androidx.compose.runtime.saveable.SaveableStateHolder");
    private static final ClassDesc COMPOSER = ClassDesc.of("androidx.compose.runtime.Composer");
    private static final ClassDesc CONTENT = ClassDesc.of("kotlin.jvm.functions.Function2");
    private static final ClassDesc LIST = ClassDesc.of("androidx.compose.foundation.lazy.LazyListScope");
    private static final ClassDesc SPACE = ClassDesc.of("androidx.compose.ui.unit.Dp");
    private static final ClassDesc REQUESTS = ClassDesc.of("kotlinx.coroutines.flow.Flow");

    /** The calls that change, with what to say when one of them is gone. */
    private enum Call {
        SCREEN("the call that keeps the state of both layouts"),
        WIDE("the call that shows a page in the wide layout"),
        NARROW("the call that shows a page in the narrow layout"),
        SIDEBAR("the call that draws a category in the sidebar"),
        LIST("the call that lists the categories in the narrow layout"),
        SEARCH("the call that draws the search"),
        TRACKING("the call that shows the page for tracking");

        final String what;

        Call(String what) {
            this.what = what;
        }
    }

    private byte[] original;
    private final FutureTask<byte[]> prepared = new FutureTask<>(this::prepare);

    /** Prepares everything while nobody waits for it. */
    void start() {
        Thread thread = new Thread(() -> {
            try {
                Thread.sleep(3000);
            } catch (InterruptedException e) {
                return;
            }
            prepared.run();
        }, "study tools settings");
        thread.setDaemon(true);
        thread.setPriority(Thread.MIN_PRIORITY);
        thread.start();
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (!SCREEN.equals(name)) return null;
        try {
            // Does nothing if it has run already, or is running.
            prepared.run();
            byte[] changed = prepared.get();
            if (changed == null || !Arrays.equals(original, bytes)) return null;
            Settings.watch();
            return changed;
        } catch (Throwable t) {
            Log.warn("settings", t);
            return null;
        }
    }

    private byte[] prepare() {
        try {
            long start = System.nanoTime();
            List<String> missing = new Needs(SettingsTransformer::read).missing(Needs.PAGES);
            if (!missing.isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.subList(0, Math.min(missing.size(), 8)))
                + (missing.size() > 8 ? " and " + (missing.size() - 8) + " more" : ""));
            original = read(SCREEN);
            byte[] changed = change(original);
            Log.info("settings prepared in " + (System.nanoTime() - start) / 1_000_000 + " ms");
            return changed;
        } catch (Throwable t) {
            Log.warn("settings", t);
            Backend.flag("settings", t instanceof IllegalStateException ? t.getMessage() : t);
            return null;
        }
    }

    /** A class file of this Nuvio, without loading the class. */
    static byte[] read(String name) {
        try (InputStream in = ClassLoader.getSystemResourceAsStream(name + ".class")) {
            return in == null ? null : in.readAllBytes();
        } catch (IOException e) {
            return null;
        }
    }

    static byte[] change(byte[] bytes) {
        ClassFile file = ClassFile.of();
        ClassModel model = file.parse(bytes);
        Set<Call> left = EnumSet.allOf(Call.class);
        byte[] changed = file.transformClass(model, (builder, element) -> {
            if (element instanceof MethodModel method && calls(method)) {
                builder.transformMethod(method, MethodTransform.transformingCode(new Calls(method, left)));
            } else {
                builder.with(element);
            }
        });
        for (Call call : left) throw new IllegalStateException("SettingsScreenKt is without " + call.what);
        for (VerifyError error : file.verify(changed)) throw error;
        return changed;
    }

    private static boolean calls(MethodModel method) {
        return method.code().isPresent() && method.code().get().elementStream().anyMatch(e -> call(method, e) != null);
    }

    private static Call call(MethodModel method, CodeElement element) {
        if (!(element instanceof InvokeInstruction called)) return null;
        String name = called.name().stringValue(), in = method.methodName().stringValue();
        boolean narrow = in.startsWith("MobileSettingsScreen"), wide = in.startsWith("TabletSettingsScreen");
        return switch (called.owner().asInternalName()) {
            case "androidx/compose/runtime/saveable/SaveableStateHolder" ->
                !name.equals("SaveableStateProvider") ? null : narrow ? Call.NARROW : wide ? Call.WIDE : Call.SCREEN;
            case FOLDER + "SettingsComponentsKt" -> name.equals("SettingsSidebarItem") ? Call.SIDEBAR : null;
            case FOLDER + "SettingsSearchKt" -> name.equals("settingsSearchRootContent") ? Call.SEARCH : null;
            case FOLDER + "TrackingSettingsPageKt" -> name.equals("trackingSettingsContent") ? Call.TRACKING : null;
            case FOLDER + "SettingsRootPageKt" -> narrow && name.startsWith("settingsRootContent") ? Call.LIST : null;
            default -> null;
        };
    }

    private record Calls(MethodModel method, Set<Call> left) implements CodeTransform {
        @Override
        public void accept(CodeBuilder code, CodeElement element) {
            Call call = call(method, element);
            if (call == null) {
                code.with(element);
                return;
            }
            left.remove(call);
            MethodTypeDesc type = ((InvokeInstruction) element).typeSymbol();
            switch (call) {
                case SIDEBAR -> code.invokestatic(DOOR, "sidebarItem", type);
                case SEARCH -> code.invokestatic(DOOR, "search", type);
                case LIST, TRACKING -> {
                    // Only the list itself changes, which is the first argument. The second one of the tracking page is the layout.
                    int[] slots = new int[type.parameterCount()];
                    for (int i = slots.length - 1; i > 0; i--) {
                        TypeKind kind = TypeKind.from(type.parameterType(i));
                        code.storeLocal(kind, slots[i] = code.allocateLocal(kind));
                    }
                    if (call == Call.LIST) code.invokestatic(DOOR, "list", MethodTypeDesc.of(LIST, LIST));
                    else code.iload(slots[1]).invokestatic(DOOR, "tracking", MethodTypeDesc.of(LIST, LIST, ConstantDescs.CD_boolean));
                    for (int i = 1; i < slots.length; i++) code.loadLocal(TypeKind.from(type.parameterType(i)), slots[i]);
                    code.with(element);
                }
                case SCREEN, WIDE, NARROW -> {
                    // The last argument has hints about what has changed since the last time. They do not fit our function.
                    int composer = code.allocateLocal(TypeKind.REFERENCE);
                    code.pop().astore(composer);
                    if (call == Call.SCREEN) {
                        code.aload(composer).iconst_0().invokestatic(DOOR, "screen",
                            MethodTypeDesc.of(ConstantDescs.CD_void, HOLDER, ConstantDescs.CD_Object, CONTENT, COMPOSER, ConstantDescs.CD_int));
                    } else {
                        parameter(code, SPACE);
                        parameter(code, REQUESTS);
                        code.loadConstant(call == Call.NARROW ? 1 : 0).aload(composer).iconst_0().invokestatic(DOOR, "content",
                            MethodTypeDesc.of(ConstantDescs.CD_void, HOLDER, ConstantDescs.CD_Object, CONTENT, ConstantDescs.CD_Object, ConstantDescs.CD_Object,
                                ConstantDescs.CD_boolean, COMPOSER, ConstantDescs.CD_int));
                    }
                }
            }
        }

        /** The first parameter of this type that Nuvio's function has, or null. */
        private void parameter(CodeBuilder code, ClassDesc wanted) {
            MethodTypeDesc type = method.methodTypeSymbol();
            for (int i = 0; i < type.parameterCount(); i++) {
                if (type.parameterType(i).equals(wanted)) {
                    code.aload(code.parameterSlot(i));
                    return;
                }
            }
            code.aconst_null();
        }
    }
}

package study.agent;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassHierarchyResolver;
import java.lang.classfile.ClassModel;
import java.lang.classfile.ClassTransform;
import java.lang.classfile.CodeElement;
import java.lang.classfile.CodeModel;
import java.lang.classfile.MethodModel;
import java.lang.classfile.instruction.InvokeInstruction;
import java.lang.constant.ClassDesc;
import java.lang.instrument.ClassFileTransformer;
import java.security.ProtectionDomain;
import java.util.List;
import java.util.Map;
import java.util.concurrent.FutureTask;

/**
 * Has Nuvio's home start with what the addons said the last time (agent/home/Home.kt), in memory: the function that asks
 * an addon calls two of ours in place of Nuvio's own, and those do the same for everything that is not about the home.
 * The home also asks for more than four rows at once, so that a slow addon holds back no others.
 */
final class HomeTransformer implements ClassFileTransformer {
    private static final String ASKS = "com/nuvio/app/features/addons/AddonHttpClientKt";

    /** The start of the class that loads the rows. It has a number of its own, which can be another one in the next version. */
    private static final String LOADS = "com/nuvio/app/features/home/HomeRepository$refresh$";
    private static final Map<String, String> CALLS = Map.of("httpGetText", "get", "httpGetTextWithHeaders", "renew");
    private static final String SLOTS = "Semaphore$default";
    private static final ClassDesc HOME = ClassDesc.of("study.home.HomeKt");

    /** What Home.kt uses and does not find. */
    private final FutureTask<List<String>> missing = new FutureTask<>(() -> new Needs(SettingsTransformer::read).missing(Needs.HOME));

    void start() {
        Thread thread = new Thread(missing, "study tools home check");
        thread.setDaemon(true);
        thread.start();
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefined, ProtectionDomain domain, byte[] bytes) {
        if (name == null || !name.equals(ASKS) && !name.startsWith(LOADS)) return null;
        try {
            if (name.startsWith(LOADS) && calls(bytes, SLOTS) == null) return null;
            missing.run();
            if (!missing.get().isEmpty()) throw new IllegalStateException("missing: " + String.join(", ", missing.get()));
            return name.equals(ASKS) ? change(bytes, CALLS) : change(bytes, Map.of(SLOTS, "slots"));
        } catch (Throwable t) {
            Log.warn("home", t);
            Backend.flag("home", t instanceof IllegalStateException ? t.getMessage() : t);
            return null;
        }
    }

    /** The first call of a function in a class, or null. */
    private static InvokeInstruction calls(byte[] bytes, String function) {
        for (MethodModel method : ClassFile.of().parse(bytes).methods()) {
            for (CodeElement element : method.code().map(CodeModel::elementList).orElse(List.of())) {
                if (element instanceof InvokeInstruction call && call.name().equalsString(function)) return call;
            }
        }
        return null;
    }

    /** Has calls go to functions of Home.kt with the same shape. */
    private static byte[] change(byte[] bytes, Map<String, String> calls) {
        for (String call : calls.keySet()) if (calls(bytes, call) == null) throw new IllegalStateException("nothing calls " + call);
        ClassFile file = ClassFile.of();
        ClassModel model = file.parse(bytes);
        return file.transformClass(model, ClassTransform.transformingMethodBodies((code, element) -> {
            String ours = element instanceof InvokeInstruction call ? calls.get(call.name().stringValue()) : null;
            if (ours == null) code.with(element);
            else code.invokestatic(HOME, ours, ((InvokeInstruction) element).typeSymbol());
        }));
    }

    /** For the build: whether it works with the Nuvio that is there, and whether ours have the same shape. */
    static void check() {
        byte[] asks = SettingsTransformer.read(ASKS), loads = null;
        for (int i = 1; i < 30 && loads == null; i++) {
            byte[] one = SettingsTransformer.read(LOADS + i);
            if (one != null && calls(one, SLOTS) != null) loads = one;
        }
        if (loads == null) throw new IllegalStateException("nothing in HomeRepository.refresh calls " + SLOTS);
        for (byte[] changed : List.of(change(asks, CALLS), change(loads, Map.of(SLOTS, "slots")))) {
            for (VerifyError error : ClassFile.of(ClassFile.ClassHierarchyResolverOption.of(ClassHierarchyResolver.ofResourceParsing(ClassLoader.getSystemClassLoader()))).verify(changed)) throw error;
        }
        Needs needs = new Needs(SettingsTransformer::read);
        for (InvokeInstruction call : List.of(calls(asks, "httpGetText"), calls(asks, "httpGetTextWithHeaders"), calls(loads, SLOTS))) {
            String ours = CALLS.getOrDefault(call.name().stringValue(), "slots") + " " + call.type().stringValue();
            if (needs.find("study/home/HomeKt", ours) == null) throw new IllegalStateException("Home.kt has no " + ours);
        }
    }
}

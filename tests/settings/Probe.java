import androidx.compose.ui.awt.ComposeWindow;
import androidx.compose.ui.geometry.Rect;
import androidx.compose.ui.semantics.SemanticsConfiguration;
import androidx.compose.ui.semantics.SemanticsNode;
import androidx.compose.ui.semantics.SemanticsOwner;
import androidx.compose.ui.semantics.SemanticsProperties;
import androidx.compose.ui.semantics.SemanticsPropertyKey;
import java.awt.Window;
import java.lang.classfile.ClassFile;
import java.lang.classfile.MethodModel;
import java.lang.constant.ClassDesc;
import java.lang.constant.ConstantDescs;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.ProtectionDomain;
import java.util.List;
import java.util.Scanner;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import javax.swing.SwingUtilities;

/** Loaded into Nuvio by check.py. Says what is on the screen, from the tree that Compose keeps for screen readers. */
public final class Probe {
    public static void premain(String port, Instrumentation inst) throws Exception {
        ServerSocket server = new ServerSocket(Integer.parseInt(port), 5, InetAddress.getLoopbackAddress());
        Thread thread = new Thread(() -> {
            while (true) {
                try (Socket caller = server.accept()) {
                    String[] words = new Scanner(caller.getInputStream(), StandardCharsets.UTF_8).nextLine().split(" ");
                    AtomicReference<String> answer = new AtomicReference<>("");
                    if (words[0].equals("break")) answer.set(damage(inst, words[1], words[2]));
                    else SwingUtilities.invokeAndWait(() -> answer.set(answer(words)));
                    caller.getOutputStream().write(answer.get().getBytes(StandardCharsets.UTF_8));
                } catch (Exception e) {
                    System.err.println("probe: " + e);
                }
            }
        }, "probe");
        thread.setDaemon(true);
        thread.start();
    }

    private static String answer(String[] words) {
        for (Window window : Window.getWindows()) {
            if (!window.isShowing()) continue;
            if (!(window instanceof ComposeWindow compose)) continue;
            if (words[0].equals("size")) {
                window.setSize(Integer.parseInt(words[1]), Integer.parseInt(words[2]));
                return "";
            }
            StringBuilder out = new StringBuilder("[");
            for (SemanticsOwner owner : compose.getSemanticsOwners()) describe(owner.getRootSemanticsNode(), out);
            return out.append("]").toString();
        }
        return "[]";
    }

    /** From now on this method throws, as if there was a mistake in it. Returns how many methods have the name. */
    private static String damage(Instrumentation inst, String name, String method) throws Exception {
        Class<?> wanted = Class.forName(name, false, ClassLoader.getSystemClassLoader());
        AtomicInteger changed = new AtomicInteger();
        ClassFileTransformer damage = new ClassFileTransformer() {
            @Override
            public byte[] transform(ClassLoader loader, String file, Class<?> known, ProtectionDomain domain, byte[] bytes) {
                if (known != wanted) return null;
                ClassFile format = ClassFile.of();
                ClassDesc exception = ClassDesc.of("java.lang.IllegalStateException");
                return format.transformClass(format.parse(bytes), (type, element) -> {
                    if (element instanceof MethodModel m && m.methodName().equalsString(method) && m.code().isPresent()) {
                        changed.incrementAndGet();
                        type.withMethodBody(m.methodName(), m.methodType(), m.flags().flagsMask(), code -> code.new_(exception).dup().ldc("made by the check")
                            .invokespecial(exception, ConstantDescs.INIT_NAME, ConstantDescs.MTD_void.insertParameterTypes(0, ConstantDescs.CD_String)).athrow());
                    } else {
                        type.with(element);
                    }
                });
            }
        };
        inst.addTransformer(damage, true);
        try {
            inst.retransformClasses(wanted);
        } finally {
            inst.removeTransformer(damage);
        }
        return changed.toString();
    }

    private static void describe(SemanticsNode node, StringBuilder out) {
        SemanticsConfiguration config = node.getConfig();
        Rect box = node.getBoundsInWindow();
        StringBuilder text = new StringBuilder();
        List<?> parts = get(config, SemanticsProperties.INSTANCE.getText());
        if (parts != null) for (Object part : parts) text.append(text.isEmpty() ? "" : "\n").append(part);
        Object typed = get(config, SemanticsProperties.INSTANCE.getEditableText());
        List<String> label = get(config, SemanticsProperties.INSTANCE.getContentDescription());
        if (box.getRight() > box.getLeft() && box.getBottom() > box.getTop() && (!text.isEmpty() || typed != null || label != null)) {
            if (out.length() > 1) out.append(",\n");
            out.append("{\"text\":").append(quote(text)).append(",\"label\":").append(quote(label == null ? "" : String.join("\n", label)))
                .append(",\"typed\":").append(typed == null ? "null" : quote(typed))
                .append(",\"focused\":").append(Boolean.TRUE.equals(get(config, SemanticsProperties.INSTANCE.getFocused())))
                .append(",\"box\":[").append(box.getLeft()).append(',').append(box.getTop()).append(',').append(box.getRight()).append(',').append(box.getBottom()).append("]}");
        }
        for (SemanticsNode child : node.getChildren()) describe(child, out);
    }

    private static <T> T get(SemanticsConfiguration config, SemanticsPropertyKey<T> key) {
        return config.getOrElseNullable(key, () -> null);
    }

    private static String quote(Object value) {
        return '"' + value.toString().replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", "\\n").replaceAll("[\\x00-\\x1f]", " ") + '"';
    }
}

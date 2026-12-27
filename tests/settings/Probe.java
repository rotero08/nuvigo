import androidx.compose.ui.awt.ComposeWindow;
import androidx.compose.ui.geometry.Rect;
import androidx.compose.ui.semantics.SemanticsConfiguration;
import androidx.compose.ui.semantics.SemanticsNode;
import androidx.compose.ui.semantics.SemanticsOwner;
import androidx.compose.ui.semantics.SemanticsProperties;
import androidx.compose.ui.semantics.SemanticsPropertyKey;
import com.nuvio.app.features.addons.AddonRepository;
import com.nuvio.app.features.home.HomeCatalogSettingsRepository;
import com.nuvio.app.features.home.HomeRepository;
import java.awt.Component;
import java.awt.Frame;
import java.awt.Image;
import java.awt.Point;
import java.awt.Window;
import java.awt.event.InputEvent;
import java.awt.event.KeyEvent;
import java.awt.event.MouseEvent;
import java.awt.event.MouseWheelEvent;
import java.awt.event.WindowEvent;
import java.awt.image.BufferedImage;
import java.io.IOException;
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
import java.util.concurrent.Callable;
import java.util.concurrent.FutureTask;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.stream.Collectors;
import javax.imageio.ImageIO;
import javax.swing.SwingUtilities;

/**
 * Loaded into Nuvio by check.py, which sends it one line for each question. It says what is on the screen, from the
 * tree that Compose keeps for screen readers, and plays the mouse and the keyboard where the check has no display of
 * its own.
 */
public final class Probe {
    /** Where the played pointer is, in pixels of the window. */
    private static int x, y;

    public static void premain(String port, Instrumentation inst) throws Exception {
        ServerSocket server = new ServerSocket(Integer.parseInt(port), 5, InetAddress.getLoopbackAddress());
        Thread thread = new Thread(() -> {
            while (true) {
                try (Socket caller = server.accept()) {
                    String[] words = new Scanner(caller.getInputStream(), StandardCharsets.UTF_8).nextLine().split(" ");
                    FutureTask<String> answer = new FutureTask<>(() -> answer(words, inst));
                    if (words[0].equals("break")) answer.run();
                    else SwingUtilities.invokeLater(answer);
                    caller.getOutputStream().write(answer.get().getBytes(StandardCharsets.UTF_8));
                } catch (Exception e) {
                    System.err.println("probe: " + e);
                }
            }
        }, "probe");
        thread.setDaemon(true);
        thread.start();
        if (Integer.getInteger("probe.account") instanceof Integer seconds) Thread.ofPlatform().daemon().start(() -> account(inst, seconds));
    }

    /**
     * With an account, Nuvio takes the order of the home's rows from there when it starts. Here it does so again and again
     * for some seconds, because nobody knows the moment, with an order that is as old as the start.
     */
    private static void account(Instrumentation inst, int seconds) {
        try {
            Class<?> settings = null;
            while (settings == null) {
                Thread.sleep(20);
                for (Class<?> one : inst.getAllLoadedClasses()) if (one.getName().equals("com.nuvio.app.features.home.HomeCatalogSettingsRepository")) settings = one;
            }
            Object repository = settings.getField("INSTANCE").get(null);
            Object order = settings.getMethod("exportToSyncPayload").invoke(repository);
            for (long end = System.currentTimeMillis() + seconds * 1000L; System.currentTimeMillis() < end; Thread.sleep(60)) {
                settings.getMethod("applyFromRemote", order.getClass()).invoke(repository, order);
            }
            System.err.println("probe: the account has given its order");
        } catch (Exception e) {
            System.err.println("probe: " + e);
        }
    }

    private static String answer(String[] words, Instrumentation inst) throws Exception {
        if (words[0].equals("break")) return damage(inst, words[1], words[2]);
        if (words[0].equals("address")) return System.getenv("STUDY_TOOLS_URL");
        if (words[0].equals("home")) return home();
        for (Window window : Window.getWindows()) {
            if (!window.isShowing() || !(window instanceof ComposeWindow compose)) continue;
            Callable<String> done = switch (words[0]) {
                case "screen" -> () -> {
                    StringBuilder out = new StringBuilder("[");
                    for (SemanticsOwner owner : compose.getSemanticsOwners()) describe(owner.getRootSemanticsNode(), out);
                    return out.append("]").toString();
                };
                case "size" -> () -> {
                    if (words.length > 1) window.setSize(Integer.parseInt(words[1]), Integer.parseInt(words[2]));
                    // What is inside of the window, in the pixels that the boxes are in.
                    Rect inside = compose.getSemanticsOwners().iterator().next().getRootSemanticsNode().getBoundsInWindow();
                    return "[" + inside.getRight() + "," + inside.getBottom() + "]";
                };
                case "hang" -> () -> {
                    Runtime.getRuntime().addShutdownHook(new Thread(() -> {
                        try {
                            Thread.sleep(600_000);
                        } catch (InterruptedException e) {
                            // Then it ends.
                        }
                    }));
                    return "";
                };
                case "quit" -> () -> {
                    window.getToolkit().getSystemEventQueue().postEvent(new WindowEvent(window, WindowEvent.WINDOW_CLOSING));
                    return "";
                };
                case "brand" -> () -> "[" + quote(window instanceof Frame frame ? frame.getTitle() : "") + "," + ourIcon(window) + "]";
                default -> () -> {
                    play(compose, words);
                    return "";
                };
            };
            return done.call();
        }
        return "[]";
    }

    /**
     * What Nuvio's home has: whether it still loads, how many large pictures, its rows with their titles, how many addons
     * have answered, and the order of all rows in the settings.
     */
    private static String home() {
        var home = HomeRepository.INSTANCE.getUiState().getValue();
        StringBuilder rows = new StringBuilder();
        for (var row : home.getSections()) {
            StringBuilder titles = new StringBuilder();
            for (var item : row.getItems()) titles.append(titles.isEmpty() ? "" : ",").append(quote(item.getName()));
            rows.append(rows.isEmpty() ? "" : ",").append("{\"name\":").append(quote(row.getTitle())).append(",\"key\":").append(quote(row.getKey())).append(",\"titles\":[").append(titles).append("]}");
        }
        var addons = AddonRepository.INSTANCE.getUiState().getValue().getAddons();
        return "{\"loading\":" + home.isLoading() + ",\"large\":" + home.getHeroItems().size() + ",\"addons\":" + addons.size()
            + ",\"known\":" + addons.stream().filter(addon -> addon.getManifest() != null).count() + ",\"rows\":[" + rows + "],\"order\":["
            + HomeCatalogSettingsRepository.INSTANCE.getUiState().getValue().getItems().stream().map(item -> quote(item.getKey())).collect(Collectors.joining(",")) + "]}";
    }

    /** Whether the icon of the window has the colours of ours. The system may have asked for another size. */
    private static boolean ourIcon(Window window) throws IOException {
        BufferedImage ours = ImageIO.read(ClassLoader.getSystemResourceAsStream("study/brand/icon.png"));
        if (window.getIconImages().isEmpty()) return false;
        for (Image image : window.getIconImages()) {
            BufferedImage theirs = new BufferedImage(image.getWidth(null), image.getHeight(null), BufferedImage.TYPE_INT_ARGB);
            theirs.getGraphics().drawImage(image, 0, 0, null);
            for (double[] at : new double[][] {{0.65, 0.5}, {0.25, 0.78}, {0.1, 0.15}}) {
                int a = ours.getRGB((int) (at[0] * ours.getWidth()), (int) (at[1] * ours.getHeight()));
                int b = theirs.getRGB((int) (at[0] * theirs.getWidth()), (int) (at[1] * theirs.getHeight()));
                for (int shift = 0; shift < 32; shift += 8) if (Math.abs((a >>> shift & 255) - (b >>> shift & 255)) > 48) return false;
            }
        }
        return true;
    }

    private static void play(ComposeWindow window, String[] words) throws ReflectiveOperationException {
        long now = System.currentTimeMillis();
        var events = window.getToolkit().getSystemEventQueue();
        if (words[0].equals("key")) {
            Component focused = window.getMostRecentFocusOwner() == null ? window : window.getMostRecentFocusOwner();
            boolean letter = words[1].length() == 1;
            int code = KeyEvent.class.getField("VK_" + words[1].toUpperCase()).getInt(null);
            char character = letter ? words[1].charAt(0) : KeyEvent.CHAR_UNDEFINED;
            events.postEvent(new KeyEvent(focused, KeyEvent.KEY_PRESSED, now, 0, code, character));
            if (letter) events.postEvent(new KeyEvent(focused, KeyEvent.KEY_TYPED, now, 0, KeyEvent.VK_UNDEFINED, character));
            events.postEvent(new KeyEvent(focused, KeyEvent.KEY_RELEASED, now, 0, code, character));
            return;
        }
        if (words[0].equals("move")) {
            double scale = window.getGraphicsConfiguration().getDefaultTransform().getScaleX();
            x = (int) (Integer.parseInt(words[1]) / scale);
            y = (int) (Integer.parseInt(words[2]) / scale);
        }
        Component target = SwingUtilities.getDeepestComponentAt(window.getContentPane(), x, y);
        Point at = SwingUtilities.convertPoint(window.getContentPane(), x, y, target);
        int button = words[0].equals("move") || words[0].equals("wheel") ? 0 : Integer.parseInt(words[1]);
        events.postEvent(switch (words[0]) {
            case "move" -> new MouseEvent(target, MouseEvent.MOUSE_MOVED, now, 0, at.x, at.y, 0, false);
            case "press" -> new MouseEvent(target, MouseEvent.MOUSE_PRESSED, now, InputEvent.getMaskForButton(button), at.x, at.y, 1, false, button);
            case "release" -> new MouseEvent(target, MouseEvent.MOUSE_RELEASED, now, 0, at.x, at.y, 1, false, button);
            case "wheel" -> new MouseWheelEvent(target, MouseEvent.MOUSE_WHEEL, now, 0, at.x, at.y, 0, false, MouseWheelEvent.WHEEL_UNIT_SCROLL, 3, Integer.parseInt(words[1]));
            default -> throw new IllegalArgumentException(words[0]);
        });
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
                    // Kotlin adds a suffix to the names of some functions, for the types of their parameters.
                    if (element instanceof MethodModel m && m.methodName().stringValue().split("-")[0].equals(method) && m.code().isPresent()) {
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
        // A list keeps rows ready that are not on the screen. They have no place, but still say one.
        if (!node.getLayoutInfo().isPlaced()) return;
        SemanticsConfiguration config = node.getConfig();
        SemanticsProperties known = SemanticsProperties.INSTANCE;
        Rect box = node.getBoundsInWindow();
        List<?> texts = get(config, known.getText());
        List<String> labels = get(config, known.getContentDescription());
        Object typed = get(config, known.getEditableText()), on = get(config, known.getToggleableState());
        if (box.getRight() > box.getLeft() && box.getBottom() > box.getTop() && (texts != null || typed != null || labels != null || on != null)) {
            if (out.length() > 1) out.append(",\n");
            out.append("{\"text\":").append(quote(texts == null ? "" : String.join("\n", texts.stream().map(Object::toString).toList())))
                .append(",\"label\":").append(quote(labels == null ? "" : String.join("\n", labels)))
                .append(",\"typed\":").append(typed == null ? "null" : quote(typed))
                .append(",\"on\":").append(on == null ? "null" : on.toString().equals("On"))
                .append(",\"focused\":").append(Boolean.TRUE.equals(get(config, known.getFocused())))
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

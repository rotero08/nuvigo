package study.agent;

import java.awt.Taskbar;
import java.awt.Toolkit;
import java.awt.Window;
import java.io.IOException;
import java.io.InputStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.instrument.Instrumentation;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import javax.imageio.ImageIO;

/**
 * Our name, our logo and a place of our own in the task bar, so that Nuvio can be installed next to this app and both
 * can be open at once. BrandTransformer puts the calls to this class into Nuvio.
 */
public final class Brand {
    static final String NAME = "Nuvigo";
    /** Task bars find the menu entry with it: src/install.rs writes the same one there. */
    static final String ID = "nuvigo";
    private static final String WINDOWS_ID = "DelfosT.Nuvigo";

    private static final String SYSTEM = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
    private static final boolean MAC = SYSTEM.contains("mac"), WINDOWS = !MAC && SYSTEM.contains("win");

    private Brand() {}

    /** Before Nuvio starts, and before it opens a window. */
    static void start(Instrumentation inst) {
        try {
            if (MAC) {
                System.setProperty("apple.awt.application.name", NAME);
            } else if (WINDOWS) {
                try (Arena arena = Arena.ofConfined()) {
                    var set = SymbolLookup.libraryLookup("shell32.dll", arena).findOrThrow("SetCurrentProcessExplicitAppUserModelID");
                    Linker.nativeLinker().downcallHandle(set, FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS))
                        .invokeWithArguments(arena.allocateFrom(WINDOWS_ID, StandardCharsets.UTF_16LE));
                }
            } else {
                Module desktop = ModuleLayer.boot().findModule("java.desktop").orElseThrow();
                inst.redefineModule(desktop, Set.of(), Map.of(), Map.of("sun.awt.X11", Set.of(Brand.class.getModule())), Set.of(), Map.of());
            }
        } catch (Throwable t) {
            Log.warn("brand", t);
        }
    }

    /** Nuvio's window is made, but not on the screen yet. */
    public static void window(Window window) {
        try {
            if (MAC) {
                if (Taskbar.isTaskbarSupported()) Taskbar.getTaskbar().setIconImage(ImageIO.read(ours("icon.png")));
            } else if (!WINDOWS) {
                // The name of the program's class goes to the window otherwise, the same one as in Nuvio.
                Class<?> toolkit = Class.forName("sun.awt.X11.XToolkit");
                if (!toolkit.isInstance(Toolkit.getDefaultToolkit())) return;
                Field name = toolkit.getDeclaredField("awtAppClassName");
                name.setAccessible(true);
                name.set(null, ID);
            }
        } catch (Throwable t) {
            Log.warn("brand", t);
        }
    }

    public static InputStream open(ClassLoader loader, String path) {
        InputStream ours = instead(path);
        return ours != null ? ours : loader.getResourceAsStream(path);
    }

    public static InputStream open(Class<?> type, String path) {
        InputStream ours = instead(path);
        return ours != null ? ours : type.getResourceAsStream(path);
    }

    /** Our picture for one of Nuvio's, whatever colour of it is asked for. */
    private static InputStream instead(String path) {
        if (path == null) return null;
        String name = path.substring(path.lastIndexOf('/') + 1);
        if (name.startsWith("app_logo_wordmark")) return ours("wordmark.png");
        if (name.startsWith("app_icon_") && name.endsWith(".png")) return ours("icon.png");
        if (name.startsWith("app-icon-")) return ours(name.endsWith(".ico") ? "icon.ico" : name.endsWith(".png") ? "icon.png" : name);
        if (name.equals("launch_symbol.png")) return ours("launch.png");
        if (name.startsWith("splash") && name.endsWith(".json")) return ours("splash.json");
        return null;
    }

    private static InputStream ours(String name) {
        return Brand.class.getResourceAsStream("/study/brand/" + name);
    }

    /** For the build: whether all pictures are there. */
    static void check() throws IOException {
        for (String name : new String[] {"icon.png", "icon.ico", "wordmark.png", "launch.png", "splash.json"}) {
            try (InputStream in = ours(name)) {
                if (in == null) throw new IOException("assets/brand/" + name + " is missing");
            }
        }
    }
}

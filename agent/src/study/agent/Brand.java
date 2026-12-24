package study.agent;

import java.awt.Taskbar;
import java.awt.Toolkit;
import java.awt.Window;
import java.awt.event.WindowAdapter;
import java.awt.event.WindowEvent;
import java.io.IOException;
import java.io.InputStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemoryLayout;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.instrument.Instrumentation;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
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
                    SymbolLookup shell = SymbolLookup.libraryLookup("shell32.dll", arena);
                    call(shell, "SetCurrentProcessExplicitAppUserModelID", arena.allocateFrom(WINDOWS_ID, StandardCharsets.UTF_16LE));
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
                window.addWindowListener(new WindowAdapter() {
                    @Override
                    public void windowOpened(WindowEvent event) {
                        nameOnMac();
                    }
                });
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

    /**
     * The menu bar and the Dock show the name that macOS keeps of each open app, at first the one of Nuvio's bundle.
     * Set before the window is open, the app would stay behind the others.
     */
    private static void nameOnMac() {
        try (Arena arena = Arena.ofConfined()) {
            SymbolLookup core = SymbolLookup.libraryLookup("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation", arena);
            SymbolLookup apps = SymbolLookup.libraryLookup("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/LaunchServices", arena);
            int utf8 = 0x08000100, session = -2;
            MemorySegment name = (MemorySegment) call(core, "CFStringCreateWithCString", MemorySegment.NULL, arena.allocateFrom(NAME), utf8);
            MemorySegment key = apps.findOrThrow("_kLSDisplayNameKey").reinterpret(ValueLayout.ADDRESS.byteSize()).get(ValueLayout.ADDRESS, 0);
            MemorySegment us = (MemorySegment) call(apps, "_LSGetCurrentApplicationASN");
            if (us.address() != 0) call(apps, "_LSSetApplicationInformationItem", session, us, key, name, MemorySegment.NULL);
        } catch (Throwable t) {
            Log.warn("brand", t);
        }
    }

    /** A function of the system. All of these give a pointer, or a number that nobody looks at. */
    private static Object call(SymbolLookup library, String function, Object... values) throws Throwable {
        MemoryLayout[] types = Arrays.stream(values).map(v -> v instanceof MemorySegment ? ValueLayout.ADDRESS : ValueLayout.JAVA_INT).toArray(MemoryLayout[]::new);
        return Linker.nativeLinker().downcallHandle(library.findOrThrow(function), FunctionDescriptor.of(ValueLayout.ADDRESS, types)).invokeWithArguments(values);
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

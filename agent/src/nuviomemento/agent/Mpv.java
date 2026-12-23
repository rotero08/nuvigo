package nuviomemento.agent;

import java.io.IOException;
import java.io.RandomAccessFile;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;
import java.util.stream.Stream;

/**
 * Opens mpv's own JSON IPC on the player Nuvio just created. The bridge has no function for that,
 * so the mpv_handle is looked up inside the bridge's player object: it is the one pointer whose
 * target starts with the client name "main", which is what mpv_create() writes there.
 */
final class Mpv {
    private static final String OS = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
    private static final boolean WINDOWS = OS.contains("win");
    private static final boolean MAC = OS.contains("mac") || OS.contains("darwin");
    private static final Linker LINKER = Linker.nativeLinker();
    private static final int NAME_SIZE = 64;
    private static final int SCAN_BYTES = 8192;

    private Mpv() {}

    interface Memory extends AutoCloseable {
        /** Reads without ever faulting. False when the range is not readable. */
        boolean read(long address, byte[] into);

        @Override
        default void close() {}
    }

    /** Returns the path of the libmpv that is loaded, so the backend can use the same one. */
    static String openIpc(long player, String path) throws Throwable {
        String library = libraryPath();
        if (library == null) throw new IllegalStateException("libmpv is not loaded");
        long handle;
        try (Memory memory = memory()) {
            handle = findHandle(memory, player);
        }
        if (handle == 0) throw new IllegalStateException("mpv handle not found");
        SymbolLookup mpv = SymbolLookup.libraryLookup(Path.of(library), Arena.global());
        MethodHandle set = LINKER.downcallHandle(mpv.find("mpv_set_property_async").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG,
                ValueLayout.ADDRESS, ValueLayout.JAVA_INT, ValueLayout.ADDRESS));
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment value = arena.allocate(ValueLayout.ADDRESS);
            value.set(ValueLayout.ADDRESS, 0, arena.allocateFrom(path));
            // Asynchronous on purpose: this thread is the one that creates the player.
            int status = (int) set.invokeExact(MemorySegment.ofAddress(handle), 0L,
                arena.allocateFrom("input-ipc-server"), 1 /* MPV_FORMAT_STRING */, value);
            if (status < 0) throw new IllegalStateException("mpv refused the IPC path: " + status);
        }
        return library;
    }

    static long findHandle(Memory memory, long player) {
        byte[] name = new byte[NAME_SIZE];
        byte[] page = new byte[1024];
        for (int offset = 0; offset < SCAN_BYTES; offset += page.length) {
            if (!memory.read(player + offset, page)) return 0;
            for (int i = 0; i + 8 <= page.length; i += 8) {
                long candidate = 0;
                for (int b = 7; b >= 0; b--) candidate = candidate << 8 | (page[i + b] & 0xff);
                if ((candidate & 7) != 0 || candidate < 0x10000 || candidate >>> 47 != 0) continue;
                if (memory.read(candidate, name) && isMainClient(name)) return candidate;
            }
        }
        return 0;
    }

    private static boolean isMainClient(byte[] name) {
        if (name[0] != 'm' || name[1] != 'a' || name[2] != 'i' || name[3] != 'n') return false;
        for (int i = 4; i < name.length; i++) if (name[i] != 0) return false;
        return true;
    }

    private static Memory memory() throws Throwable {
        if (WINDOWS) return windowsMemory();
        if (MAC) return macMemory();
        RandomAccessFile file = new RandomAccessFile("/proc/self/mem", "r");
        return new Memory() {
            @Override
            public boolean read(long address, byte[] into) {
                try {
                    file.seek(address);
                    file.readFully(into);
                    return true;
                } catch (IOException e) {
                    return false;
                }
            }

            @Override
            public void close() {
                try {
                    file.close();
                } catch (IOException ignored) {
                    // Nothing to do about it.
                }
            }
        };
    }

    private static Memory windowsMemory() {
        SymbolLookup kernel = SymbolLookup.libraryLookup("kernel32", Arena.global());
        MethodHandle read = LINKER.downcallHandle(kernel.find("ReadProcessMemory").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS, ValueLayout.ADDRESS,
                ValueLayout.ADDRESS, ValueLayout.JAVA_LONG, ValueLayout.ADDRESS));
        MemorySegment self = MemorySegment.ofAddress(-1L);
        return (address, into) -> {
            try (Arena arena = Arena.ofConfined()) {
                MemorySegment out = arena.allocate(into.length);
                MemorySegment count = arena.allocate(ValueLayout.JAVA_LONG);
                int ok = (int) read.invokeExact(self, MemorySegment.ofAddress(address), out, (long) into.length, count);
                if (ok == 0 || count.get(ValueLayout.JAVA_LONG, 0) != into.length) return false;
                MemorySegment.copy(out, ValueLayout.JAVA_BYTE, 0, into, 0, into.length);
                return true;
            } catch (Throwable t) {
                return false;
            }
        };
    }

    private static Memory macMemory() {
        SymbolLookup system = LINKER.defaultLookup();
        int task = system.find("mach_task_self_").orElseThrow().reinterpret(4).get(ValueLayout.JAVA_INT, 0);
        MethodHandle read = LINKER.downcallHandle(system.find("mach_vm_read_overwrite").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.JAVA_LONG,
                ValueLayout.JAVA_LONG, ValueLayout.ADDRESS, ValueLayout.ADDRESS));
        return (address, into) -> {
            try (Arena arena = Arena.ofConfined()) {
                MemorySegment out = arena.allocate(into.length);
                MemorySegment count = arena.allocate(ValueLayout.JAVA_LONG);
                int status = (int) read.invokeExact(task, address, (long) into.length, out, count);
                if (status != 0 || count.get(ValueLayout.JAVA_LONG, 0) != into.length) return false;
                MemorySegment.copy(out, ValueLayout.JAVA_BYTE, 0, into, 0, into.length);
                return true;
            } catch (Throwable t) {
                return false;
            }
        };
    }

    private static String libraryPath() throws Throwable {
        if (WINDOWS) return windowsLibrary();
        if (MAC) return macLibrary();
        try (Stream<String> lines = Files.lines(Path.of("/proc/self/maps"), StandardCharsets.UTF_8)) {
            return lines.map(line -> line.indexOf('/') < 0 ? "" : line.substring(line.indexOf('/')))
                .filter(path -> path.substring(path.lastIndexOf('/') + 1).startsWith("libmpv.so"))
                .findFirst().orElse(null);
        }
    }

    private static String windowsLibrary() throws Throwable {
        SymbolLookup kernel = SymbolLookup.libraryLookup("kernel32", Arena.global());
        MethodHandle module = LINKER.downcallHandle(kernel.find("GetModuleHandleW").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.ADDRESS, ValueLayout.ADDRESS));
        MethodHandle fileName = LINKER.downcallHandle(kernel.find("GetModuleFileNameW").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT, ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.JAVA_INT));
        try (Arena arena = Arena.ofConfined()) {
            for (String name : new String[] {"libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"}) {
                MemorySegment found = (MemorySegment) module.invokeExact(arena.allocateFrom(name, StandardCharsets.UTF_16LE));
                if (found.address() == 0) continue;
                MemorySegment out = arena.allocate(65536);
                int length = (int) fileName.invokeExact(found, out, 32768);
                if (length <= 0) continue;
                byte[] text = new byte[length * 2];
                MemorySegment.copy(out, ValueLayout.JAVA_BYTE, 0, text, 0, text.length);
                return new String(text, StandardCharsets.UTF_16LE);
            }
        }
        return null;
    }

    private static String macLibrary() throws Throwable {
        SymbolLookup system = LINKER.defaultLookup();
        MethodHandle count = LINKER.downcallHandle(system.find("_dyld_image_count").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.JAVA_INT));
        MethodHandle name = LINKER.downcallHandle(system.find("_dyld_get_image_name").orElseThrow(),
            FunctionDescriptor.of(ValueLayout.ADDRESS, ValueLayout.JAVA_INT));
        int images = (int) count.invokeExact();
        for (int i = 0; i < images; i++) {
            MemorySegment text = (MemorySegment) name.invokeExact(i);
            if (text.address() == 0) continue;
            String path = text.reinterpret(4096).getString(0);
            if (path.substring(path.lastIndexOf('/') + 1).startsWith("libmpv")) return path;
        }
        return null;
    }
}

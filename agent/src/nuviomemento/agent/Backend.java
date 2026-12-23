package nuviomemento.agent;

import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URI;
import java.nio.charset.StandardCharsets;

/** The local nuvio-memento process that started Nuvio. Reached over loopback with a secret in the URL. */
final class Backend {
    static String base;
    static String ipcPrefix;
    static final boolean HIDE_NUVIO_UPDATER = "1".equals(System.getenv("NUVIO_MEMENTO_HIDE_UPDATER"));
    /** Off after our pages in Nuvio's settings failed in this version of Nuvio. */
    static final boolean SETTINGS = !"off".equals(System.getenv("NUVIO_MEMENTO_SETTINGS"));

    private Backend() {}

    static boolean configure() {
        base = System.getenv("NUVIO_MEMENTO_URL");
        ipcPrefix = System.getenv("NUVIO_MEMENTO_IPC");
        return base != null && base.startsWith("http://127.0.0.1:") && ipcPrefix != null && !ipcPrefix.isEmpty();
    }

    /** Posts and returns the answer, or null when the backend did not answer properly. */
    static String post(String path, String body) {
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) URI.create(base + "/agent/" + path).toURL().openConnection(Proxy.NO_PROXY);
            c.setConnectTimeout(500);
            c.setReadTimeout(3000);
            c.setRequestMethod("POST");
            c.setDoOutput(true);
            c.setRequestProperty("Content-Type", "application/json; charset=utf-8");
            byte[] data = body.getBytes(StandardCharsets.UTF_8);
            c.setFixedLengthStreamingMode(data.length);
            try (OutputStream out = c.getOutputStream()) {
                out.write(data);
            }
            if (c.getResponseCode() != 200) return null;
            try (InputStream in = c.getInputStream()) {
                return new String(in.readAllBytes(), StandardCharsets.UTF_8);
            }
        } catch (Exception e) {
            Log.info("backend did not answer " + path + ": " + e);
            return null;
        } finally {
            if (c != null) c.disconnect();
        }
    }

    /** Something the mod needs from Nuvio is not there. The names are the ones in src/flags.rs. */
    static void flag(String name, Object found) {
        post("flag", "{\"name\":" + quote(name) + ",\"found\":" + quote(found) + "}");
    }

    static String quote(Object value) {
        if (value == null) return "null";
        String s = value.toString();
        StringBuilder b = new StringBuilder(s.length() + 16).append('"');
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            switch (ch) {
                case '"' -> b.append("\\\"");
                case '\\' -> b.append("\\\\");
                default -> {
                    if (ch < 0x20 || Character.isSurrogate(ch) || ch == 0x2028 || ch == 0x2029) {
                        b.append(String.format("\\u%04x", (int) ch));
                    } else {
                        b.append(ch);
                    }
                }
            }
        }
        return b.append('"').toString();
    }
}

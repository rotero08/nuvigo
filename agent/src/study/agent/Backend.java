package study.agent;

import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URI;
import java.nio.charset.StandardCharsets;

/** The local Nuvigo process that started Nuvio. Reached over loopback with a secret in the URL. */
final class Backend {
    static String base;
    static String ipcPrefix;
    static final boolean HIDE_NUVIO_UPDATER = "1".equals(System.getenv("STUDY_TOOLS_HIDE_UPDATER"));
    /** Off after our pages in Nuvio's settings failed in this version of Nuvio. */
    static final boolean SETTINGS = !"off".equals(System.getenv("STUDY_TOOLS_SETTINGS"));

    /** The same for recommendations and numbers on its home and the pages of titles. */
    static final boolean ADVICE = !"off".equals(System.getenv("STUDY_TOOLS_ADVICE"));

    /** Whether the home starts with what the addons said the last time. The program gives a folder for that. */
    static final boolean HOME = System.getenv("STUDY_TOOLS_KEPT") != null;

    /** Whether the page of a title shows at once what is known of it. */
    static final boolean TITLE = !"off".equals(System.getenv("STUDY_TOOLS_TITLE"));

    private Backend() {}

    static boolean configure() {
        base = System.getenv("STUDY_TOOLS_URL");
        ipcPrefix = System.getenv("STUDY_TOOLS_IPC");
        return base != null && base.startsWith("http://127.0.0.1:") && ipcPrefix != null && !ipcPrefix.isEmpty();
    }

    /** Posts and returns the answer, or null when the backend did not answer properly. */
    static String post(String path, String body) {
        return post(path, body, 3000);
    }

    /** The same for a question that takes longer. */
    static String post(String path, String body, int patience) {
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) URI.create(base + "/agent/" + path).toURL().openConnection(Proxy.NO_PROXY);
            c.setConnectTimeout(500);
            c.setReadTimeout(patience);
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

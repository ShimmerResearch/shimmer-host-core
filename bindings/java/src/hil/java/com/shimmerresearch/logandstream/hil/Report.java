package com.shimmerresearch.logandstream.hil;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/**
 * The items' results and the report, in the Python HIL's format (hil/conftest.py,
 * {@code shimmer-logandstream-hil-report/1}). An item is the worst of its runs: fail, then
 * not_covered, then pass. No hardware: plain data and its JSON.
 */
final class Report {

    static final String SCHEMA = "shimmer-logandstream-hil-report/1";
    static final String PASS = "pass";
    static final String NOT_COVERED = "not_covered";
    static final String FAIL = "fail";
    /** A result's notes, joined, are cut to this many characters, as the Python HIL's are. */
    static final int NOTE_LIMIT = 2000;

    private static final class Item {
        String status = PASS;
        final List<String> notes = new ArrayList<String>();
        int runs;
    }

    private final Map<String, Item> items = new TreeMap<String, Item>();

    static int rank(String status) {
        if (PASS.equals(status)) {
            return 0;
        }
        if (NOT_COVERED.equals(status)) {
            return 1;
        }
        if (FAIL.equals(status)) {
            return 2;
        }
        throw new IllegalArgumentException("not a status: " + status);
    }

    void record(String item, String status, String note) {
        rank(status);
        Item r = items.get(item);
        if (r == null) {
            r = new Item();
            items.put(item, r);
        }
        r.runs++;
        if (rank(status) > rank(r.status)) {
            r.status = status;
        }
        r.notes.add(note);
    }

    String status(String item) {
        Item r = items.get(item);
        return r == null ? null : r.status;
    }

    boolean anyFailed() {
        for (Item r : items.values()) {
            if (FAIL.equals(r.status)) {
                return true;
            }
        }
        return false;
    }

    /** The results, by id: id, status, runs and note. */
    List<Map<String, Object>> results() {
        List<Map<String, Object>> out = new ArrayList<Map<String, Object>>();
        for (Map.Entry<String, Item> e : items.entrySet()) {
            Map<String, Object> r = new LinkedHashMap<String, Object>();
            r.put("id", e.getKey());
            r.put("status", e.getValue().status);
            r.put("runs", e.getValue().runs);
            String note = String.join("; ", e.getValue().notes);
            r.put("note", note.length() > NOTE_LIMIT ? note.substring(0, NOTE_LIMIT) : note);
            out.add(r);
        }
        return out;
    }

    /** The unit, as the report lists it. {@code identity} is the handshake's INITIALISED text, or null. */
    static Map<String, Object> unit(String name, String platform, String mac, String identity) {
        Map<String, Object> u = new LinkedHashMap<String, Object>();
        u.put("name", name);
        u.put("platform", platform);
        u.put("mac", mac);
        u.put("radio", "");
        List<Object> transports = new ArrayList<Object>();
        transports.add("classic");
        u.put("transports", transports);
        u.put("identity", identity);
        return u;
    }

    /**
     * The whole report. {@code abi} is null if it could not be read; {@code os} is the host's
     * operating system and version. The operator is always empty: never the user's name (hil/SPEC.md).
     */
    Map<String, Object> report(String commit, String libraryVersion, Integer abi, String bench, String os,
            String created, long durationS, List<Map<String, Object>> units) {
        Map<String, Object> library = new LinkedHashMap<String, Object>();
        library.put("version", libraryVersion);
        library.put("abi", abi);
        library.put("binding", "java");
        Map<String, Object> r = new LinkedHashMap<String, Object>();
        r.put("schema", SCHEMA);
        r.put("kind", "automated");
        r.put("binding", "java");
        r.put("subject", "shimmer-logandstream");
        r.put("commit", commit);
        r.put("library", library);
        r.put("os", os);
        r.put("bench", bench);
        r.put("operator", "");
        r.put("created", created);
        r.put("duration_s", durationS);
        r.put("units", units);
        r.put("results", results());
        return r;
    }

    // --- JSON, as Python's json.dumps(indent=2) lays it out -------------------------------------

    static String json(Object value) {
        StringBuilder out = new StringBuilder();
        write(out, value, 0);
        return out.append('\n').toString();
    }

    private static void write(StringBuilder out, Object value, int depth) {
        if (value == null) {
            out.append("null");
        } else if (value instanceof String) {
            quote(out, (String) value);
        } else if (value instanceof Boolean || value instanceof Integer || value instanceof Long) {
            out.append(value);
        } else if (value instanceof Number) {
            double d = ((Number) value).doubleValue();
            if (Double.isNaN(d) || Double.isInfinite(d)) {
                out.append("null");
            } else {
                out.append(d);
            }
        } else if (value instanceof Map) {
            Map<?, ?> map = (Map<?, ?>) value;
            if (map.isEmpty()) {
                out.append("{}");
                return;
            }
            out.append('{');
            boolean first = true;
            for (Map.Entry<?, ?> e : map.entrySet()) {
                out.append(first ? "\n" : ",\n");
                first = false;
                indent(out, depth + 1);
                quote(out, String.valueOf(e.getKey()));
                out.append(": ");
                write(out, e.getValue(), depth + 1);
            }
            out.append('\n');
            indent(out, depth);
            out.append('}');
        } else if (value instanceof List) {
            List<?> list = (List<?>) value;
            if (list.isEmpty()) {
                out.append("[]");
                return;
            }
            out.append('[');
            boolean first = true;
            for (Object v : list) {
                out.append(first ? "\n" : ",\n");
                first = false;
                indent(out, depth + 1);
                write(out, v, depth + 1);
            }
            out.append('\n');
            indent(out, depth);
            out.append(']');
        } else {
            throw new IllegalArgumentException("no JSON for " + value.getClass());
        }
    }

    private static void indent(StringBuilder out, int depth) {
        for (int i = 0; i < depth; i++) {
            out.append("  ");
        }
    }

    /** A JSON string, with non-ASCII escaped as Python's ensure_ascii does. */
    private static void quote(StringBuilder out, String s) {
        out.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
            case '"':
                out.append("\\\"");
                break;
            case '\\':
                out.append("\\\\");
                break;
            case '\n':
                out.append("\\n");
                break;
            case '\r':
                out.append("\\r");
                break;
            case '\t':
                out.append("\\t");
                break;
            default:
                if (c < 0x20 || c > 0x7E) {
                    out.append(String.format("\\u%04x", (int) c));
                } else {
                    out.append(c);
                }
            }
        }
        out.append('"');
    }
}

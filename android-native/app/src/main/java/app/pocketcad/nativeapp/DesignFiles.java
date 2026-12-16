package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.text.Normalizer;
import java.util.*;

final class DesignFiles {
    private DesignFiles() {}

    /** One result per picker. null means pending, empty string means cancelled. */
    static final class Answer {
        private String value;
        synchronized void set(String answer) { value = answer; }
        synchronized String take() {
            String next = value;
            value = null;
            return next;
        }
    }

    static String withSuffix(String typed, String suffix) {
        String stem = typed.trim();
        if (stem.isEmpty() || stem.equals(".") || stem.equals("..")) return null;
        if (!suffix.isEmpty() && stem.toLowerCase(Locale.ROOT).endsWith(suffix.toLowerCase(Locale.ROOT))) {
            stem = stem.substring(0,stem.length()-suffix.length()).trim();
        }
        if (stem.isEmpty() || stem.equals(".") || stem.equals("..")) return null;
        String file = clean(stem) + suffix;
        // The atomic writer also needs a dot, version suffix, PID and timestamp
        // beside the target. Leave space for them and a collision number.
        return file.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 215 ? file : null;
    }

    static boolean canOpen(String name) {
        return name.toLowerCase(Locale.ROOT).matches(".*[.](sc|scprt|scasm|scdwg|solidcraft|json)");
    }

    static boolean isExport(String name) {
        return name.toLowerCase(Locale.ROOT).matches(".*[.](step|stp|igs|iges|stl|3mf|obj|glb|usd|usda|usdc|usdz|3dm|dxf|svg|pdf|png)");
    }

    /** Only a finished local document or single-file export can start a save receipt.
     * Read from the two app save roots and the per-import directories only. */
    static boolean isSavedFile(File source, File external, File internal, File imports) throws IOException {
        if (source == null || source.getParentFile() == null || source.isHidden() || source.getName().startsWith(".")
                || (!canOpen(source.getName()) && !isExport(source.getName()))
                || !Files.isRegularFile(source.toPath(), LinkOption.NOFOLLOW_LINKS) || source.length() <= 0) return false;
        File parent = source.getCanonicalFile().getParentFile();
        if (parent == null || !parent.equals(source.getParentFile().getCanonicalFile())) return false;
        if ((external != null && parent.equals(external.getCanonicalFile())) || parent.equals(internal.getCanonicalFile())) return true;
        return canOpen(source.getName()) && parent.getName().startsWith("open-")
                && imports.getCanonicalFile().equals(parent.getParentFile());
    }

    interface Destination {
        OutputStream write() throws IOException;
        InputStream read() throws IOException;
    }

    private static byte[] transfer(InputStream in, OutputStream out) throws IOException {
        if (in == null) throw new IOException("The document provider did not supply a stream");
        MessageDigest digest;
        try { digest = MessageDigest.getInstance("SHA-256"); }
        catch (NoSuchAlgorithmException error) { throw new IOException(error); }
        byte[] block = new byte[65536];
        int count;
        long bytes = 0;
        while ((count = in.read(block)) != -1) {
            if (count == 0) throw new IOException("Stalled document stream");
            if (out != null) out.write(block, 0, count);
            digest.update(block, 0, count);
            bytes += count;
        }
        if (bytes == 0) throw new IOException("Empty document");
        return digest.digest();
    }

    // Wait for close, then read from the provider again. Never report a
    // successful copy for a truncated stream or a failed close.
    static void copyVerified(File source, Destination dest) throws IOException {
        if (!Files.isRegularFile(source.toPath(), LinkOption.NOFOLLOW_LINKS) || source.length() <= 0) {
            throw new IOException("No completed file to copy");
        }
        byte[] original;
        try (InputStream in = Files.newInputStream(source.toPath(), LinkOption.NOFOLLOW_LINKS);
             OutputStream out = dest.write()) {
            if (out == null) throw new IOException("No destination stream");
            original = transfer(in, out);
            out.flush();
        }
        try (InputStream in = dest.read()) {
            if (!MessageDigest.isEqual(original, transfer(in, null))) throw new IOException("The saved copy is different");
        }
    }

    static String clean(String raw) {
        String name = raw == null ? "" : raw.trim().replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "_");
        if (name.isEmpty() || name.equals(".") || name.equals("..")) return "picked-file";
        if (name.startsWith(".")) name = "_" + name;
        return name;
    }

    // Keep the original extension. A fresh folder prevents collisions and interrupted
    // copies from damaging a previously imported design, even across provider accounts.
    static File receive(File parent, String raw, InputStream in) throws IOException {
        if (in == null) throw new IOException("Missing input stream");
        Files.createDirectories(parent.toPath());
        Path dir = Files.createTempDirectory(parent.toPath(), "open-");
        Path target = dir.resolve(clean(raw));
        try {
            // Never list a half-written import, even if the OS ends this process mid-copy.
            Path staging = dir.resolve(".partial");
            Files.copy(in, staging);
            Files.move(staging,target,StandardCopyOption.ATOMIC_MOVE);
            return target.toFile();
        } catch (IOException | RuntimeException failure) {
            Files.deleteIfExists(dir.resolve(".partial"));
            Files.deleteIfExists(dir);
            throw failure;
        }
    }

    // Resolve metadata on the IO thread once. A filtered row always keeps its own file,
    // even if another import has exactly the same name.
    static final class Saved {
        final File file;
        final long modified, bytes;
        private final String key;

        Saved(File file) {
            this.file = file;
            modified = file.lastModified();
            bytes = file.length();
            key = searchKey(file.getName());
        }
    }

    private static String searchKey(String text) {
        return Normalizer.normalize(text, Normalizer.Form.NFKC).toLowerCase(Locale.ROOT);
    }

    static List<Saved> filter(List<Saved> files, String query) {
        String text = searchKey(query).trim();
        if (text.isEmpty()) return files;
        String[] words = text.split("\\s+");
        List<Saved> matches = new ArrayList<>();
        outer: for (Saved item : files) {
            for (String word : words) if (!item.key.contains(word)) continue outer;
            matches.add(item);
        }
        return matches;
    }

    private static void include(List<Saved> files, File file) {
        if (file.getName().startsWith(".") || file.isHidden() || !Files.isRegularFile(file.toPath(), LinkOption.NOFOLLOW_LINKS)) return;
        Saved entry = new Saved(file);
        if (entry.bytes > 0) files.add(entry);
    }

    static List<Saved> list(File... roots) {
        List<Saved> files = new ArrayList<>();
        for (File root : roots) {
            if (root == null || Files.isSymbolicLink(root.toPath())) continue;
            File[] items = root.listFiles();
            if (items == null) continue;
            for (File f : items) {
                if (f.isHidden() || f.getName().startsWith(".") || Files.isSymbolicLink(f.toPath())) continue;
                if (f.isDirectory()) {
                    // Imported projects and multi-file exports use one directory per design.
                    File[] children = f.listFiles();
                    if (children != null) for (File child : children) include(files, child);
                } else include(files, f);
            }
        }
        files.sort(Comparator.comparingLong((Saved s) -> s.modified).reversed().thenComparing(s -> s.file.getName()));
        return files;
    }
}

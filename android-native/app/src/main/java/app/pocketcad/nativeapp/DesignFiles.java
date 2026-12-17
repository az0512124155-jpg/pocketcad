package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.text.Normalizer;
import java.util.*;
import java.util.zip.Deflater;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

final class DesignFiles {
    private DesignFiles() {}
    private static final int NAME_BYTES = 215;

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
        return file.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= NAME_BYTES ? file : null;
    }

    static boolean canOpen(String name) {
        return name.toLowerCase(Locale.ROOT).matches(".*[.](sc|scprt|scasm|scdwg|solidcraft|json)");
    }

    // A provider can report application/octet-stream for all CAD documents.
    // Never take a path from the intent or infer a format from an opaque URI.
    static String incomingName(String supplied, String type) {
        if (supplied != null && supplied.length() > 4096) return null;
        String name = importName(supplied);
        if (name != null && !name.trim().isEmpty()) {
            String file = clean(name);
            if (file.lastIndexOf('.') > 0) {
                if (!isModel(file)) return null;
                return numbered(file, 0);
            }
        }
        String suffix;
        switch (type == null ? "" : type.toLowerCase(Locale.ROOT)) {
            case "model/stl": case "application/sla": case "application/x-stl": suffix = ".stl"; break;
            case "model/step": case "model/stp": case "application/step": case "application/x-step": suffix = ".step"; break;
            case "model/iges": case "application/iges": suffix = ".iges"; break;
            case "model/obj": suffix = ".obj"; break;
            case "model/3mf": case "application/vnd.ms-3mfdocument": suffix = ".3mf"; break;
            case "model/gltf-binary": suffix = ".glb"; break;
            case "model/gltf+json": suffix = ".gltf"; break;
            case "model/vnd.usd": suffix = ".usd"; break;
            case "model/vnd.usda": suffix = ".usda"; break;
            case "model/vnd.usdc": suffix = ".usdc"; break;
            case "model/vnd.usdz+zip": case "model/vnd.usd+zip": suffix = ".usdz"; break;
            case "model/x-3dm": suffix = ".3dm"; break;
            case "application/x-freecad": suffix = ".FCStd"; break;
            case "model/ply": case "model/x-ply": case "application/x-ply": suffix = ".ply"; break;
            default: return null;
        }
        return numbered(clean(name) + suffix, 0);
    }

    static boolean isModel(String file) {
        // A scan opens through doc.open's point-cloud path. It is never
        // presented as a solid that supports face editing.
        return file.toLowerCase(Locale.ROOT).matches(".+[.](sc|scprt|scasm|scdwg|solidcraft|step|stp|igs|iges|stl|3mf|obj|glb|gltf"
                + "|usd|usda|usdc|usdz|3dm|fcstd|ply|pcd|e57|xyz|pts|asc)");
    }

    // Keep a registered model type when a public copy leaves PocketCAD.
    // A private design extension has no generic text or JSON association.
    static String mediaType(String name) {
        switch (name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT)) {
            case "step": case "stp": return "model/step";
            case "iges": case "igs": return "model/iges";
            case "stl": return "model/stl";
            case "3mf": return "model/3mf";
            case "obj": return "model/obj";
            case "zip": return "application/zip";
            case "glb": return "model/gltf-binary";
            case "gltf": return "model/gltf+json";
            case "usda": return "model/vnd.usda";
            case "usdz": return "model/vnd.usdz+zip";
            default: return "application/octet-stream";
        }
    }

    // MediaStore can append a number AFTER an unknown extension ("part.sc (1)").
    // Choose a free name before inserting, keeping the extension at the end.
    static String numbered(String name, int number) {
        int dot = name.lastIndexOf('.');
        String stem = dot > 0 ? name.substring(0, dot) : name;
        String suffix = (number > 0 ? " (" + number + ")" : "") + (dot > 0 ? name.substring(dot) : "");
        // Inspect only a bounded prefix of a provider's name.
        int end = Math.min(stem.length(), NAME_BYTES);
        if (end < stem.length() && Character.isHighSurrogate(stem.charAt(end - 1))) end--;
        while (end > 0 && (stem.substring(0, end) + suffix).getBytes(java.nio.charset.StandardCharsets.UTF_8).length > NAME_BYTES) {
            end = stem.offsetByCodePoints(end, -1);
        }
        return stem.substring(0, end) + suffix;
    }

    static String freeName(String name, Set<String> used) throws IOException {
        for (int i = 0; i <= used.size(); i++) {
            String candidate = numbered(name, i);
            if (!used.contains(candidate)) return candidate;
        }
        throw new IOException("No available download name");
    }

    static boolean sameExtension(String wanted, String actual) {
        if (actual == null || actual.isEmpty()) return false;
        int ext = wanted.lastIndexOf('.');
        return ext <= 0 || actual.toLowerCase(Locale.ROOT).endsWith(wanted.substring(ext).toLowerCase(Locale.ROOT));
    }

    // Older downloads may already have the collision marker at the end.
    // Correct only the imported working name, never the source document.
    static String importName(String name) {
        if (name == null) return null;
        int marker = name.lastIndexOf(" (");
        if (marker <= 0 || !name.substring(marker).matches(" \\([0-9]{1,9}\\)")) return name;
        String original = name.substring(0, marker);
        if (!canOpen(original) && !isExport(original) && !isModel(original)) return name;
        int dot = original.lastIndexOf('.');
        return original.substring(0, dot) + name.substring(marker) + original.substring(dot);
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

    private static byte[] transfer(InputStream in, OutputStream out, long expected) throws IOException {
        if (in == null) throw new IOException("The document provider did not supply a stream");
        MessageDigest digest;
        try { digest = MessageDigest.getInstance("SHA-256"); }
        catch (NoSuchAlgorithmException error) { throw new IOException(error); }
        byte[] block = new byte[65536];
        int count;
        long remaining = expected;
        while ((count = in.read(block)) != -1) {
            if (count == 0) throw new IOException("Stalled document stream");
            if (count > remaining) throw new IOException("More data than the selected version");
            if (out != null) out.write(block, 0, count);
            digest.update(block, 0, count);
            remaining -= count;
        }
        if (remaining != 0) throw new IOException("Incomplete document");
        return digest.digest();
    }

    private static InputStream selected(Saved saved) throws IOException {
        File source = saved.file;
        if (!Files.isRegularFile(source.toPath(), LinkOption.NOFOLLOW_LINKS) || saved.bytes <= 0) {
            throw new IOException("No completed file to copy");
        }
        InputStream in = Files.newInputStream(source.toPath(), LinkOption.NOFOLLOW_LINKS);
        // Pin the actual version before opening any output stream.
        if (source.length() != saved.bytes || source.lastModified() != saved.modified) {
            in.close();
            throw new IOException("The selected version has changed");
        }
        return in;
    }

    // Wait for close, then read from the provider again. Never report a
    // successful copy for a truncated stream or a failed close.
    static void copyVerified(Saved saved, Destination dest) throws IOException {
        byte[] original;
        try (InputStream in = selected(saved)) {
            try (OutputStream out = dest.write()) {
                if (out == null) throw new IOException("No destination stream");
                original = transfer(in, out, saved.bytes);
                out.flush();
            }
        }
        try (InputStream in = dest.read()) {
            if (!MessageDigest.isEqual(original, transfer(in, null, saved.bytes))) throw new IOException("The saved copy is different");
        }
    }

    // The OBJ writer emits a sibling MTL only for models with body colours.
    // Derive its name from the trusted local filename. Never follow a path
    // supplied by a model. Ignore an unrelated library left by an older export.
    private static boolean begins(Saved saved, String prefix) {
        try (InputStream in = new BufferedInputStream(selected(saved))) {
            for (byte b : prefix.getBytes(StandardCharsets.UTF_8)) {
                if (in.read() != (b & 255)) return false;
            }
            return true;
        } catch (IOException | RuntimeException ignored) {
            return false;
        }
    }

    private static void entry(ZipOutputStream zip, Saved file) throws IOException {
        try (InputStream in = selected(file)) {
            zip.putNextEntry(new ZipEntry(file.file.getName()));
            transfer(in, zip, file.bytes);
            zip.closeEntry();
        }
    }

    // Keep all geometry lines byte-for-byte. In our own generated OBJ only
    // mtllib and usemtl start with m or u. Comment them out when the person
    // asks for one standalone mesh. Do not buffer arbitrarily long lines.
    private static void geometry(Saved obj, OutputStream out) throws IOException {
        try (InputStream in = selected(obj)) {
            byte[] block = new byte[65536];
            long remaining = obj.bytes;
            boolean first = true;
            int n;
            while ((n = in.read(block)) != -1) {
                if (n == 0 || n > remaining) throw new IOException("Unexpected OBJ length");
                for (int i = 0; i < n; i++) {
                    if (first && (block[i] == 'm' || block[i] == 'u')) block[i] = '#';
                    first = block[i] == '\n';
                }
                remaining -= n;
                out.write(block, 0, n);
            }
            if (remaining != 0) throw new IOException("Truncated OBJ");
        }
    }

    static void copyModel(Saved saved, boolean colours, File cache, Destination dest) throws IOException {
        if (!saved.objLibrary) {
            if (colours) throw new IOException("No material library");
            copyVerified(saved, dest);
            return;
        }
        if (colours && saved.material == null) throw new IOException("Missing material library");
        // Stage privately. A corrupt pair or a full disk must never start a
        // partial transfer to the selected provider. Verify the final bytes.
        Path scratch = Files.createTempFile(cache.toPath(), "model-", colours ? ".zip" : ".obj");
        try {
            try (OutputStream out = new BufferedOutputStream(Files.newOutputStream(scratch))) {
                if (colours) {
                    try (ZipOutputStream zip = new ZipOutputStream(out)) {
                        zip.setLevel(Deflater.BEST_SPEED);
                        entry(zip, saved);
                        entry(zip, saved.material);
                    }
                } else {
                    geometry(saved, out);
                }
            }
            copyVerified(new Saved(scratch.toFile()), dest);
        } finally {
            Files.deleteIfExists(scratch);
        }
    }

    static String clean(String raw) {
        // Keep Hebrew and Arabic letters, but stop a supplied direction override
        // or a line separator from disguising the extension in the picker.
        String name = raw == null ? "" : raw.trim().replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}\\u2028-\\u202e\\u2066-\\u2069]", "_");
        if (name.isEmpty() || name.equals(".") || name.equals("..")) return "picked-file";
        if (name.startsWith(".")) name = "_" + name;
        return name;
    }

    // Keep the original extension. A fresh folder prevents collisions and interrupted
    // copies from damaging a previously imported design, even across provider accounts.
    static File receive(File parent, String raw, InputStream in) throws IOException {
        return receive(parent, raw, in, Long.MAX_VALUE);
    }

    static final class TooLarge extends IOException { }

    static File receive(File parent, String raw, InputStream in, long limit) throws IOException {
        if (in == null) throw new IOException("Missing input stream");
        // Keep space for the atomic writer's temporary name next to the
        // editable copy. The original document keeps its full name.
        String name = clean(raw);
        if (canOpen(name) || isExport(name) || isModel(name)) name = numbered(name, 0);
        Files.createDirectories(parent.toPath());
        Path dir = Files.createTempDirectory(parent.toPath(), "open-");
        try {
            Path target = dir.resolve(name);
            // Never list a half-written import, even if the OS ends this process mid-copy.
            Path staging = dir.resolve(".partial");
            long bytes = 0;
            try (OutputStream out = Files.newOutputStream(staging, StandardOpenOption.CREATE_NEW)) {
                byte[] block = new byte[65536];
                int count;
                while ((count = in.read(block)) != -1) {
                    if (count <= 0) throw new IOException("Stalled document stream");
                    if (count > limit - bytes) throw new TooLarge();
                    out.write(block, 0, count);
                    bytes += count;
                }
            }
            if (bytes == 0) throw new IOException("Empty document");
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
        final String original;
        final boolean imported;
        final boolean objLibrary;
        final Saved material;
        Saved previous;

        Saved(File file) {
            this.file = file;
            modified = file.lastModified();
            bytes = file.length();
            String name = file.getName();
            File parent = file.getParentFile();
            imported = parent != null && parent.getName().startsWith("open-")
                    && parent.getParentFile() != null && parent.getParentFile().getName().equals("design-imports");
            original = name.endsWith(".bak") ? name.substring(0, name.length() - 4) : null;
            key = searchKey(original != null ? original : name);
            Saved sibling = null;
            boolean linked = false;
            if (parent != null && parent.getName().equals("PocketCAD") && name.toLowerCase(Locale.ROOT).endsWith(".obj")
                    && name.equals(clean(name)) && !name.startsWith(".")) {
                String library = name.substring(0, name.length() - 4) + ".mtl";
                linked = begins(this, "# SolidCraft OBJ export (mm)\nmtllib " + library + "\n");
                if (linked) {
                    Saved candidate = new Saved(new File(parent, library));
                    if (begins(candidate, "# SolidCraft material library\n")) sibling = candidate;
                }
            }
            objLibrary = linked;
            material = sibling;
        }

        String archiveName() {
            String name = file.getName();
            return material == null ? name : numbered(name.substring(0, name.length() - 4) + ".zip", 0);
        }

        // A backup is a complete earlier file. Give the device copy its real extension
        // and a distinct name, without renaming either version in the app.
        String copyName(String previousLabel) {
            if (original == null) return file.getName();
            int dot = original.lastIndexOf('.');
            if (dot <= 0) return file.getName();
            String ext = original.substring(dot);
            String base = original.substring(0, dot);
            String prefix = previousLabel + " - ";
            int end = base.length();
            while (end > 0 && (prefix + base.substring(0, end) + ext).getBytes(java.nio.charset.StandardCharsets.UTF_8).length > NAME_BYTES) {
                end = base.offsetByCodePoints(end, -1);
            }
            return prefix + base.substring(0, end) + ext;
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
        String name = file.getName();
        if (name.startsWith(".") || name.endsWith(".tmp") || name.endsWith(".lock") || name.toLowerCase(Locale.ROOT).endsWith(".mtl")
                || file.isHidden() || !Files.isRegularFile(file.toPath(), LinkOption.NOFOLLOW_LINKS)) return;
        Saved entry = new Saved(file);
        if (entry.original != null && !canOpen(entry.original) && !isExport(entry.original)) return;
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
        // Group by full path, never by just the name. If the current file is
        // gone, its intact backup must still be reachable.
        Map<File, Saved> current = new HashMap<>();
        for (Saved entry : files) if (entry.original == null) current.put(entry.file, entry);
        files.removeIf(entry -> {
            if (entry.original == null) return false;
            Saved owner = current.get(new File(entry.file.getParentFile(), entry.original));
            if (owner == null) return false;
            owner.previous = entry;
            return true;
        });
        files.sort(Comparator.comparingLong((Saved s) -> s.modified).reversed().thenComparing(s -> s.file.getName()));
        return files;
    }
}

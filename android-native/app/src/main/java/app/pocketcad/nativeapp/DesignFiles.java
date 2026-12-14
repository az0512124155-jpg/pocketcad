package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.file.*;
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
        return file.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 240 ? file : null;
    }

    static boolean canOpen(String name) {
        return name.toLowerCase(Locale.ROOT).matches(".*[.](sc|scprt|scasm|scdwg|solidcraft|json)");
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

    static List<File> list(File... roots) {
        List<File> files = new ArrayList<>();
        for (File root : roots) {
            if (root == null || Files.isSymbolicLink(root.toPath())) continue;
            File[] items = root.listFiles();
            if (items == null) continue;
            for (File f : items) {
                if (f.isHidden() || Files.isSymbolicLink(f.toPath())) continue;
                if (f.isFile()) files.add(f);
                else if (f.isDirectory()) {
                    // Imported projects and multi-file exports use one directory per design.
                    File[] children = f.listFiles();
                    if (children != null) for (File child : children) {
                        if (!child.getName().startsWith(".") && !child.isHidden() && Files.isRegularFile(child.toPath(), LinkOption.NOFOLLOW_LINKS)) files.add(child);
                    }
                }
            }
        }
        files.sort(Comparator.comparingLong(File::lastModified).reversed().thenComparing(File::getName));
        return files;
    }
}

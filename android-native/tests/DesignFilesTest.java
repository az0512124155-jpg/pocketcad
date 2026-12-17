package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.zip.ZipInputStream;

public class DesignFilesTest {
    static void check(boolean ok, String label) {
        if (!ok) throw new AssertionError(label);
        System.out.println("PASS " + label);
    }

    private static final class TestDestination implements DesignFiles.Destination {
        final String mode;
        final ByteArrayOutputStream written = new ByteArrayOutputStream();
        boolean closed;
        TestDestination(String mode) { this.mode = mode; }
        public OutputStream write() {
            if (mode.equals("missing output")) return null;
            return new FilterOutputStream(written) {
                @Override public void close() throws IOException {
                    super.close();
                    closed = true;
                    if (mode.equals("failed close")) throw new IOException("No space left");
                }
                @Override public void write(byte[] data, int offset, int length) throws IOException {
                    if (mode.equals("partial block")) {
                        written.write(data, offset, length / 2);
                        throw new IOException("Interrupted in the first block");
                    }
                    if (mode.equals("write interrupted") && written.size() > 0) throw new IOException("Interrupted");
                    written.write(data, offset, length);
                }
            };
        }
        public InputStream read() {
            if (!closed) throw new AssertionError("read before close");
            if (mode.equals("missing read")) return null;
            byte[] data = written.toByteArray();
            if (mode.equals("truncated")) data = Arrays.copyOf(data, data.length-1);
            if (mode.equals("extra data")) data = Arrays.copyOf(data, data.length+1);
            if (mode.equals("corrupt")) data[data.length/2] ^= 1;
            if (mode.equals("empty")) data = new byte[0];
            return new ByteArrayInputStream(data);
        }
    }

    private static void colourCopies(Path root, Path app) throws IOException {
        Path cache = Files.createDirectory(root.resolve("exports-cache"));
        Path obj = app.resolve("קובייה 7.obj");
        Path mtl = app.resolve("קובייה 7.mtl");
        String library = "# SolidCraft material library\nnewmtl Red\nKd 1 0 0\n";
        String prefix = "# SolidCraft OBJ export (mm)\nmtllib " + mtl.getFileName() + "\n";
        String shape = "v 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n";
        String text = prefix + "o " + "a".repeat(65532 - prefix.getBytes(StandardCharsets.UTF_8).length)
                + "\nusemtl Red\n" + shape;
        Files.writeString(obj, text);
        Files.writeString(mtl, library);
        DesignFiles.Saved model = new DesignFiles.Saved(obj.toFile());
        check(model.material != null && model.archiveName().equals("קובייה 7.zip"), "material and OBJ paired by local name");
        check(DesignFiles.mediaType(model.archiveName()).equals("application/zip"), "colour ZIP type");
        check(DesignFiles.filter(DesignFiles.list(app.toFile()), "קובייה").size() == 1, "one row per coloured export");
        TestDestination zip = new TestDestination("ready");
        DesignFiles.copyModel(model, true, cache.toFile(), zip);
        try (ZipInputStream contents = new ZipInputStream(new ByteArrayInputStream(zip.written.toByteArray()))) {
            check(contents.getNextEntry().getName().equals(obj.getFileName().toString())
                    && Arrays.equals(contents.readAllBytes(), Files.readAllBytes(obj)), "archive keeps OBJ and original library reference");
            check(contents.getNextEntry().getName().equals(mtl.getFileName().toString())
                    && Arrays.equals(contents.readAllBytes(), Files.readAllBytes(mtl)), "archive preserves material colours");
            check(contents.getNextEntry() == null, "no unrelated project data in ZIP");
        }
        TestDestination mesh = new TestDestination("ready");
        DesignFiles.copyModel(model, false, cache.toFile(), mesh);
        String single = mesh.written.toString(StandardCharsets.UTF_8);
        check(single.endsWith(shape) && !single.contains("\nmtllib ") && !single.contains("\nusemtl "),
                "standalone OBJ has the same geometry and no missing dependency");
        check(Files.readString(obj).equals(text) && Files.readString(mtl).equals(library), "source files unchanged");
        for (boolean colours : new boolean[]{true, false}) {
            for (String mode : Arrays.asList("corrupt", "truncated", "failed close", "missing read", "partial block")) {
                try {
                    DesignFiles.copyModel(model, colours, cache.toFile(), new TestDestination(mode));
                    throw new AssertionError("Published a damaged OBJ delivery");
                } catch (IOException expected) {
                    check(cache.toFile().list().length == 0, (colours ? "ZIP " : "OBJ ") + mode + " rejected and cleaned up");
                }
            }
        }
        Files.writeString(mtl, library + "newmtl Later\n");
        TestDestination stale = new TestDestination("ready");
        try {
            DesignFiles.copyModel(model, true, cache.toFile(), stale);
            throw new AssertionError("Included an unrelated material version");
        } catch (IOException expected) {
            check(stale.written.size() == 0 && cache.toFile().list().length == 0, "changed materials stop before the destination");
        }
        Files.writeString(obj, prefix.replace(mtl.getFileName().toString(), "../other.mtl") + shape);
        check(new DesignFiles.Saved(obj.toFile()).material == null, "model cannot name a different material source");
        Files.writeString(obj, "# SolidCraft OBJ export (mm)\n" + shape);
        DesignFiles.Saved plain = new DesignFiles.Saved(obj.toFile());
        check(plain.material == null && !plain.objLibrary, "stale library beside plain OBJ ignored");
        TestDestination original = new TestDestination("ready");
        DesignFiles.copyModel(plain, false, cache.toFile(), original);
        check(Arrays.equals(original.written.toByteArray(), Files.readAllBytes(obj)), "plain OBJ copied byte for byte");
    }

    private static void verifiedCopies(Path root, File imported) throws IOException {
        Path app = Files.createDirectory(root.resolve("PocketCAD"));
        File working = app.resolve("מארז מחשב 12.sc").toFile();
        byte[] bytes = new byte[160013];
        new Random(41).nextBytes(bytes);
        Files.write(working.toPath(), bytes);
        TestDestination result = new TestDestination("ready");
        DesignFiles.Saved selected = new DesignFiles.Saved(working);
        DesignFiles.copyVerified(selected, result);
        check(Arrays.equals(result.written.toByteArray(), bytes), "verified a multi-block copy");
        for (String mode : Arrays.asList("truncated", "extra data", "corrupt", "missing output", "failed close", "empty", "missing read", "write interrupted")) {
            try {
                DesignFiles.copyVerified(selected, new TestDestination(mode));
                throw new AssertionError("Accepted " + mode);
            } catch (IOException expected) {
                check(Arrays.equals(Files.readAllBytes(working.toPath()), bytes), mode + " refused and source intact");
            }
        }
        File imports = root.toFile();
        check(DesignFiles.isSavedFile(working, null, app.toFile(), imports), "private design confirmed");
        check(DesignFiles.isSavedFile(imported, null, app.toFile(), imports), "imported copy confirmed");
        for (String extension : Arrays.asList("STeP", "stl", "3mf", "glb", "dxf", "pdf", "svg", "usdz", "3dm", "obj", "png")) {
            File export = Files.write(app.resolve("חלק." + extension), bytes).toFile();
            check(DesignFiles.isSavedFile(export, app.toFile(), root.toFile(), imports)
                    && !DesignFiles.canOpen(export.getName()), "confirmed single export " + extension);
        }
        for (String name : Arrays.asList("session.ron", "backup.sc.tmp", "model.sdf", "part.urdf", ".private.sc")) {
            File excluded = Files.write(app.resolve(name), bytes).toFile();
            check(!DesignFiles.isSavedFile(excluded, null, app.toFile(), imports), "excluded receipt " + name);
        }
        File stray = Files.write(imported.toPath().resolveSibling("mesh.stl"), bytes).toFile();
        check(!DesignFiles.isSavedFile(stray, null, app.toFile(), imports), "no export from an imported project folder");
        Path elsewhere = Files.createDirectory(root.resolve("other"));
        File unrelated = Files.write(elsewhere.resolve("unrelated.sc"), bytes).toFile();
        check(!DesignFiles.isSavedFile(unrelated, null, app.toFile(), imports), "unrelated file excluded");
        File empty = Files.createFile(app.resolve("empty.sc")).toFile();
        check(!DesignFiles.isSavedFile(empty, null, app.toFile(), imports), "empty save excluded");
        try {
            DesignFiles.copyVerified(new DesignFiles.Saved(empty), new TestDestination("ready"));
            throw new AssertionError("A zero byte save cannot be published");
        } catch (IOException expected) {
            check(true,"empty source refused");
        }
        colourCopies(root, app);
    }

    private static void versions(Path root, File first, File second) throws IOException {
        Path bak = Files.write(first.toPath().resolveSibling("שעון.sc.bak"), new byte[]{34,12});
        Path orphan = Files.write(root.resolve("Missing.SC.bak"), new byte[]{15});
        Files.write(root.resolve("unrelated.dat.bak"), new byte[]{5});
        Files.write(root.resolve("ignored.sc.lock"), new byte[]{3});
        Files.write(root.resolve("ignored.sc.tmp"), new byte[]{3});
        Files.createFile(root.resolve("empty.sc.bak"));
        List<DesignFiles.Saved> files = DesignFiles.list(root.toFile());
        List<DesignFiles.Saved> matches = DesignFiles.filter(files, "שעון");
        check(files.size() == 7 && matches.size() == 2, "no duplicate rows for backups or temporary files");
        DesignFiles.Saved owner = matches.get(0).file.equals(first) ? matches.get(0) : matches.get(1);
        DesignFiles.Saved other = matches.get(0).file.equals(second) ? matches.get(0) : matches.get(1);
        check(other.previous == null && owner.previous.file.equals(bak.toFile()), "previous version belongs to exactly one folder");
        check(owner.copyName("Previous").equals("שעון.sc"), "current name intact");
        check(owner.previous.copyName("גרסה קודמת").equals("גרסה קודמת - שעון.sc"), "restore under a distinct Unicode name");
        DesignFiles.Saved previous = DesignFiles.filter(files, "Missing").get(0);
        check(previous.file.equals(orphan.toFile()) && previous.copyName("Previous").equals("Previous - Missing.SC"),
                "orphan backup still available with original extension");
        DesignFiles.Saved longName = new DesignFiles.Saved(root.resolve("🔵".repeat(52) + ".sc.bak").toFile());
        String name = longName.copyName("Previous version");
        check(name.endsWith(".sc") && name.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 215
                && java.nio.charset.StandardCharsets.UTF_8.newEncoder().canEncode(name), "no split UTF-8 code point on backup name");
        TestDestination result = new TestDestination("ready");
        DesignFiles.copyVerified(owner.previous, result);
        check(Arrays.equals(result.written.toByteArray(), new byte[]{34,12}) && Files.readAllBytes(first.toPath())[0]==1
                && Files.readAllBytes(second.toPath())[0]==2, "copying the previous version keeps both designs intact");
        Files.write(bak, new byte[]{5});
        TestDestination stale = new TestDestination("ready");
        try {
            DesignFiles.copyVerified(owner.previous, stale);
            throw new AssertionError("Accepted a changed version");
        } catch (IOException expected) {
            check(!stale.closed && stale.written.size() == 0, "changed version refused before writing");
        }
    }

    private static void downloadNames() throws IOException {
        Set<String> existing = new TreeSet<>(String.CASE_INSENSITIVE_ORDER);
        check(DesignFiles.freeName("Sample Plate.sc", existing).equals("Sample Plate.sc"), "first download keeps name");
        existing.add("Sample Plate.sc");
        check(DesignFiles.freeName("Sample Plate.sc", existing).equals("Sample Plate (1).sc"), "duplicate before extension");
        existing.add("Sample plate (1).SC");
        check(DesignFiles.freeName("Sample Plate.sc", existing).equals("Sample Plate (2).sc"), "case-insensitive duplicate");
        check(DesignFiles.importName("Sample Plate.sc (1)").equals("Sample Plate (1).sc"), "repair misplaced Android number on import");
        check(DesignFiles.importName("דגם 12.STEP (31)").equals("דגם 12 (31).STEP"), "repair Hebrew export name");
        check(DesignFiles.importName("Sample Plate.sc (edited)").equals("Sample Plate.sc (edited)")
                && DesignFiles.importName("a.bin (1)").equals("a.bin (1)") && DesignFiles.importName(null)==null, "repair is scoped");
        check(DesignFiles.sameExtension("Plate.sc", "Plate (1).SC") && !DesignFiles.sameExtension("Plate.sc", "Plate.sc (1)")
                && !DesignFiles.sameExtension("Plate.sc", null), "check actual provider extension");
        String longName = DesignFiles.numbered("א".repeat(106) + ".sc", 12);
        check(longName.endsWith(" (12).sc") && longName.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 215,
                "long numbered copy stays editable");
    }

    public static void main(String[] args) throws Exception {
        downloadNames();
        Path root = Files.createTempDirectory("pc-files-");
        try {
            File folder = root.toFile();
            for (String ext : Arrays.asList("sc", "scprt", "scasm", "scdwg", "solidcraft", "stp", "STEP", "iges", "igs",
                    "fcStd", "3dm", "sTL", "3mf", "OBJ", "GLB", "gltf", "usd", "usda", "usdc", "usdz",
                    "ply", "pcd", "E57", "xyz", "pts", "asc")) {
                String name = "חלק 10." + ext;
                check(name.equals(DesignFiles.incomingName(name, "application/octet-stream")), "open model by suffix " + ext);
            }
            for (String file : Arrays.asList("secret.json", "app.apk", "part.stl.exe", "picked.zip", "plugin.toml", "design.sc.bak", "x.pdf")) {
                check(DesignFiles.incomingName(file, "model/stl") == null, "reject unrelated file " + file);
            }
            check("part (4).GLTF".equals(DesignFiles.incomingName("part.GLTF (4)", null)), "numbered incoming model");
            check("picked-file.glb".equals(DesignFiles.incomingName(null, "model/gltf-binary")), "type-only single file");
            check("picked-file.ply".equals(DesignFiles.incomingName(null, "model/x-ply")), "point cloud by type");
            check(DesignFiles.incomingName("a".repeat(4096) + ".stl", "model/stl") == null, "overlong provider name refused");
            String longPart = DesignFiles.incomingName("חלק".repeat(200) + ".STEP", "model/step");
            check(longPart != null && longPart.endsWith(".STEP") && longPart.getBytes(java.nio.charset.StandardCharsets.UTF_8).length <= 216,
                    "long incoming name preserves extension and atomic save room");
            for (String ext : Arrays.asList("step", "iges", "stl", "3mf", "obj", "glb", "gltf", "usda", "usdz")) {
                String type = DesignFiles.mediaType("Part." + ext.toUpperCase(Locale.ROOT));
                check(("picked-file." + ext).equals(DesignFiles.incomingName(null, type)), "incoming type round trip " + ext);
            }
            check("application/octet-stream".equals(DesignFiles.mediaType("Draft.sc")), "design uses a private extension");
            check(DesignFiles.incomingName(null, "application/octet-stream") == null, "unknown type without suffix");
            check(DesignFiles.incomingName("external", "model/step").equals("external.step"), "provider without extension");
            check(!DesignFiles.incomingName("../folder/part.STL", "model/stl").contains("/"), "incoming path never escapes");
            try {
                DesignFiles.receive(folder, "oversize.glb", new ByteArrayInputStream(new byte[65537]), 65536);
                throw new AssertionError("oversize stream was accepted");
            } catch (DesignFiles.TooLarge full) {
                check(folder.list().length == 0, "oversized incoming stream leaves no partial copy");
            }
            try {
                DesignFiles.receive(folder, "stalled.glb", new InputStream() {
                    public int read() { return -1; }
                    public int read(byte[] block, int start, int count) { return 0; }
                }, 65536);
                throw new AssertionError("stalled provider was accepted");
            } catch (IOException stalled) {
                check(folder.list().length == 0, "stalled provider leaves no partial copy");
            }
            check("שעון.sc".equals(DesignFiles.withSuffix(" שעון ",".sc")), "localized save name");
            check("Part.v2.stl".equals(DesignFiles.withSuffix("Part.v2.STL",".stl")), "preserve suffix once");
            check(DesignFiles.withSuffix("   ",".sc")==null && DesignFiles.withSuffix(".sc",".sc")==null, "blank refused");
            check(DesignFiles.withSuffix("א".repeat(130),".sc")==null, "UTF-8 byte limit");
            check(DesignFiles.withSuffix("א".repeat(106),".sc")!=null && DesignFiles.withSuffix("א".repeat(107),".sc")==null,
                    "UTF-8 name leaves space for atomic writes and numbered copies");
            File first = DesignFiles.receive(folder, "שעון.sc", new ByteArrayInputStream(new byte[]{1}));
            File second = DesignFiles.receive(folder, "שעון.sc", new ByteArrayInputStream(new byte[]{2}));
            check(!first.equals(second) && Files.readAllBytes(first.toPath())[0]==1 && Files.readAllBytes(second.toPath())[0]==2, "same-name isolation");
            check(first.getName().equals("שעון.sc"), "Unicode name");
            check(DesignFiles.canOpen("MODEL.SC") && !DesignFiles.canOpen("part.sc.png"), "extensions");
            File odd = DesignFiles.receive(folder, "../../Bad.sc", new ByteArrayInputStream(new byte[]{3}));
            check(odd.toPath().normalize().startsWith(root) && odd.getParentFile().getParentFile().equals(folder), "single component");
            check(DesignFiles.clean("..").equals("picked-file") && DesignFiles.clean(null).equals("picked-file"), "empty names");
            check(DesignFiles.clean("מארז\u202e12\u2069.sc").equals("מארז_12_.sc"), "extension stays visible in Unicode filenames");
            check(DesignFiles.clean("גוף\u2028א.sc").equals("גוף_א.sc"), "line separator cannot conceal filename");
            check(!new DesignFiles.Saved(first).imported &&
                    new DesignFiles.Saved(root.resolve("design-imports/open-481/part.sc").toFile()).imported,
                    "imported working copy has a distinct label");
            try {
                DesignFiles.receive(folder, "partial.sc", new InputStream() {
                    int n;
                    public int read() throws IOException {
                        if (++n>10000) throw new IOException("interrupted");
                        return 1;
                    }
                });
                throw new AssertionError("expected interruption");
            } catch (IOException interrupted) {
                check(DesignFiles.list(folder).size()==3,"interrupted transfer");
            }
            Files.write(first.toPath().resolveSibling(".partial"),new byte[]{0});
            check(DesignFiles.list(null,folder).size()==3, "unfinished file hidden");
            Files.write(root.resolve("model.stl"),new byte[]{1,2,3});
            check(DesignFiles.list(folder).size()==4,"exports and projects");
            Files.createFile(root.resolve("incomplete.sc"));
            Files.write(root.resolve(".partial.sc"), new byte[]{0});
            File unit = Files.write(root.resolve("זרוע דגם 12.sc"), new byte[]{1}).toFile();
            File accent = Files.write(root.resolve("Équerre.stEP"), new byte[]{2}).toFile();
            List<DesignFiles.Saved> all = DesignFiles.list(folder);
            check(all.size()==6, "empty and hidden local files omitted");
            check(DesignFiles.filter(all, "   ") == all, "clear restores original list");
            check(DesignFiles.filter(all, "לא קיים").isEmpty(), "missing name has no result");
            check(DesignFiles.filter(all, "12  זרוע").get(0).file.equals(unit), "mixed direction words in any order");
            check(DesignFiles.filter(all, "e\u0301Q STEP").get(0).file.equals(accent), "unicode normalization and case");
            check(DesignFiles.filter(all, "StL").get(0).file.getName().equals("model.stl"), "filter by file type");
            List<DesignFiles.Saved> both = DesignFiles.filter(all, "שעון");
            check(both.size()==2 && !both.get(0).file.equals(both.get(1).file), "distinct sources with the same visible name");
            DesignFiles.Answer channel = new DesignFiles.Answer();
            channel.set("");
            check("".equals(channel.take()) && channel.take()==null, "cancel consumed once");
            Thread writer = new Thread(() -> channel.set(first.getPath()));
            writer.start();
            writer.join();
            check(first.getPath().equals(channel.take()) && channel.take()==null,"worker result consumed once");
            versions(root, first, second);
            verifiedCopies(root, first);
            File separate = root.resolve("long-imports").toFile();
            String stem = "א".repeat(104) + "🔵".repeat(8);
            byte[] input = {5,7,9};
            File imported = DesignFiles.receive(separate, stem + ".sc", new ByteArrayInputStream(input));
            check(imported.getName().equals("א".repeat(104) + "🔵.sc"), "long import remains editable without splitting a character");
            check(DesignFiles.withSuffix(imported.getName(), ".sc").equals(imported.getName()), "import can be saved again");
            check(Arrays.equals(Files.readAllBytes(imported.toPath()), input), "shortening only changed the working name");
            try {
                DesignFiles.receive(separate, "empty.sc", new ByteArrayInputStream(new byte[0]));
                throw new AssertionError("Empty document should not open");
            } catch (IOException empty) {
                check(DesignFiles.list(separate).size() == 1 && separate.listFiles().length == 1, "empty import left no working file or directory");
            }
        } finally {
            try (java.util.stream.Stream<Path> files = Files.walk(root)) {
                for (Path entry : files.sorted(Comparator.reverseOrder()).collect(java.util.stream.Collectors.toList())) Files.delete(entry);
            }
        }
    }
}

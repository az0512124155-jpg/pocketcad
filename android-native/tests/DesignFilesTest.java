package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.file.*;
import java.util.*;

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
            if (mode.equals("corrupt")) data[data.length/2] ^= 1;
            if (mode.equals("empty")) data = new byte[0];
            return new ByteArrayInputStream(data);
        }
    }

    private static void verifiedCopies(Path root, File imported) throws IOException {
        Path app = Files.createDirectory(root.resolve("PocketCAD"));
        File working = app.resolve("מארז מחשב 12.sc").toFile();
        byte[] bytes = new byte[160013];
        new Random(41).nextBytes(bytes);
        Files.write(working.toPath(), bytes);
        TestDestination result = new TestDestination("ready");
        DesignFiles.copyVerified(working, result);
        check(Arrays.equals(result.written.toByteArray(), bytes), "verified a multi-block copy");
        for (String mode : Arrays.asList("truncated", "corrupt", "missing output", "failed close", "empty", "missing read", "write interrupted")) {
            try {
                DesignFiles.copyVerified(working, new TestDestination(mode));
                throw new AssertionError("Accepted " + mode);
            } catch (IOException expected) {
                check(Arrays.equals(Files.readAllBytes(working.toPath()), bytes), mode + " refused and source intact");
            }
        }
        File imports = root.toFile();
        check(DesignFiles.isDesign(working, null, app.toFile(), imports), "private design confirmed");
        check(DesignFiles.isDesign(imported, null, app.toFile(), imports), "imported copy confirmed");
        Path elsewhere = Files.createDirectory(root.resolve("other"));
        File unrelated = Files.write(elsewhere.resolve("unrelated.sc"), bytes).toFile();
        check(!DesignFiles.isDesign(unrelated, null, app.toFile(), imports), "unrelated file excluded");
        File empty = Files.createFile(app.resolve("empty.sc")).toFile();
        check(!DesignFiles.isDesign(empty, null, app.toFile(), imports), "empty save excluded");
        try {
            DesignFiles.copyVerified(empty, new TestDestination("ready"));
            throw new AssertionError("A zero byte save cannot be published");
        } catch (IOException expected) {
            check(true,"empty source refused");
        }
    }

    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("pc-files-");
        try {
            File folder = root.toFile();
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
            DesignFiles.Answer channel = new DesignFiles.Answer();
            channel.set("");
            check("".equals(channel.take()) && channel.take()==null, "cancel consumed once");
            Thread writer = new Thread(() -> channel.set(first.getPath()));
            writer.start();
            writer.join();
            check(first.getPath().equals(channel.take()) && channel.take()==null,"worker result consumed once");
            verifiedCopies(root, first);
        } finally {
            try (java.util.stream.Stream<Path> files = Files.walk(root)) {
                for (Path entry : files.sorted(Comparator.reverseOrder()).collect(java.util.stream.Collectors.toList())) Files.delete(entry);
            }
        }
    }
}

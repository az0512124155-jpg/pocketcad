package app.pocketcad.nativeapp;

import java.io.*;
import java.nio.file.*;
import java.util.*;

public class DesignFilesTest {
    static void check(boolean ok, String label) {
        if (!ok) throw new AssertionError(label);
        System.out.println("PASS " + label);
    }

    public static void main(String[] args) throws Exception {
        Path root = Files.createTempDirectory("pc-files-");
        try {
            File folder = root.toFile();
            check("שעון.sc".equals(DesignFiles.withSuffix(" שעון ",".sc")), "localized save name");
            check("Part.v2.stl".equals(DesignFiles.withSuffix("Part.v2.STL",".stl")), "preserve suffix once");
            check(DesignFiles.withSuffix("   ",".sc")==null && DesignFiles.withSuffix(".sc",".sc")==null, "blank refused");
            check(DesignFiles.withSuffix("א".repeat(130),".sc")==null, "UTF-8 byte limit");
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
        } finally {
            try (java.util.stream.Stream<Path> files = Files.walk(root)) {
                for (Path entry : files.sorted(Comparator.reverseOrder()).collect(java.util.stream.Collectors.toList())) Files.delete(entry);
            }
        }
    }
}

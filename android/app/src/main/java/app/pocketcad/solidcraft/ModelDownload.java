package app.pocketcad.solidcraft;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.util.Base64;
import android.webkit.WebView;
import android.widget.Toast;

import androidx.webkit.WebViewCompat;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.util.Collections;

final class ModelDownload {
    static final int CREATE_FILE = 2;
    private static final int MAX_BYTES = 128 * 1024 * 1024;
    private static final int CHUNK_BYTES = 128 * 1024;

    private final Activity activity;
    private File pending;
    private FileOutputStream stream;
    private String filename;
    private int expectedSize;
    private int writtenSize;

    ModelDownload(Activity activity, WebView editor, String origin) {
        this.activity = activity;
        WebViewCompat.addWebMessageListener(editor, "PocketCadExport", Collections.singleton(origin),
            (view, message, sourceOrigin, isMainFrame, reply) -> {
                if (!isMainFrame || !origin.equals(sourceOrigin.toString())) return;
                try {
                    String data = message.getData();
                    if (data == null || data.length() > 180_000) throw new IOException("Invalid export data");
                    accept(new JSONObject(data));
                    reply.postMessage("ok");
                } catch (IOException | JSONException | RuntimeException e) {
                    if (stream != null) discard();
                    reply.postMessage("error");
                    Toast.makeText(activity, "Could not prepare the export.", Toast.LENGTH_SHORT).show();
                }
            });
    }

    private void accept(JSONObject data) throws JSONException, IOException {
        switch (data.getString("kind")) {
            case "start":
                if (pending != null) throw new IOException("An export is already in progress");
                expectedSize = data.getInt("size");
                if (expectedSize < 1 || expectedSize > MAX_BYTES) throw new IOException("Unsupported export size");
                filename = data.getString("name").replaceAll("[/\\\\\\p{Cntrl}]", "_").trim();
                if (filename.isEmpty() || filename.length() > 200) throw new IOException("Invalid filename");
                pending = File.createTempFile("cad-export-", ".tmp", activity.getCacheDir());
                try {
                    stream = new FileOutputStream(pending);
                } catch (IOException e) {
                    discard();
                    throw e;
                }
                writtenSize = 0;
                break;
            case "chunk":
                if (stream == null) throw new IOException("No export is receiving data");
                byte[] chunk = Base64.decode(data.getString("data"), Base64.DEFAULT);
                if (chunk.length > CHUNK_BYTES || writtenSize + chunk.length > expectedSize) {
                    throw new IOException("Invalid export length");
                }
                stream.write(chunk);
                writtenSize += chunk.length;
                break;
            case "finish":
                if (stream == null || writtenSize != expectedSize) throw new IOException("Incomplete export");
                stream.close();
                stream = null;
                Intent picker = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                picker.addCategory(Intent.CATEGORY_OPENABLE);
                picker.setType("application/octet-stream");
                picker.putExtra(Intent.EXTRA_TITLE, filename);
                try {
                    activity.startActivityForResult(picker, CREATE_FILE);
                } catch (RuntimeException e) {
                    discard();
                    throw e;
                }
                break;
            default:
                throw new IOException("Unknown export message");
        }
    }

    void save(Uri destination) {
        File source = pending;
        pending = null;
        if (source == null) return;
        if (destination == null || !"content".equals(destination.getScheme())) {
            source.delete();
            return;
        }
        new Thread(() -> {
            boolean saved = false;
            try (FileInputStream input = new FileInputStream(source);
                 OutputStream output = activity.getContentResolver().openOutputStream(destination, "w")) {
                if (output == null) throw new IOException("No export destination");
                byte[] buffer = new byte[32 * 1024];
                int count;
                while ((count = input.read(buffer)) != -1) output.write(buffer, 0, count);
                output.flush();
                saved = true;
            } catch (IOException | RuntimeException ignored) {
                saved = false;
            } finally {
                source.delete();
            }
            String status = saved ? "Model saved." : "Could not save the model.";
            activity.runOnUiThread(() -> Toast.makeText(activity, status, Toast.LENGTH_SHORT).show());
        }, "cad-export").start();
    }

    void discard() {
        if (stream != null) {
            try { stream.close(); } catch (IOException ignored) {}
            stream = null;
        }
        if (pending != null) {
            pending.delete();
            pending = null;
        }
    }
}

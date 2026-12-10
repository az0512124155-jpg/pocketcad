package app.pocketcad.nativeapp;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * NativeActivity that can show Android's file picker for the Rust app. Rust calls pickFile() and
 * polls takeResult(): null while the user is choosing, "" if cancelled, else the path of a copy of
 * the chosen file in the app's cache folder.
 */
public class PocketActivity extends NativeActivity {
    private static final int PICK_REQUEST = 7;
    private static String result;

    /** Called from Rust (UI thread hop). Accepts any file: the Rust side checks the extension. */
    public void pickFile() {
        synchronized (PocketActivity.class) {
            result = null;
        }
        runOnUiThread(() -> {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            startActivityForResult(intent, PICK_REQUEST);
        });
    }

    /** Called from Rust every poll: null while waiting, "" when cancelled, else the copy's path. */
    public synchronized String takeResult() {
        String answer = result;
        if (answer != null) {
            result = null;
        }
        return answer;
    }

    @Override
    protected void onActivityResult(int request, int resultCode, Intent data) {
        super.onActivityResult(request, resultCode, data);
        if (request != PICK_REQUEST) {
            return;
        }
        String path = "";
        Uri uri = data == null ? null : data.getData();
        if (resultCode == RESULT_OK && uri != null) {
            try {
                path = copyToCache(uri);
            } catch (Exception e) {
                path = "";
            }
        }
        synchronized (PocketActivity.class) {
            result = path;
        }
    }

    // The Rust app reads files by path, so the document is copied into the app's cache folder.
    private String copyToCache(Uri uri) throws Exception {
        String name = "picked-file";
        try (Cursor cursor = getContentResolver().query(uri, null, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (column >= 0 && cursor.getString(column) != null) {
                    name = cursor.getString(column);
                }
            }
        }
        File dir = new File(getCacheDir(), "picked");
        dir.mkdirs();
        File out = new File(dir, name.replaceAll("[\\\\/:*?\"<>|]", "_"));
        try (InputStream in = getContentResolver().openInputStream(uri);
             OutputStream sink = new FileOutputStream(out)) {
            if (in == null) {
                throw new java.io.IOException("no stream");
            }
            byte[] buffer = new byte[65536];
            int count;
            while ((count = in.read(buffer)) > 0) {
                sink.write(buffer, 0, count);
            }
        }
        return out.getAbsolutePath();
    }
}

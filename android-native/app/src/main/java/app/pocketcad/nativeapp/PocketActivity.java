package app.pocketcad.nativeapp;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.text.format.Formatter;
import android.widget.Toast;
import java.io.*;
import java.nio.file.*;
import java.text.DateFormat;
import java.util.Date;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class PocketActivity extends NativeActivity {
    private static final int PICK_REQUEST = 7, COPY_REQUEST = 8;
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final DesignFiles.Answer RESULT = new DesignFiles.Answer();
    private File pendingCopy;
    private boolean pendingPicker;

    private static void complete(String path) { RESULT.set(path); }

    public String takeResult() { return RESULT.take(); }

    private void notice(int message) {
        runOnUiThread(() -> Toast.makeText(getApplicationContext(), message, Toast.LENGTH_LONG).show());
    }

    /** Called by the foreground native save job only after the atomic local write.
     * A device copy is opt-in and always starts from the finished working file. */
    public void designSaved(String path) {
        IO.execute(() -> {
            File source = new File(path);
            try {
                File shared = getExternalFilesDir(null);
                if (!DesignFiles.isDesign(source, shared == null ? null : new File(shared, "PocketCAD"),
                        new File(getFilesDir(), "PocketCAD"), imports())) {
                    notice(R.string.local_unverified);
                    return;
                }
                String summary = getString(R.string.saved_local, source.getName(), Formatter.formatShortFileSize(this, source.length()));
                runOnUiThread(() -> {
                    if (isFinishing() || isDestroyed() || pendingCopy != null) return;
                    String[] options = {getString(R.string.copy_downloads), getString(R.string.copy_folder)};
                    new AlertDialog.Builder(this).setTitle(summary)
                            .setItems(options, (dialog, index) -> {
                                if (index == 0) saveDownload(source);
                                else chooseDestination(source, false);
                            })
                            .setNegativeButton(R.string.done, null).show();
                });
            } catch (IOException | RuntimeException failure) {
                notice(R.string.local_unverified);
            }
        });
    }

    private void copyTo(File source, Uri uri) throws IOException {
        ContentResolver resolver = getContentResolver();
        DesignFiles.copyVerified(source, new DesignFiles.Destination() {
            @Override public OutputStream write() throws IOException {
                return resolver.openOutputStream(uri, "wt");
            }
            @Override public InputStream read() throws IOException {
                return resolver.openInputStream(uri);
            }
        });
    }

    /** Insert a new download. Only publish it after read-back, and never
     * replace an existing document or delete a user-selected URI. */
    private void saveDownload(File source) {
        IO.execute(() -> {
            ContentResolver resolver = getContentResolver();
            Uri created = null;
            boolean published = false;
            try {
                ContentValues values = new ContentValues();
                values.put(MediaStore.MediaColumns.DISPLAY_NAME, source.getName());
                values.put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream");
                values.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/PocketCAD/");
                values.put(MediaStore.MediaColumns.IS_PENDING, 1);
                created = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                if (created == null) throw new IOException("Cannot create a download");
                copyTo(source, created);
                values.clear();
                values.put(MediaStore.MediaColumns.IS_PENDING, 0);
                if (resolver.update(created, values, null, null) != 1) throw new IOException("Cannot publish a download");
                published = true;
                String name = displayName(created);
                String message = getString(R.string.download_ok, name == null ? "" : name);
                runOnUiThread(() -> Toast.makeText(getApplicationContext(), message, Toast.LENGTH_LONG).show());
            } catch (IOException | RuntimeException failure) {
                notice(R.string.copy_failed);
            } finally {
                if (!published && created != null) {
                    try { resolver.delete(created, null, null); }
                    catch (RuntimeException ignored) { /* Only this unpublished row can expire. */ }
                }
            }
        });
    }

    /** Keep format selection in the CAD tool and replace only the editable base name. */
    public void saveName(String suggested) {
        complete(null);
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) { complete(""); return; }
            String name = DesignFiles.clean(suggested);
            int dot = name.lastIndexOf('.');
            String suffix = dot > 0 ? name.substring(dot) : "";
            android.widget.EditText field = new android.widget.EditText(this);
            field.setSingleLine(true);
            field.setText(name.substring(0,name.length()-suffix.length()));
            field.setSelectAllOnFocus(true);
            field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
            int pad = Math.round(24 * getResources().getDisplayMetrics().density);
            android.widget.FrameLayout frame = new android.widget.FrameLayout(this);
            frame.setPadding(pad,0,pad,0);
            frame.addView(field);
            AlertDialog dialog = new AlertDialog.Builder(this)
                    .setTitle(getString(R.string.save_name) + "  " + suffix)
                    .setMessage(R.string.local_hint)
                    .setView(frame)
                    .setOnCancelListener(d -> complete(""))
                    .setNegativeButton(android.R.string.cancel,(d,which) -> complete(""))
                    .setPositiveButton(R.string.save_action,null).create();
            dialog.setOnShowListener(ignored -> {
                android.widget.Button save = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
                save.setOnClickListener(v -> {
                    String chosen = DesignFiles.withSuffix(field.getText().toString(), suffix);
                    if (chosen == null) { field.setError(getString(R.string.invalid_name)); return; }
                    dialog.dismiss();
                    complete(chosen);
                });
                field.setOnEditorActionListener((v,id,event) -> {
                    if (id != android.view.inputmethod.EditorInfo.IME_ACTION_DONE) return false;
                    save.performClick();
                    return true;
                });
                field.requestFocus();
                field.selectAll();
            });
            if (dialog.getWindow() != null) dialog.getWindow().setSoftInputMode(
                    android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
            dialog.show();
        });
    }

    public void pickFile() {
        complete(null);
        runOnUiThread(() -> {
            try {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
                startActivityForResult(intent, PICK_REQUEST);
            } catch (RuntimeException failure) {
                complete("");
                notice(R.string.open_failed);
            }
        });
    }

    private File imports() { return new File(getFilesDir(), "design-imports"); }

    private String displayName(Uri uri) {
        String name = null;
        String[] projection = { OpenableColumns.DISPLAY_NAME };
        try (Cursor cursor = getContentResolver().query(uri, projection, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (column >= 0) name = cursor.getString(column);
            }
        } catch (RuntimeException ignored) { /* A provider may not supply a name. */ }
        return name;
    }

    private String importDocument(Uri uri) throws IOException {
        String name = displayName(uri);
        // Editable project sources must survive Android clearing its cache.
        boolean project = DesignFiles.canOpen(DesignFiles.clean(name));
        File parent = project ? imports() : new File(getCacheDir(), "picked");
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            return DesignFiles.receive(parent, name, in).getAbsolutePath();
        }
    }

    /** Only user designs and exports. Recovery, settings and credentials are outside these roots. */
    public void savedFiles() {
        complete(null);
        IO.execute(() -> {
            try {
                File shared = getExternalFilesDir(null);
                List<File> files = DesignFiles.list(shared == null ? null : new File(shared,"PocketCAD"),
                        new File(getFilesDir(),"PocketCAD"), imports());
                if (files.isEmpty()) { complete(""); notice(R.string.no_files); return; }
                DateFormat date = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT);
                String[] labels = new String[files.size()];
                for (int i=0; i<files.size(); i++) {
                    File file = files.get(i);
                    labels[i] = file.getName() + "\n" + Formatter.formatShortFileSize(this,file.length())
                            + "  ·  " + date.format(new Date(file.lastModified()));
                }
                runOnUiThread(() -> {
                    if (isFinishing() || isDestroyed() || pendingCopy != null) { complete(""); return; }
                    new AlertDialog.Builder(this).setTitle(R.string.files_title)
                        .setItems(labels, (dialog,index) -> fileActions(files.get(index)))
                        .setOnCancelListener(dialog -> complete(""))
                        .setNegativeButton(android.R.string.cancel,(dialog,which) -> complete("")).show();
                });
            } catch (RuntimeException failure) { complete(""); notice(R.string.open_failed); }
        });
    }

    private void fileActions(File source) {
        AlertDialog.Builder actions = new AlertDialog.Builder(this).setTitle(source.getName())
                .setNegativeButton(android.R.string.cancel,(dialog,which) -> complete(""))
                .setOnCancelListener(dialog -> complete(""))
                .setNeutralButton(R.string.copy_title,(dialog,which) -> chooseDestination(source, true));
        if (DesignFiles.canOpen(source.getName())) {
            actions.setPositiveButton(R.string.open_design,(dialog,which) -> complete(source.getAbsolutePath()));
        }
        actions.show();
    }

    private void chooseDestination(File source, boolean fromPicker) {
        pendingCopy = source;
        pendingPicker = fromPicker;
        try {
            Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE,source.getName());
            startActivityForResult(intent,COPY_REQUEST);
        } catch (RuntimeException failure) {
            pendingCopy = null;
            pendingPicker = false;
            if (fromPicker) complete("");
            notice(R.string.copy_failed);
        }
    }

    @Override
    protected void onActivityResult(int request, int code, Intent data) {
        super.onActivityResult(request, code, data);
        Uri uri = code == RESULT_OK && data != null ? data.getData() : null;
        if (request == PICK_REQUEST) {
            if (uri == null) { complete(""); return; }
            IO.execute(() -> {
                try { complete(importDocument(uri)); }
                catch (IOException | RuntimeException failure) {
                    complete("");
                    notice(R.string.open_failed);
                }
            });
        } else if (request == COPY_REQUEST) {
            File source = pendingCopy;
            boolean fromPicker = pendingPicker;
            pendingCopy = null;
            pendingPicker = false;
            if (uri == null || source == null) {
                if (fromPicker) complete("");
                if (uri != null) notice(R.string.copy_failed);
                return;
            }
            IO.execute(() -> {
                try {
                    copyTo(source, uri);
                    notice(R.string.copy_ok);
                } catch (IOException | RuntimeException failure) {
                    notice(R.string.copy_failed);
                } finally {
                    if (fromPicker) complete("");
                }
            });
        }
    }
}

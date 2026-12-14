package app.pocketcad.nativeapp;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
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

    private static void complete(String path) { RESULT.set(path); }

    public String takeResult() { return RESULT.take(); }

    private void notice(int message) {
        runOnUiThread(() -> Toast.makeText(getApplicationContext(), message, Toast.LENGTH_LONG).show());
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

    private String importDocument(Uri uri) throws IOException {
        String name = null;
        String[] projection = { OpenableColumns.DISPLAY_NAME };
        try (Cursor cursor = getContentResolver().query(uri, projection, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (column >= 0) name = cursor.getString(column);
            }
        }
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
                .setNeutralButton(R.string.copy_title,(dialog,which) -> chooseDestination(source));
        if (DesignFiles.canOpen(source.getName())) {
            actions.setPositiveButton(R.string.open_design,(dialog,which) -> complete(source.getAbsolutePath()));
        }
        actions.show();
    }

    private void chooseDestination(File source) {
        pendingCopy = source;
        try {
            Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE,source.getName());
            startActivityForResult(intent,COPY_REQUEST);
        } catch (RuntimeException failure) {
            pendingCopy = null;
            complete("");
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
            pendingCopy = null;
            if (uri == null) { complete(""); return; }
            if (source == null) { complete(""); notice(R.string.copy_failed); return; }
            IO.execute(() -> {
                try (InputStream in = Files.newInputStream(source.toPath(),LinkOption.NOFOLLOW_LINKS);
                     OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) throw new IOException("Missing output stream");
                    byte[] block = new byte[65536];
                    int count;
                    while ((count = in.read(block)) != -1) out.write(block,0,count);
                } catch (IOException | RuntimeException failure) {
                    complete("");
                    notice(R.string.copy_failed);
                    return;
                }
                complete("");
                notice(R.string.copy_ok);
            });
        }
    }
}

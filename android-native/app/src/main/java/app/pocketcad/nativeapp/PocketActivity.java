package app.pocketcad.nativeapp;

import android.app.AlertDialog;
import android.app.DownloadManager;
import android.app.NativeActivity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.text.format.Formatter;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.ListView;
import android.widget.SearchView;
import android.widget.TextView;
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
    // A delayed stream from another application must not block Saved files.
    private static final ExecutorService MODELS = Executors.newSingleThreadExecutor();
    // A slow document provider should not block Saved files or the Open picker.
    private static final ExecutorService COPIES = Executors.newSingleThreadExecutor();
    private static final DesignFiles.Answer RESULT = new DesignFiles.Answer();
    private FileDialog pendingCopy;

    private static void complete(String path) { RESULT.set(path); }

    public String takeResult() { return RESULT.take(); }

    // Separate channel from the Open/Save picker. "" means the provider is
    // still streaming. A completed path is consumed exactly once by Rust.
    private volatile String incoming;

    public String takeIncoming() {
        String path = incoming;
        if (path != null && !path.isEmpty()) incoming = null;
        return path;
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (state == null) openIntent(getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        openIntent(intent);
    }

    @SuppressWarnings("deprecation")
    private void openIntent(Intent intent) {
        if (intent == null || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return;
        boolean share = Intent.ACTION_SEND.equals(intent.getAction());
        if (!share && !Intent.ACTION_VIEW.equals(intent.getAction())) return;
        // Do not keep a model URI in a later launch of this task from Recents.
        setIntent(new Intent(Intent.ACTION_MAIN));
        if (incoming != null) { notice(R.string.open_pending); return; }
        try {
            Uri uri = share ? intent.getParcelableExtra(Intent.EXTRA_STREAM) : intent.getData();
            if (share && uri == null && intent.getClipData() != null && intent.getClipData().getItemCount() == 1) {
                uri = intent.getClipData().getItemAt(0).getUri();
            }
            if (uri == null || !ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())
                    || uri.getAuthority() == null || uri.getAuthority().isEmpty()
                    || (intent.getFlags() & Intent.FLAG_GRANT_READ_URI_PERMISSION) == 0
                    || checkUriPermission(uri, android.os.Process.myPid(), android.os.Process.myUid(),
                         Intent.FLAG_GRANT_READ_URI_PERMISSION) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                notice(R.string.open_failed);
                return;
            }
            Uri source = uri;
            String type = intent.getType();
            incoming = "";
            MODELS.execute(() -> receiveModel(source, type));
        } catch (RuntimeException failure) {
            incoming = null;
            notice(R.string.open_failed);
        }
    }

    private void receiveModel(Uri source, String type) {
        String path = null;
        try {
            String name = DesignFiles.incomingName(displayName(source), type);
            if (name == null) {
                notice(R.string.unsupported_model);
                return;
            }
            // Enforce a limit while reading, even if the provider reports a
            // smaller size or supplies a non-terminating pipe.
            long reserve = 32L << 20;
            long budget = Math.min(512L << 20, Math.max(0, getFilesDir().getUsableSpace() - reserve));
            path = importDocument(source, name, budget);
        } catch (DesignFiles.TooLarge full) {
            notice(R.string.model_too_large);
        } catch (IOException | RuntimeException failure) {
            notice(R.string.open_failed);
        } finally {
            incoming = path;
        }
    }

    private void notice(int message) {
        runOnUiThread(() -> Toast.makeText(getApplicationContext(), message, Toast.LENGTH_LONG).show());
    }

    /** Called by the foreground native job only after a successful local write.
     * A device copy is opt-in and always starts from the finished working file. */
    public void fileWritten(String path) { showCopy(path, false); }

    /** A user asked for the on-disk version. No save was performed. */
    public void savedVersion(String path) { showCopy(path, true); }

    private void showCopy(String path, boolean existing) {
        IO.execute(() -> {
            File source = new File(path);
            int error = existing ? R.string.open_failed : R.string.local_unverified;
            try {
                File shared = getExternalFilesDir(null);
                if (!DesignFiles.isSavedFile(source, shared == null ? null : new File(shared, "PocketCAD"),
                        new File(getFilesDir(), "PocketCAD"), imports())) {
                    notice(error);
                    return;
                }
                DesignFiles.Saved saved = new DesignFiles.Saved(source);
                runOnUiThread(() -> {
                    if (isFinishing() || isDestroyed() || pendingCopy != null) return;
                    new FileDialog(saved, null, existing).show();
                });
            } catch (IOException | RuntimeException failure) {
                notice(error);
            }
        });
    }

    /** Help distinguish similarly named device imports from projects created in the app. */
    private String fileDetails(DesignFiles.Saved saved, DateFormat date) {
        String size = Formatter.formatShortFileSize(this, saved.bytes);
        String when = date.format(new Date(saved.modified));
        return getString(saved.imported ? R.string.import_info : R.string.file_info, size, when);
    }

    /** Both entry points use the same locations. Only Saved files owns a pending Rust picker. */
    private final class FileDialog {
        final DesignFiles.Saved saved;
        String copyName;
        boolean colours;
        private final CheckBox includeColours;
        final AlertDialog dialog;
        private final TextView name, details;
        private final Button downloads, folder, previous;
        private final View progress;
        private final boolean canOpen;

        FileDialog(DesignFiles.Saved saved, Runnable back) {
            this(saved, back, false);
        }

        FileDialog(DesignFiles.Saved saved, Runnable back, boolean existing) {
            boolean fromPicker = back != null;
            this.saved = saved;
            copyName = saved.copyName(getString(R.string.previous_version));
            canOpen = fromPicker && saved.original == null
                    && (DesignFiles.canOpen(saved.file.getName()) || DesignFiles.isModel(saved.file.getName()));
            View panel = getLayoutInflater().inflate(R.layout.file_location, null);
            name = panel.findViewById(R.id.file_name);
            details = panel.findViewById(R.id.file_details);
            downloads = panel.findViewById(R.id.copy_downloads);
            folder = panel.findViewById(R.id.copy_folder);
            previous = panel.findViewById(R.id.copy_previous);
            progress = panel.findViewById(R.id.copy_progress);
            name.setText(copyName);
            includeColours = panel.findViewById(R.id.include_colours);
            if (saved.material != null) {
                includeColours.setVisibility(View.VISIBLE);
                includeColours.setOnCheckedChangeListener((check, include) -> {
                    colours = include;
                    copyName = include ? saved.archiveName() : saved.file.getName();
                });
                includeColours.setChecked(true);
            }
            DateFormat date = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.MEDIUM);
            int title = fromPicker ? R.string.files_title : R.string.saved_local;
            int info = R.string.location;
            if (saved.original != null) {
                title = R.string.previous_version;
                info = R.string.previous_info;
            } else if (existing) {
                title = R.string.saved_version;
                info = R.string.saved_version_info;
            }
            details.setText(getString(info, fileDetails(saved, date)));
            AlertDialog.Builder builder = new AlertDialog.Builder(PocketActivity.this)
                    .setTitle(title)
                    .setView(panel)
                    .setNegativeButton(R.string.done, (d, which) -> { if (fromPicker) complete(""); })
                    .setOnCancelListener(d -> {
                        // Back from a file returns to the existing, filtered list.
                        // Done explicitly leaves the picker, as does backgrounding a copy.
                        if (!fromPicker) return;
                        if (isFinishing() || isDestroyed() || progress.getVisibility() == View.VISIBLE) complete("");
                        else back.run();
                    });
            if (canOpen) {
                builder.setPositiveButton(R.string.open_design, (d, which) -> complete(saved.file.getAbsolutePath()));
            }
            dialog = builder.create();
            downloads.setOnClickListener(v -> {
                copying();
                saveDownload(this);
            });
            folder.setOnClickListener(v -> chooseDestination(this));
            if (fromPicker && saved.previous != null) {
                previous.setVisibility(View.VISIBLE);
                previous.setOnClickListener(v -> {
                    dialog.dismiss();
                    new FileDialog(saved.previous, this::show).show();
                });
            }
        }

        void show() { dialog.show(); }

        void copying() {
            details.setText(R.string.copy_progress);
            includeColours.setVisibility(View.GONE);
            downloads.setVisibility(View.GONE);
            folder.setVisibility(View.GONE);
            progress.setVisibility(View.VISIBLE);
            previous.setVisibility(View.GONE);
            Button open = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
            if (open != null) open.setVisibility(View.GONE);
            Button done = dialog.getButton(AlertDialog.BUTTON_NEGATIVE);
            if (done != null) done.setText(R.string.keep_copying);
        }

        void finished(boolean success, boolean download, String finalName) {
            runOnUiThread(() -> {
                int location = download ? R.string.download_ok : R.string.copy_ok;
                if (!dialog.isShowing() || isFinishing() || isDestroyed()) {
                    String text = getString(success ? location : R.string.copy_failed);
                    if (success && finalName != null && !finalName.isEmpty()) text += "\n" + finalName;
                    Toast.makeText(getApplicationContext(), text, Toast.LENGTH_LONG).show();
                    return;
                }
                Button done = dialog.getButton(AlertDialog.BUTTON_NEGATIVE);
                if (done != null) done.setText(R.string.done);
                progress.setVisibility(View.GONE);
                if (!success) {
                    details.setText(R.string.copy_failed);
                    if (saved.material != null) includeColours.setVisibility(View.VISIBLE);
                    downloads.setVisibility(View.VISIBLE);
                    folder.setVisibility(View.VISIBLE);
                    if (saved.previous != null) previous.setVisibility(View.VISIBLE);
                    Button open = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
                    if (canOpen && open != null) open.setVisibility(View.VISIBLE);
                    return;
                }
                dialog.setTitle(location);
                // A provider can add a number on collision. Show only its actual returned name.
                if (finalName == null || finalName.isEmpty()) name.setVisibility(View.GONE);
                else name.setText(finalName);
                details.setText(R.string.snapshot_hint);
                if (download) {
                    downloads.setText(R.string.show_downloads);
                    downloads.setVisibility(View.VISIBLE);
                    downloads.setOnClickListener(v -> showDownloads());
                }
            });
        }
    }

    private void copyTo(FileDialog receipt, Uri uri) throws IOException {
        ContentResolver resolver = getContentResolver();
        DesignFiles.copyModel(receipt.saved, receipt.colours, getCacheDir(), new DesignFiles.Destination() {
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
    private void saveDownload(FileDialog receipt) {
        COPIES.execute(() -> {
            ContentResolver resolver = getContentResolver();
            Uri created = null;
            boolean published = false;
            try {
                ContentValues values = new ContentValues();
                String folder = Environment.DIRECTORY_DOWNLOADS + "/PocketCAD/";
                String proposed = availableDownloadName(resolver, folder, receipt.copyName);
                values.put(MediaStore.MediaColumns.DISPLAY_NAME, proposed);
                values.put(MediaStore.MediaColumns.MIME_TYPE, DesignFiles.mediaType(proposed));
                values.put(MediaStore.MediaColumns.RELATIVE_PATH, folder);
                values.put(MediaStore.MediaColumns.IS_PENDING, 1);
                created = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                if (created == null) throw new IOException("Cannot create a download");
                copyTo(receipt, created);
                values.clear();
                values.put(MediaStore.MediaColumns.IS_PENDING, 0);
                if (resolver.update(created, values, null, null) != 1) throw new IOException("Cannot publish a download");
                published = true;
                String actual = displayName(created);
                // Another app's files may be invisible to our scoped query. If
                // Android has numbered the suffix, rename only our new row.
                for (int i = 0; i < 3 && actual != null && !DesignFiles.sameExtension(proposed, actual); i++) {
                    String corrected = DesignFiles.importName(actual);
                    if (corrected.equals(actual)) corrected = DesignFiles.numbered(proposed, i + 1);
                    values.clear();
                    values.put(MediaStore.MediaColumns.DISPLAY_NAME, corrected);
                    if (resolver.update(created, values, null, null) != 1) break;
                    actual = displayName(created);
                }
                receipt.finished(DesignFiles.sameExtension(proposed, actual), true, actual);
            } catch (IOException | RuntimeException failure) {
                receipt.finished(false, true, null);
            } finally {
                if (!published && created != null) {
                    try { resolver.delete(created, null, null); }
                    catch (RuntimeException ignored) { /* Only this unpublished row can expire. */ }
                }
            }
        });
    }

    private String availableDownloadName(ContentResolver resolver, String folder, String name) throws IOException {
        String column = MediaStore.MediaColumns.DISPLAY_NAME;
        java.util.Set<String> used = new java.util.TreeSet<>(String.CASE_INSENSITIVE_ORDER);
        try (Cursor cursor = resolver.query(MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                new String[]{column}, MediaStore.MediaColumns.RELATIVE_PATH + " = ?", new String[]{folder}, null)) {
            if (cursor != null) {
                while (cursor.moveToNext()) if (!cursor.isNull(0)) used.add(cursor.getString(0));
            }
        } catch (RuntimeException ignored) { /* Still insert a new row and check its actual name. */ }
        return DesignFiles.freeName(name, used);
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
        String name = DesignFiles.importName(displayName(uri));
        return importDocument(uri, name, Long.MAX_VALUE);
    }

    private String importDocument(Uri uri, String name, long limit) throws IOException {
        // Editable project sources must survive Android clearing its cache.
        boolean project = DesignFiles.canOpen(DesignFiles.clean(name));
        File parent = project ? imports() : new File(getCacheDir(), "picked");
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            return DesignFiles.receive(parent, name, in, limit).getAbsolutePath();
        }
    }

    /** Only user designs and exports. Recovery, settings and credentials are outside these roots. */
    public void savedFiles() {
        complete(null);
        IO.execute(() -> {
            try {
                File shared = getExternalFilesDir(null);
                List<DesignFiles.Saved> files = DesignFiles.list(shared == null ? null : new File(shared,"PocketCAD"),
                        new File(getFilesDir(),"PocketCAD"), imports());
                runOnUiThread(() -> {
                    if (isFinishing() || isDestroyed() || pendingCopy != null) { complete(""); return; }
                    showSavedFiles(files);
                });
            } catch (RuntimeException failure) { complete(""); notice(R.string.open_failed); }
        });
    }

    private void showDownloads() {
        try { startActivity(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)); }
        catch (RuntimeException failure) { notice(R.string.downloads_hint); }
    }

    private void showSavedFiles(List<DesignFiles.Saved> files) {
        View panel = getLayoutInflater().inflate(R.layout.saved_files, null);
        SearchView search = panel.findViewById(R.id.find_saved);
        ListView list = panel.findViewById(R.id.saved_list);
        TextView empty = panel.findViewById(R.id.saved_empty);
        empty.setText(files.isEmpty() ? R.string.no_files : R.string.search_empty);
        list.setEmptyView(empty);
        final class Rows extends BaseAdapter implements SearchView.OnQueryTextListener {
            List<DesignFiles.Saved> shown = files;
            final DateFormat date = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT);

            @Override public int getCount() { return shown.size(); }
            @Override public DesignFiles.Saved getItem(int position) { return shown.get(position); }
            @Override public long getItemId(int position) { return position; }
            @Override public View getView(int position, View old, ViewGroup parent) {
                View row = old != null ? old : getLayoutInflater().inflate(R.layout.saved_file_row, parent, false);
                DesignFiles.Saved entry = getItem(position);
                TextView name = row.findViewById(R.id.file_name);
                TextView details = row.findViewById(R.id.file_details);
                name.setText(entry.copyName(getString(R.string.previous_version)));
                details.setText(fileDetails(entry, date));
                return row;
            }
            @Override public boolean onQueryTextChange(String text) {
                shown = DesignFiles.filter(files, text);
                notifyDataSetChanged();
                list.setSelection(0);
                return true;
            }
            @Override public boolean onQueryTextSubmit(String text) {
                search.clearFocus();
                return true;
            }
        }
        Rows rows = new Rows();
        list.setAdapter(rows);
        search.setVisibility(files.size() >= 4 ? View.VISIBLE : View.GONE);
        search.setOnQueryTextListener(rows);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle(R.string.files_title).setView(panel)
                .setOnCancelListener(d -> complete(""))
                .setNeutralButton(R.string.show_downloads, null)
                .setNegativeButton(android.R.string.cancel, (d, which) -> complete("")).create();
        list.setOnItemClickListener((parent, row, index, id) -> {
            DesignFiles.Saved picked = rows.getItem(index);
            search.clearFocus();
            dialog.dismiss();
            new FileDialog(picked, dialog::show).show();
        });
        dialog.show();
        // The system can stretch a wrap-content dialog across a tablet when
        // the IME appears. Keep the search and its matches aligned as it opens.
        if (dialog.getWindow() != null && getResources().getConfiguration().screenWidthDp >= 600) {
            int width = Math.round(568 * getResources().getDisplayMetrics().density);
            dialog.getWindow().setLayout(width, ViewGroup.LayoutParams.WRAP_CONTENT);
        }
        dialog.getButton(AlertDialog.BUTTON_NEUTRAL).setOnClickListener(v -> showDownloads());
    }

    private void chooseDestination(FileDialog receipt) {
        if (pendingCopy != null) return;
        pendingCopy = receipt;
        try {
            Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(DesignFiles.mediaType(receipt.copyName)).putExtra(Intent.EXTRA_TITLE, receipt.copyName);
            startActivityForResult(intent,COPY_REQUEST);
        } catch (RuntimeException failure) {
            pendingCopy = null;
            receipt.finished(false, false, null);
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
            FileDialog receipt = pendingCopy;
            pendingCopy = null;
            if (receipt == null) {
                complete("");
                if (uri != null) notice(R.string.copy_failed);
                return;
            }
            if (uri == null) return; // The receipt stays open with both choices.
            receipt.copying();
            COPIES.execute(() -> {
                try {
                    copyTo(receipt, uri);
                    receipt.finished(true, false, displayName(uri));
                } catch (IOException | RuntimeException failure) {
                    receipt.finished(false, false, null);
                }
            });
        }
    }
}

package com.alientechsoftware.notecraft;

import android.Manifest;
import android.app.Activity;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.util.Log;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * ArtCraft Android Storage Access Framework bridge for NoteCraft.
 *
 * <p>Answers the Rust shell's open/save/folder requests with Android's system document picker,
 * stages picked or saved files under the app's external {@code media/} folder, and streams saved
 * files back to the chosen {@code content://} destination. The Rust side lives in
 * {@code android/src/saf.rs}; its blocking JNI calls are made safe by {@code vendor/android-activity}'s
 * non-blocking lifecycle callback mode.</p>
 */
final class SafBridge {
    private static final String TAG = "NoteCraftSAF";
    private static final int REQ_OPEN = 0x5043;
    private static final int REQ_SAVE = 0x5044;
    private static final int REQ_STORAGE = 0x5045;
    private static final int REQ_FOLDER = 0x5046;
    private static final String PREFS = "notecraft_saf_uri_map";
    /** Marks a {@code uri:} entry whose document the Save picker created (key: this prefix + staged path). */
    private static final String SAVE_TARGET_MARKER = "save:";

    private final Activity activity;
    private final ConcurrentLinkedQueue<String> results = new ConcurrentLinkedQueue<>();
    private final Map<Integer, Long> requestIds = new HashMap<>();
    private final Map<Long, String> suggestedNames = new HashMap<>();
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    /** The folder request waiting for the user to allow access to shared storage. */
    private Long pendingFolderId = null;

    SafBridge(Activity activity) {
        this.activity = activity;
    }

    String poll() {
        return results.poll();
    }

    void requestOpen(long id, boolean multiple) {
        activity.runOnUiThread(() -> {
            try {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("*/*");
                intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                requestIds.put(REQ_OPEN, id);
                activity.startActivityForResult(intent, REQ_OPEN);
            } catch (Exception e) {
                enqueueError(id, "open", e.toString());
            }
        });
    }

    void requestSave(long id, String suggestedName) {
        activity.runOnUiThread(() -> {
            try {
                String name = safeName(suggestedName == null ? "untitled" : suggestedName);
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType(mimeFor(name));
                intent.putExtra(Intent.EXTRA_TITLE, name);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
                requestIds.put(REQ_SAVE, id);
                suggestedNames.put(id, name);
                activity.startActivityForResult(intent, REQ_SAVE);
            } catch (Exception e) {
                enqueueError(id, "save", e.toString());
            }
        });
    }

    /**
     * Folder picker. NoteCraft writes into the returned folder with ordinary filesystem paths,
     * which Android only allows on shared storage once the app has "All files access". Ask for it
     * first when it is missing, then open the tree picker once the user returns.
     */
    void requestFolder(final long id) {
        activity.runOnUiThread(() -> {
            if (!hasStorageAccess()) {
                Log.i(TAG, "All files access missing; asking before the folder picker");
                pendingFolderId = id;
                try {
                    if (Build.VERSION.SDK_INT >= 30) {
                        Intent intent = new Intent(
                                Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                                Uri.parse("package:" + activity.getPackageName()));
                        try {
                            activity.startActivityForResult(intent, REQ_STORAGE);
                        } catch (Exception e) {
                            activity.startActivityForResult(
                                    new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION),
                                    REQ_STORAGE);
                        }
                    } else {
                        activity.requestPermissions(
                                new String[] {
                                        Manifest.permission.READ_EXTERNAL_STORAGE,
                                        Manifest.permission.WRITE_EXTERNAL_STORAGE
                                },
                                REQ_STORAGE);
                    }
                } catch (Exception e) {
                    pendingFolderId = null;
                    enqueueError(id, "folder", e.toString());
                }
                return;
            }
            openFolderPicker(id);
        });
    }

    private void openFolderPicker(final long id) {
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                    | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
                    | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
            requestIds.put(REQ_FOLDER, id);
            activity.startActivityForResult(intent, REQ_FOLDER);
        } catch (Exception e) {
            enqueueError(id, "folder", e.toString());
        }
    }

    private boolean hasStorageAccess() {
        if (Build.VERSION.SDK_INT >= 30) {
            return Environment.isExternalStorageManager();
        }
        return activity.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                == PackageManager.PERMISSION_GRANTED;
    }

    /** Completes a folder request after the runtime storage permission dialog (Android 8 to 10). */
    void onRequestPermissionsResult(int requestCode, int[] grantResults) {
        if (requestCode != REQ_STORAGE) {
            return;
        }
        Long pending = pendingFolderId;
        pendingFolderId = null;
        if (pending == null) {
            return;
        }
        boolean granted = grantResults.length > 0 && grantResults[0] == PackageManager.PERMISSION_GRANTED;
        if (granted && hasStorageAccess()) {
            requestFolder(pending);
        } else {
            enqueueError(pending, "folder", "STORAGE_ACCESS_REQUIRED");
        }
    }

    @SuppressWarnings("deprecation")
    private String treeToPath(Uri tree) {
        try {
            String documentId = android.provider.DocumentsContract.getTreeDocumentId(tree);
            if (documentId == null) return null;
            int colon = documentId.indexOf(':');
            if (colon < 0) return null;
            String volume = documentId.substring(0, colon);
            String relative = documentId.substring(colon + 1);
            File base;
            if ("primary".equalsIgnoreCase(volume)) {
                base = Environment.getExternalStorageDirectory();
            } else {
                base = new File("/storage/" + volume);
                if (!base.exists()) {
                    File[] externalDirs = activity.getExternalFilesDirs(null);
                    if (externalDirs != null) {
                        for (File f : externalDirs) {
                            if (f != null && f.getAbsolutePath().contains(volume)) {
                                int idx = f.getAbsolutePath().indexOf(volume);
                                base = new File(f.getAbsolutePath().substring(0, idx + volume.length()));
                                break;
                            }
                        }
                    }
                }
            }
            return relative.isEmpty() ? base.getAbsolutePath() : new File(base, relative).getAbsolutePath();
        } catch (Exception e) {
            return null;
        }
    }

    void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode == REQ_STORAGE) {
            Long pending = pendingFolderId;
            pendingFolderId = null;
            if (pending == null) {
                return;
            }
            if (hasStorageAccess()) {
                Log.i(TAG, "All files access granted; opening folder picker");
                requestFolder(pending);
            } else {
                Log.i(TAG, "All files access not granted; folder picker cancelled");
                enqueueError(pending, "folder", "STORAGE_ACCESS_REQUIRED");
            }
            return;
        }
        if (requestCode != REQ_OPEN && requestCode != REQ_SAVE && requestCode != REQ_FOLDER) return;
        Long boxedId = requestIds.remove(requestCode);
        if (boxedId == null) return;
        final long id = boxedId;
        final String kind = requestCode == REQ_OPEN ? "open" : requestCode == REQ_SAVE ? "save" : "folder";
        if (resultCode != Activity.RESULT_OK || data == null) {
            suggestedNames.remove(id);
            enqueueCancel(id, kind);
            return;
        }
        if (requestCode == REQ_FOLDER) {
            Uri tree = data.getData();
            String path = tree == null ? null : treeToPath(tree);
            if (path == null) {
                enqueueError(id, kind, "Only folders on device storage can be opened");
                return;
            }
            persistPermission(tree, data);
            try {
                JSONArray paths = new JSONArray();
                paths.put(path);
                JSONObject result = base(id, kind, "ok");
                result.put("paths", paths);
                results.offer(result.toString());
            } catch (Exception e) {
                enqueueError(id, kind, e.toString());
            }
            return;
        }
        if (requestCode == REQ_SAVE) {
            Uri uri = data.getData();
            if (uri == null) { enqueueCancel(id, kind); return; }
            persistPermission(uri, data);
            try {
                String name = displayName(uri);
                if (name == null || name.trim().isEmpty()) name = suggestedNames.getOrDefault(id, "untitled");
                // DocumentsUI lets the user shorten the name to one without an extension even though
                // the app asked to save `Book.docx`. Keep the extension the app asked to save as,
                // so the staged path is the path the app writes.
                name = keepSuggestedExtension(name, suggestedNames.get(id));
                File stage = newStageFile(name, uri);
                rememberUri(stage, uri, true);
                enqueueSave(id, stage.getAbsolutePath());
            } catch (Exception e) {
                enqueueError(id, kind, e.toString());
            } finally {
                suggestedNames.remove(id);
            }
            return;
        }

        List<Uri> uris = new ArrayList<>();
        ClipData clip = data.getClipData();
        if (clip != null) {
            for (int i = 0; i < clip.getItemCount(); i++) {
                Uri uri = clip.getItemAt(i).getUri();
                if (uri != null) uris.add(uri);
            }
        } else if (data.getData() != null) {
            uris.add(data.getData());
        }
        if (uris.isEmpty()) { enqueueCancel(id, kind); return; }
        for (Uri uri : uris) persistPermission(uri, data);
        io.execute(() -> {
            try {
                JSONArray paths = new JSONArray();
                for (Uri uri : uris) {
                    File stage = newStageFile(displayName(uri), uri);
                    copyUriToFile(uri, stage);
                    rememberUri(stage, uri, false);
                    paths.put(stage.getAbsolutePath());
                }
                JSONObject result = base(id, "open", "ok");
                result.put("paths", paths);
                results.offer(result.toString());
            } catch (Exception e) {
                enqueueError(id, "open", e.toString());
            }
        });
    }

    /**
     * Commit an app-private staged file to its remembered SAF URI; used by Rust after every save.
     *
     * <p>The app may write a sibling of the staged path it was handed (e.g. appends or replaces an
     * extension after the picker returns). If the exact path has no mapping, resolve the saved
     * staged sibling in the same folder when unambiguous.</p>
     */
    String commit(String path) {
        try {
            String uriText = prefs().getString("uri:" + path, null);
            if (uriText == null) uriText = uriForSibling(path);
            if (uriText == null) return "NONE";
            Uri uri = Uri.parse(uriText);
            if (!"content".equalsIgnoreCase(uri.getScheme())) {
                Log.e(TAG, "safCommit refusing non-content URI: " + uri);
                return "ERROR: Only content:// URIs are supported for SAF commit";
            }
            File srcFile = new File(path);
            if (!srcFile.isFile()) {
                return "ERROR: Staged file does not exist: " + path;
            }
            // Open staged source before truncating destination URI so missing files cannot wipe to 0B.
            try (InputStream in = new FileInputStream(srcFile)) {
                OutputStream out = openSafOutputStream(uri);
                if (out == null) return "ERROR: Android document provider did not open an output stream";
                try (OutputStream target = out) {
                    byte[] buffer = new byte[64 * 1024];
                    int count;
                    long total = 0;
                    while ((count = in.read(buffer)) != -1) {
                        target.write(buffer, 0, count);
                        total += count;
                    }
                    target.flush();
                    Log.i(TAG, "Committed " + total + " bytes from " + path + " to " + uri);
                }
            }
            return "OK";
        } catch (Exception e) {
            Log.e(TAG, "Could not write a selected document", e);
            return "ERROR: Could not write the selected document: " + e.getMessage();
        }
    }

    String filesDir() {
        return appStorageDir().getAbsolutePath();
    }

    private File appStorageDir() {
        File external = activity.getExternalFilesDir(null);
        return external != null ? external : activity.getFilesDir();
    }

    private SharedPreferences prefs() {
        return activity.getSharedPreferences(PREFS, Activity.MODE_PRIVATE);
    }

    private OutputStream openSafOutputStream(Uri uri) throws java.io.FileNotFoundException {
        ContentResolver resolver = activity.getContentResolver();
        // Try truncating modes first ("t" = truncate, not text) so overwriting with a smaller
        // file does not leave stale trailing bytes from the previous contents.
        String[] modes = new String[] {"wt", "rwt", "w"};
        for (int i = 0; i < modes.length; i++) {
            String mode = modes[i];
            boolean isLast = (i == modes.length - 1);
            try {
                android.content.res.AssetFileDescriptor afd = resolver.openAssetFileDescriptor(uri, mode);
                if (afd != null) {
                    FileOutputStream fos = afd.createOutputStream();
                    if (!mode.contains("t")) {
                        try {
                            fos.getChannel().truncate(0);
                        } catch (Exception ignored) { }
                    }
                    final java.io.FileDescriptor fd = fos.getFD();
                    return new java.io.FilterOutputStream(fos) {
                        @Override
                        public void write(byte[] b, int off, int len) throws java.io.IOException {
                            out.write(b, off, len);
                        }
                        @Override
                        public void close() throws java.io.IOException {
                            try {
                                out.flush();
                            } finally {
                                try {
                                    fd.sync();
                                } catch (Exception ignored) { }
                                try {
                                    out.close();
                                } finally {
                                    try { afd.close(); } catch (Exception ignored) { }
                                }
                            }
                        }
                    };
                }
            } catch (IllegalArgumentException | UnsupportedOperationException | SecurityException | java.io.IOException e) {
                if (isLast) {
                    OutputStream direct = resolver.openOutputStream(uri, mode);
                    if (direct != null) return direct;
                    if (e instanceof java.io.FileNotFoundException) {
                        throw (java.io.FileNotFoundException) e;
                    }
                    java.io.FileNotFoundException wrapped = new java.io.FileNotFoundException(e.getMessage());
                    wrapped.initCause(e);
                    throw wrapped;
                }
            }
        }
        return null;
    }

    private static String stagedStem(String path) {
        File file = new File(path);
        String name = file.getName();
        int dot = name.lastIndexOf('.');
        String stem = dot > 0 ? name.substring(0, dot) : name;
        File parent = file.getParentFile();
        return parent == null ? stem : new File(parent, stem).getAbsolutePath();
    }

    /**
     * The SAF document a write to an unmapped staged {@code path} belongs to, or {@code null}.
     * Only a document the Save picker created in the same folder qualifies; opened documents are
     * only ever written back from their exact path.
     */
    private String uriForSibling(String path) {
        File target = new File(path);
        File targetParent = target.getParentFile();
        String targetName = target.getName();
        String stem = stagedStem(path);
        String extended = null;
        int extendedLength = -1;
        String replaced = null;
        int replacedCount = 0;
        String opened = null;
        try {
            Map<String, ?> all = prefs().getAll();
            for (Map.Entry<String, ?> entry : all.entrySet()) {
                if (!entry.getKey().startsWith("uri:") || !(entry.getValue() instanceof String)) continue;
                String uriText = (String) entry.getValue();
                String staged = entry.getKey().substring("uri:".length());
                File stagedFile = new File(staged);
                File stagedParent = stagedFile.getParentFile();
                if (targetParent == null ? stagedParent != null : !targetParent.equals(stagedParent)) continue;
                boolean extendsName = targetName.startsWith(stagedFile.getName() + ".");
                if (!extendsName && !stagedStem(staged).equals(stem)) continue;
                if (!all.containsKey(SAVE_TARGET_MARKER + staged)) {
                    opened = staged;
                } else if (extendsName) {
                    if (stagedFile.getName().length() > extendedLength) {
                        extended = uriText;
                        extendedLength = stagedFile.getName().length();
                    }
                } else {
                    replaced = uriText;
                    replacedCount++;
                }
            }
        } catch (Exception e) {
            Log.w(TAG, "Could not look up a staged document", e);
        }
        if (extended != null && opened == null) return extended;
        if (opened != null) {
            Log.w(TAG, "Not writing " + path + " into a document: " + opened + " beside it was opened, not saved there");
            return null;
        }
        if (replacedCount == 1) return replaced;
        if (replacedCount > 1) Log.w(TAG, "Not writing " + path + " into a document: several saved documents share its name");
        return null;
    }

    private static String keepSuggestedExtension(String name, String suggested) {
        if (name == null || suggested == null) return name;
        int dot = name.lastIndexOf('.');
        int slash = Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\'));
        if (dot > slash + 1 && dot < name.length() - 1) return name;
        int suggestedDot = suggested.lastIndexOf('.');
        if (suggestedDot <= 0 || suggestedDot >= suggested.length() - 1) return name;
        return name + suggested.substring(suggestedDot);
    }

    /**
     * The working copy of a document the user chose through SAF. It is created under
     * {@link #appStorageDir()} so the file the app actually edits is reachable over USB/MTP.
     */
    private File newStageFile(String name, Uri uri) throws Exception {
        File dir = new File(appStorageDir(), "media");
        if (!dir.mkdirs() && !dir.isDirectory()) throw new Exception("Could not create the media directory");
        String safe = safeName(name == null ? "imported-file" : name);
        String stem = safe, extension = "";
        int dot = safe.lastIndexOf('.');
        if (dot > 0) { stem = safe.substring(0, dot); extension = safe.substring(dot); }
        SharedPreferences prefs = prefs();
        String owner = uri == null ? null : uri.toString();
        for (int attempt = 1; attempt <= 10000; attempt++) {
            String candidate = attempt == 1 ? safe : stem + " (" + attempt + ")" + extension;
            File file = new File(dir, candidate);
            String mapped = prefs.getString("uri:" + file.getAbsolutePath(), null);
            if (mapped == null || mapped.equals(owner) || !file.exists()) return file;
        }
        throw new Exception("Could not find a free name for the selected document in " + dir);
    }

    private static String safeName(String name) {
        String clean = name.replace('\\', '/');
        int slash = clean.lastIndexOf('/');
        if (slash >= 0) clean = clean.substring(slash + 1);
        clean = clean.replaceAll("[^A-Za-z0-9._() -]", "_").trim();
        if (clean.isEmpty() || clean.equals(".") || clean.equals("..")) return "untitled";
        return clean;
    }

    private String displayName(Uri uri) {
        try (Cursor cursor = activity.getContentResolver().query(uri, null, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (index >= 0) return safeName(cursor.getString(index));
            }
        } catch (Exception ignored) { }
        String segment = uri.getLastPathSegment();
        return segment == null ? "imported-file" : safeName(segment);
    }

    private void persistPermission(Uri uri, Intent data) {
        try {
            int flags = data.getFlags() & (Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
            if (flags != 0) activity.getContentResolver().takePersistableUriPermission(uri, flags);
        } catch (Exception e) {
            Log.i(TAG, "Provider did not offer a persistable grant for " + uri, e);
        }
    }

    private void rememberUri(File path, Uri uri, boolean saveTarget) {
        if (uri == null || !"content".equalsIgnoreCase(uri.getScheme())) {
            Log.w(TAG, "Refusing to remember non-content URI for path: " + path + ", uri: " + uri);
            return;
        }
        SharedPreferences.Editor edit = prefs().edit().putString("uri:" + path.getAbsolutePath(), uri.toString());
        if (saveTarget) edit.putBoolean(SAVE_TARGET_MARKER + path.getAbsolutePath(), true);
        else edit.remove(SAVE_TARGET_MARKER + path.getAbsolutePath());
        edit.commit();
    }

    private void copyUriToFile(Uri uri, File destination) throws Exception {
        long copied = 0;
        if ("file".equalsIgnoreCase(uri.getScheme())) {
            String path = uri.getPath();
            if (path == null) throw new Exception("Android gave a file URI without a path: " + uri);
            try (InputStream in = new FileInputStream(path);
                 FileOutputStream out = new FileOutputStream(destination)) {
                copied = copyStreamBytes(in, out);
            }
        } else {
            try (ParcelFileDescriptor pfd = activity.getContentResolver().openFileDescriptor(uri, "r")) {
                if (pfd != null) {
                    try (FileInputStream in = new FileInputStream(pfd.getFileDescriptor());
                         FileOutputStream out = new FileOutputStream(destination)) {
                        copied = copyStreamBytes(in, out);
                    }
                }
            } catch (Exception ignored) { }
            if (copied == 0) {
                InputStream input = activity.getContentResolver().openInputStream(uri);
                if (input == null) throw new Exception("Android document provider did not open the selected file");
                try (InputStream in = input; FileOutputStream out = new FileOutputStream(destination)) {
                    copied = copyStreamBytes(in, out);
                }
            }
        }
        if (copied <= 0) {
            destination.delete();
            throw new Exception("Android document provider returned 0 bytes for " + uri);
        }
    }

    private static long copyStreamBytes(InputStream in, FileOutputStream out) throws Exception {
        byte[] buffer = new byte[256 * 1024];
        long total = 0;
        int count;
        while ((count = in.read(buffer)) != -1) {
            if (count == 0) continue;
            out.write(buffer, 0, count);
            total += count;
        }
        out.flush();
        return total;
    }

    private JSONObject base(long id, String kind, String status) throws Exception {
        JSONObject value = new JSONObject();
        value.put("id", id);
        value.put("kind", kind);
        value.put("status", status);
        return value;
    }

    private void enqueueCancel(long id, String kind) {
        try { results.offer(base(id, kind, "cancel").toString()); }
        catch (Exception e) { Log.e(TAG, "Could not encode cancellation", e); }
    }

    private void enqueueError(long id, String kind, String message) {
        try {
            JSONObject value = base(id, kind, "error");
            value.put("message", message == null ? "Unknown Android file picker error" : message);
            results.offer(value.toString());
        } catch (Exception e) { Log.e(TAG, "Could not encode picker error", e); }
    }

    private void enqueueSave(long id, String path) {
        try {
            JSONObject value = base(id, "save", "ok");
            value.put("path", path);
            results.offer(value.toString());
        } catch (Exception e) { enqueueError(id, "save", e.toString()); }
    }

    private static String mimeFor(String fileName) {
        String lower = fileName.toLowerCase(java.util.Locale.ROOT);
        if (lower.endsWith(".png")) return "image/png";
        if (lower.endsWith(".jpg") || lower.endsWith(".jpeg")) return "image/jpeg";
        if (lower.endsWith(".webp")) return "image/webp";
        if (lower.endsWith(".gif")) return "image/gif";
        if (lower.endsWith(".tif") || lower.endsWith(".tiff")) return "image/tiff";
        if (lower.endsWith(".bmp")) return "image/bmp";
        if (lower.endsWith(".svg")) return "image/svg+xml";
        if (lower.endsWith(".pdf")) return "application/pdf";
        if (lower.endsWith(".txt") || lower.endsWith(".md")) return "text/plain";
        if (lower.endsWith(".json")) return "application/json";
        if (lower.endsWith(".html") || lower.endsWith(".htm")) return "text/html";
        if (lower.endsWith(".zip")) return "application/zip";
        if (lower.endsWith(".csv")) return "text/csv";
        if (lower.endsWith(".ics")) return "text/calendar";
        return "application/octet-stream";
    }
}
